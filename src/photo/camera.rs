//! Single still capture. No device is opened until the user selects Take photo.
use std::{
    io::{Error, Read},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub fn devices() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        vec![PathBuf::from("Default camera")]
    }
    #[cfg(target_os = "linux")]
    {
        let mut devices: Vec<_> = std::fs::read_dir("/dev")
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .strip_prefix("video")
                    .is_some_and(|s| s.parse::<u16>().is_ok())
            })
            .map(|entry| entry.path())
            .collect();
        devices.sort();
        devices
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Vec::new()
    }
}

fn ffmpeg() -> Command {
    // Apps opened from Finder usually have a minimal PATH.
    for path in [
        "/usr/bin/ffmpeg",
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
    ] {
        if std::path::Path::new(path).is_file() {
            return Command::new(path);
        }
    }
    Command::new("ffmpeg")
}

pub fn capture(device: PathBuf) -> Result<Vec<u8>, String> {
    let mut command = ffmpeg();
    command.args(["-v", "error", "-nostdin", "-f"]);
    if cfg!(target_os = "macos") {
        command.args(["avfoundation", "-i", "default:none"]);
    } else {
        command.args(["v4l2", "-i"]).arg(device);
    }
    let mut child = command
        .args([
            "-frames:v",
            "1",
            "-c:v",
            "mjpeg",
            "-f",
            "image2pipe",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Install FFmpeg to take a photo, or choose a saved image.")?;
    let output = child.stdout.take().ok_or("Missing camera output.")?;
    let read = thread::spawn(move || -> Result<Vec<u8>, Error> {
        let mut jpeg = Vec::new();
        output.take(32 * 1024 * 1024).read_to_end(&mut jpeg)?;
        Ok(jpeg)
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    if let Ok(Ok(jpeg)) = read.join() {
                        if !jpeg.is_empty() {
                            return Ok(jpeg);
                        }
                    }
                }
                return Err(
                    "No photo received. Check camera access or choose a saved photo.".into(),
                );
            }
            Ok(None) if start.elapsed() < Duration::from_secs(15) => {
                thread::sleep(Duration::from_millis(40))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Camera timed out. Check permissions and try again.".into());
            }
        }
    }
}
