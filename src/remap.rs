//! Platform boundary. Only the selected layout's explicit actions arrive here.
//! Dropping a backend always releases its keyboard registrations.
use crate::Action;
use std::collections::HashMap;

#[cfg(target_os = "linux")]
mod commands;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
use x11::Session;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos::Session;

/// Common evdev/X11 modifier assignments for the editor. The backend checks
/// actual assignments on the connected display before accepting a layout.
pub fn is_modifier(code: u16) -> bool {
    matches!(
        code,
        37 | 50 | 62 | 64 | 66 | 77 | 78 | 92 | 105 | 108 | 133 | 134 | 203..=207
    )
}

#[derive(Default)]
pub struct Remapper {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    session: Option<Session>,
}

impl Remapper {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(&mut self, mut actions: HashMap<u16, Action>) -> Result<(), String> {
        self.stop();
        actions.retain(|_, action| *action != Action::Standard);
        if actions.is_empty() {
            return Ok(());
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            self.session = Some(Session::start(actions)?);
            Ok(())
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        Err("This build supports global remapping on Linux X11 and macOS.".into())
    }

    pub fn stop(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        drop(self.session.take());
    }

    pub fn poll_error(&mut self) -> Option<String> {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if self.session.as_ref()?.finished() {
            return Some(self.session.take()?.failure());
        }
        None
    }
}
