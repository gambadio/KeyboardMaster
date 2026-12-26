//! The physical-key recorder exists only while the user is actively binding.
//! On X11, register just on our focused window to distinguish keypad, modifier,
//! and extra keys that egui groups together or doesn't emit as Event::Key.
#[cfg(target_os = "linux")]
use crate::remap;
use crate::{key_code, Shortcut};
use eframe::egui;
#[cfg(target_os = "linux")]
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    rust_connection::RustConnection,
};

pub struct Recorder {
    pub shortcut: bool,
    #[cfg(target_os = "linux")]
    live: Option<RustConnection>,
}
impl Recorder {
    pub fn new(shortcut: bool) -> Self {
        Self {
            shortcut,
            #[cfg(target_os = "linux")]
            live: Self::listen(),
        }
    }
    #[cfg(target_os = "linux")]
    fn listen() -> Option<RustConnection> {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return None;
        }
        let (connection, _) = x11rb::connect(None).ok()?;
        let target = connection.get_input_focus().ok()?.reply().ok()?.focus;
        if target <= 1 || connection.setup().roots.iter().any(|s| s.root == target) {
            return None;
        }
        connection
            .change_window_attributes(
                target,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::KEY_PRESS),
            )
            .ok()?
            .check()
            .ok()?;
        Some(connection)
    }
    pub fn next(&mut self, ctx: &egui::Context) -> Option<Shortcut> {
        #[cfg(target_os = "linux")]
        if let Some(c) = &self.live {
            while let Ok(Some(event)) = c.poll_for_event() {
                if let Event::KeyPress(e) = event {
                    let code = u16::from(e.detail);
                    if self.shortcut && remap::is_modifier(code) {
                        continue;
                    }
                    return Some(Shortcut {
                        code,
                        command: e.state.contains(KeyButMask::MOD4),
                        shift: e.state.contains(KeyButMask::SHIFT),
                        option: e.state.contains(KeyButMask::MOD1),
                        control: e.state.contains(KeyButMask::CONTROL),
                    });
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(25));
            return None;
        }
        ctx.input(|input| {
            input.events.iter().find_map(|ev| {
                if let egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = ev
                {
                    Some(Shortcut {
                        code: key_code(physical_key.unwrap_or(*key))?,
                        command: modifiers.mac_cmd,
                        option: modifiers.alt,
                        control: modifiers.ctrl,
                        shift: modifiers.shift,
                    })
                } else {
                    None
                }
            })
        })
    }
}
