//! An activated profile owns a private session event tap and run loop. No
//! collection of typed text. Only held, assigned keys have transient state.
use crate::{keyboard::mac_code, Action};
use core_foundation::runloop::{kCFRunLoopDefaultMode, CFRunLoop, CFRunLoopRunResult};
use core_graphics::{
    event::{
        CGEvent, CGEventFlags as Flags, CGEventTap, CGEventTapLocation, CGEventTapOptions,
        CGEventTapPlacement, CGEventTapProxy, CGEventType, CallbackResult, EventField,
    },
    event_source::{CGEventSource, CGEventSourceStateID},
};
use rustix::process::{kill_process_group, Pid, Signal};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const MARKER: i64 = 0x4B45594C4F4F4D;
const PERMISSION: &str = "Grant Keyloom Accessibility access in System Settings → Privacy & Security, then reopen it. Check Input Monitoring if prompted.";
const EMERGENCY: &str = "Emergency revert. Standard keyboard restored.";

pub(super) struct Session {
    run_loop: CFRunLoop,
    canceled: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<(), String>>>,
}

impl Session {
    pub fn start(actions: HashMap<u16, Action>) -> Result<Self, String> {
        let bindings = prepare(actions)?;
        let (started, ready) = mpsc::sync_channel(1);
        let canceled = Arc::new(AtomicBool::new(false));
        let stop = canceled.clone();
        let worker = thread::Builder::new()
            .name("keyloom-mac".into())
            .spawn(move || run(bindings, started, stop))
            .map_err(|e| e.to_string())?;
        match ready.recv() {
            Ok(run_loop) => Ok(Self {
                run_loop,
                canceled,
                worker: Some(worker),
            }),
            Err(_) => Err(worker
                .join()
                .ok()
                .and_then(Result::err)
                .unwrap_or_else(|| PERMISSION.into())),
        }
    }

    pub fn finished(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.is_finished())
    }

    pub fn failure(mut self) -> String {
        self.worker
            .take()
            .and_then(|w| w.join().ok())
            .and_then(Result::err)
            .unwrap_or_else(|| "The keyboard service stopped.".into())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.canceled.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            // Stop can arrive between registration and the first run-loop wait.
            while !worker.is_finished() {
                self.run_loop.stop();
                thread::sleep(Duration::from_millis(1));
            }
            let _ = worker.join();
        }
    }
}

fn key(code: u16) -> Result<u16, String> {
    mac_code(code)
        .filter(|_| !super::is_modifier(code))
        .ok_or_else(|| {
            format!("Keycode {code} has no supported non-modifier Mac key. Restore it to Standard.")
        })
}

fn prepare(actions: HashMap<u16, Action>) -> Result<HashMap<u16, Action>, String> {
    let mut bindings = HashMap::new();
    for (code, mut action) in actions {
        match &mut action {
            Action::Standard => continue,
            Action::Shortcut(target) => {
                target.code = key(target.code)?;
                if target.code == 53 && target.command && target.option && target.control {
                    return Err(
                        "Control–Option–Command–Escape is reserved for emergency revert.".into(),
                    );
                }
            }
            Action::Application(path) => {
                let app = Path::new(path);
                if !app.is_absolute() || !path.ends_with(".app") || !app.is_dir() {
                    return Err("Select a Mac application bundle (.app).".into());
                }
            }
            Action::AppleScript(body) | Action::Shell(body) => {
                if body.trim().is_empty() || body.contains('\0') || body.len() > 65_536 {
                    return Err("Enter a script or command of at most 64 KiB.".into());
                }
            }
            Action::Disabled => {}
        }
        if bindings.insert(key(code)?, action).is_some() {
            return Err("Two assignments use the same Mac key.".into());
        }
    }
    Ok(bindings)
}

