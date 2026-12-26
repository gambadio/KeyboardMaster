//! Only user-confirmed shell actions are passed to an interpreter.
//! Applications launch directly so paths are never parsed as shell programs.
use crate::Action;
use rustix::process::{kill_process_group, Pid, Signal};
use std::{
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub(super) fn validate(action: &Action) -> Result<(), String> {
    match action {
        Action::AppleScript(_) => {
            Err("AppleScript needs macOS. Choose another action on Linux.".into())
        }
        Action::Application(path) => {
            let file = Path::new(path);
            if file.is_absolute()
                && file
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            {
                Ok(())
            } else {
                Err("Select an executable application file with its full path.".into())
            }
        }
        Action::Shell(body)
            if body.trim().is_empty() || body.contains('\0') || body.len() > 65_536 =>
        {
            Err("Enter a nonempty command of at most 64 KiB without null characters.".into())
        }
        _ => Ok(()),
    }
}

fn launch(command: &mut Command) -> Result<Child, String> {
    command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start the assigned action ({e})."))
}

pub(super) fn open_application(path: &str) -> Result<(), String> {
    let mut child = launch(&mut Command::new(path))?;
    // Applications have independent lifetimes and must outlive a layout switch.
    thread::Builder::new()
        .name("app-wait".into())
        .stack_size(128 * 1024)
        .spawn(move || {
            let _ = child.wait();
        })
        .map_err(|e| format!("Could not track the launched application ({e})."))?;
    Ok(())
}

#[derive(Default)]
pub(super) struct Shell {
    current: Option<(Child, Instant)>,
}

impl Shell {
    pub fn running(&self) -> bool {
        self.current.is_some()
    }

    pub fn run(&mut self, body: &str) -> Result<(), String> {
        if !self.running() {
            let child = launch(Command::new("/bin/sh").args(["-c", body]))?;
            self.current = Some((child, Instant::now()));
        }
        Ok(())
    }

    pub fn check(&mut self) -> Result<(), String> {
        let Some((child, started)) = &mut self.current else {
            return Ok(());
        };
        if let Some(status) = child
            .try_wait()
            .map_err(|e| format!("Command error ({e})."))?
        {
            self.current = None;
            if !status.success() {
                return Err(format!("The shell command failed ({status})."));
            }
        } else if started.elapsed() >= Duration::from_secs(30) {
            self.cancel();
            return Err("The command exceeded 30 seconds and was stopped.".into());
        }
        Ok(())
    }

    fn cancel(&mut self) {
        if let Some((mut child, _)) = self.current.take() {
            // Each shell has its own process group. Never signal a reaped PID.
            if matches!(child.try_wait(), Ok(None)) {
                if let Some(pid) = Pid::from_raw(child.id() as i32).filter(|p| *p != Pid::INIT) {
                    let _ = kill_process_group(pid, Signal::KILL);
                }
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.cancel()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_actions_never_reach_a_process() {
        for path in ["ls", "/bin/true; false", "/", "/bin/true argument"] {
            assert!(validate(&Action::Application(path.into())).is_err());
        }
        for text in ["  ", "echo\0true", &"a".repeat(65_537)] {
            assert!(validate(&Action::Shell(text.into())).is_err());
        }
        assert!(validate(&Action::AppleScript("beep".into())).is_err());
        validate(&Action::Application("/bin/true".into())).unwrap();
        open_application("/bin/true").unwrap();
    }

    #[test]
    fn shell_exit_status_and_concurrency() {
        let mut job = Shell::default();
        job.run("test $((20+22)) = 42").unwrap();
        job.run("exit 6").unwrap(); // ignored while a command is in flight
        while job.running() {
            job.check().unwrap();
            thread::sleep(Duration::from_millis(2));
        }
        job.run("exit 7").unwrap();
        loop {
            if let Err(reason) = job.check() {
                assert!(reason.contains('7'));
                break;
            }
            assert!(job.running());
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn timeout_terminates_running_script() {
        let mut job = Shell::default();
        job.run("sleep 60").unwrap();
        job.current.as_mut().unwrap().1 -= Duration::from_secs(31);
        assert!(job.check().is_err());
        assert!(!job.running());
    }
}