fn run(
    bindings: HashMap<u16, Action>,
    ready: mpsc::SyncSender<CFRunLoop>,
    canceled: Arc<AtomicBool>,
) -> Result<(), String> {
    let current = CFRunLoop::get_current();
    let (dispatch, jobs) = mpsc::sync_channel(1);
    let (fault, errors) = mpsc::sync_channel(1);
    let callback_canceled = canceled.clone();
    let bindings = Arc::new(bindings);
    let lookup = bindings.clone();
    let held = RefCell::new(HashSet::new());
    let tap = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![CGEventType::KeyDown, CGEventType::KeyUp],
        move |proxy, kind, event| {
            use CallbackResult::{Drop, Keep};
            if callback_canceled.load(Ordering::Acquire) {
                return Keep;
            }
            let fail = |reason| {
                callback_canceled.store(true, Ordering::Release);
                let _ = fault.try_send(reason);
            };
            if matches!(
                kind,
                CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
            ) {
                fail("macOS disabled remapping. Standard keyboard restored.");
                return Keep;
            }
            if event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == MARKER {
                return Keep;
            }
            let code = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;
            let flags = event.get_flags();
            let emergency =
                Flags::CGEventFlagCommand | Flags::CGEventFlagControl | Flags::CGEventFlagAlternate;
            if code == 53 && matches!(kind, CGEventType::KeyDown) && flags.contains(emergency) {
                fail(EMERGENCY);
                return Drop;
            }
            let Some(action) = lookup.get(&code) else {
                return Keep;
            };
            let Ok(mut down) = held.try_borrow_mut() else {
                return Keep;
            };
            if matches!(kind, CGEventType::KeyUp) {
                return if down.remove(&code) { Drop } else { Keep };
            }
            let repeat = event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) != 0;
            let modified = flags.intersects(emergency | Flags::CGEventFlagShift);
            if repeat {
                if !down.contains(&code) {
                    return Keep;
                }
                if modified {
                    return Drop;
                }
            } else {
                down.remove(&code);
                if modified
                    || event.get_integer_value_field(EventField::EVENT_TARGET_UNIX_PROCESS_ID)
                        == i64::from(std::process::id())
                {
                    return Keep;
                }
                down.insert(code);
            }
            match action {
                Action::Shortcut(target) => {
                    let plain =
                        !(target.command || target.control || target.option || target.shift);
                    if (!repeat || plain) && send(proxy, target).is_err() {
                        fail("Could not post the assigned shortcut.");
                    }
                }
                Action::Disabled | Action::Standard => {}
                _ if !repeat => {
                    let _ = dispatch.try_send(code);
                }
                _ => {}
            }
            Drop
        },
    )
    .map_err(|_| PERMISSION)?;
    let source = tap
        .mach_port()
        .create_runloop_source(0)
        .map_err(|_| "Could not create the keyboard event source.")?;
    // SAFETY: the mode is an immutable Core Foundation process-lifetime constant.
    let mode = unsafe { kCFRunLoopDefaultMode };
    current.add_source(&source, mode);
    tap.enable();
    ready
        .send(current.clone())
        .map_err(|_| "Activation canceled.")?;
    let mut child: Option<Job> = None;
    let mut outcome = Ok(());
    while !canceled.load(Ordering::Acquire) {
        let timeout = if child.is_some() {
            Duration::from_millis(50)
        } else {
            Duration::from_secs(86400)
        };
        let state = CFRunLoop::run_in_mode(mode, timeout, true);
        if canceled.load(Ordering::Acquire) {
            break;
        }
        if state == CFRunLoopRunResult::Finished {
            outcome = Err("macOS removed the keyboard event source.".into());
            break;
        }
        // Ignore process launches requested while an earlier command is
        // running. In particular, AppleScript can synthesize keystrokes.
        let request = jobs.try_recv().ok().filter(|_| child.is_none());
        if let Some(job) = &mut child {
            match job.finished() {
                Ok(true) => child = None,
                Ok(false) => {}
                Err(message) => {
                    outcome = Err(message);
                    break;
                }
            }
        }
        // Start external processes outside the event-tap callback.
        if let Some(action) = request.and_then(|code| bindings.get(&code)) {
            match Job::start(action) {
                Ok(job) => child = Some(job),
                Err(message) => {
                    outcome = Err(message);
                    break;
                }
            }
        }
    }
    current.remove_source(&source, mode);
    drop(tap);
    if let Ok(reason) = errors.try_recv() {
        return Err(reason.into());
    }
    outcome
}

fn send(proxy: CGEventTapProxy, shortcut: &crate::Shortcut) -> Result<(), ()> {
    let source = CGEventSource::new(CGEventSourceStateID::Private)?;
    let down = CGEvent::new_keyboard_event(source.clone(), shortcut.code, true)?;
    let up = CGEvent::new_keyboard_event(source, shortcut.code, false)?;
    let mut flags = Flags::empty();
    flags.set(Flags::CGEventFlagCommand, shortcut.command);
    flags.set(Flags::CGEventFlagControl, shortcut.control);
    flags.set(Flags::CGEventFlagAlternate, shortcut.option);
    flags.set(Flags::CGEventFlagShift, shortcut.shift);
    for event in [down, up] {
        event.set_flags(flags);
        event.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, MARKER);
        event.post_from_tap(proxy);
    }
    Ok(())
}

struct Job(Child, Instant);
impl Job {
    fn start(action: &Action) -> Result<Self, String> {
        let mut command = match action {
            Action::Application(path) => {
                let mut c = Command::new("/usr/bin/open");
                c.arg(path);
                c
            }
            Action::Shell(body) => {
                let mut c = Command::new("/bin/zsh");
                c.args(["-c", body]);
                c
            }
            Action::AppleScript(body) => {
                let mut c = Command::new("/usr/bin/osascript");
                c.args(["-e", body]);
                c
            }
            _ => return Err("Invalid assigned action.".into()),
        };
        command
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|child| Self(child, Instant::now()))
            .map_err(|err| format!("Could not launch the action ({err})."))
    }

    fn finished(&mut self) -> Result<bool, String> {
        match self.0.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => Ok(true),
            Some(status) => Err(format!(
                "Action failed ({status}). Check Automation permission for AppleScript."
            )),
            None if self.1.elapsed() >= Duration::from_secs(30) => {
                Err("Action exceeded 30 seconds.".into())
            }
            None => Ok(false),
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            if let Some(pid) = Pid::from_raw(self.0.id() as i32).filter(|pid| *pid != Pid::INIT) {
                let _ = kill_process_group(pid, Signal::KILL);
            }
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Shortcut;

    #[test]
    fn translates_both_ends_and_rejects_reserved_keys() {
        let copy = Action::Shortcut(Shortcut {
            code: 54,
            command: true,
            ..Default::default()
        });
        let layout = prepare(HashMap::from([(38, copy), (39, Action::Standard)])).unwrap();
        assert_eq!(layout.len(), 1);
        assert_eq!(
            layout[&0],
            Action::Shortcut(Shortcut {
                code: 8,
                command: true,
                ..Default::default()
            })
        );
        let emergency = Action::Shortcut(Shortcut {
            code: 9,
            command: true,
            control: true,
            option: true,
            shift: false,
        });
        assert!(prepare(HashMap::from([(38, emergency)])).is_err());
        for reserved in [37, 50, 66, 255] {
            assert!(prepare(HashMap::from([(reserved, Action::Disabled)])).is_err());
        }
    }

    #[test]
    fn invalid_actions_fail_before_creating_a_tap() {
        for action in [
            Action::Application("/bin/true".into()),
            Action::Shell(String::new()),
            Action::AppleScript("x".repeat(65_537)),
        ] {
            assert!(prepare(HashMap::from([(38, action)])).is_err());
        }
    }

    #[test]
    fn local_interpreters_run_without_keyboard_access() {
        for action in [
            Action::Shell("test $((20 + 22)) = 42".into()),
            Action::AppleScript("return 20 + 22".into()),
        ] {
            let mut job = Job::start(&action).unwrap();
            while !job.finished().unwrap() {
                thread::sleep(Duration::from_millis(5));
            }
        }
    }
}
