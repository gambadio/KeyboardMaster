//! X11 passive key grabs, never a desktop-wide key listener. One worker owns
//! one X connection. Its closure releases every grab, including on failure.
use super::commands::{self, Shell};
use crate::Action;
use keymap::Keymap;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::{
    collections::{HashMap, HashSet},
    os::unix::net::UnixStream,
    thread::{self, JoinHandle},
};
use x11rb::{
    connection::Connection,
    protocol::{
        xproto::{ConnectionExt, GrabMode, ModMask, Window, KEY_PRESS_EVENT, KEY_RELEASE_EVENT},
        xtest::ConnectionExt as _,
        Event,
    },
    rust_connection::RustConnection,
    CURRENT_TIME, NONE,
};

mod keymap;
#[cfg(test)]
mod tests;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(super) struct Session {
    stop: UnixStream,
    worker: Option<JoinHandle<std::result::Result<(), String>>>,
}

impl Session {
    pub fn start(actions: HashMap<u16, Action>) -> std::result::Result<Self, String> {
        let kind = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
        if kind == "wayland" || (kind != "x11" && std::env::var_os("WAYLAND_DISPLAY").is_some()) {
            return Err(
                "Global remapping needs an X11 login session. Editing works on Wayland.".into(),
            );
        }
        Self::open(actions).map_err(|err| err.to_string())
    }

    fn open(actions: HashMap<u16, Action>) -> Result<Self> {
        let backend = Backend::register(actions)?;
        let (stop, signal) = UnixStream::pair()?;
        let worker = thread::Builder::new()
            .name("keyloom-x11".into())
            .spawn(move || backend.run(signal).map_err(|err| err.to_string()))?;
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }

    pub fn finished(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
    }

    pub fn failure(mut self) -> String {
        match self.worker.take().unwrap().join() {
            Ok(Err(reason)) => reason,
            _ => "The keyboard service stopped.".into(),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stop.shutdown(std::net::Shutdown::Both);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct Backend {
    conn: RustConnection,
    root: Window,
    map: Keymap,
    actions: HashMap<u8, Action>,
}

impl Backend {
    fn register(actions: HashMap<u16, Action>) -> Result<Self> {
        let (conn, screen) = x11rb::connect(None)
            .map_err(|_| "No X11 display. Log in to an X11 session to activate a layout.")?;
        let root = conn.setup().roots[screen].root;
        let map = Keymap::read(&conn)?;
        if actions.values().any(|a| matches!(a, Action::Shortcut(_))) {
            conn.xtest_get_version(2, 2)?
                .reply()
                .map_err(|_| "Keyboard shortcuts need XTEST.")?;
        }
        let mut backend = Self {
            conn,
            root,
            map,
            actions: HashMap::new(),
        };
        for (code, action) in actions {
            commands::validate(&action)?;
            if let Action::Shortcut(ref shortcut) = action {
                backend.map.chord(shortcut)?;
            }
            backend.actions.insert(backend.map.code(code)?, action);
        }
        backend
            .grab(backend.map.escape, backend.map.emergency)
            .map_err(|_| {
                "Ctrl+Alt+Super+Escape is already in use. Free it to enable emergency revert."
            })?;
        for &key in backend.actions.keys() {
            backend.grab(key, 0).map_err(|_| {
                format!("Another X11 shortcut owns keycode {key}. Restore that key to Standard.")
            })?;
        }
        Ok(backend)
    }

    fn grab(&self, key: u8, modifiers: u16) -> Result<()> {
        // Sync only the keyboard until ungrab_keyboard in the handler. Without
        // this, a second key arriving in the same X11 packet can be swallowed.
        for &locks in &self.map.locks {
            self.conn
                .grab_key(
                    false,
                    self.root,
                    (modifiers | locks).into(),
                    key,
                    GrabMode::ASYNC,
                    GrabMode::SYNC,
                )?
                .check()?;
        }
        Ok(())
    }

    fn run(self, stop: UnixStream) -> Result<()> {
        let mut shell = Shell::default();
        let mut held = HashSet::new();
        let mut lifted = HashSet::new();
        let immediate = Timespec::default();
        let interval = Timespec {
            tv_sec: 0,
            tv_nsec: 40_000_000,
        };
        loop {
            // Poll sleeps indefinitely unless a command needs reaping or a
            // one-shot action is waiting for its trigger to be released.
            let mut fds = [
                PollFd::new(&stop, PollFlags::IN),
                PollFd::new(self.conn.stream(), PollFlags::IN),
            ];
            let busy = shell.running() || !held.is_empty();
            let pending = self.conn.poll_for_event()?;
            // Another physical key in the same packet can freeze the keyboard
            // again before XTEST delivers our chord. Rearm its target only
            // after those queued grabs are drained, preventing an action loop.
            if pending.is_none() && !lifted.is_empty() {
                for key in lifted.drain() {
                    self.grab(key, 0)?;
                }
                continue;
            }
            let timeout = if pending.is_some() {
                Some(&immediate)
            } else {
                busy.then_some(&interval)
            };
            loop {
                match poll(&mut fds, timeout) {
                    Err(rustix::io::Errno::INTR) => continue,
                    other => {
                        other?;
                        break;
                    }
                }
            }
            if !fds[0].revents().is_empty() {
                return Ok(());
            }
            shell.check()?;
            if !held.is_empty() {
                // Discard the transient bitset immediately. Never retain
                // anything besides which assigned action is still pressed.
                let state = self.conn.query_keymap()?.reply()?.keys;
                held.retain(|&code: &u8| state[usize::from(code / 8)] & (1 << (code % 8)) != 0);
            }
            let event = match pending {
                Some(event) => event,
                None => match self.conn.poll_for_event()? {
                    Some(event) => event,
                    None => continue,
                },
            };
            match event {
                Event::KeyPress(e) if e.response_type & 0x80 == 0 => {
                    // End the implicit active grab promptly so rolling over
                    // another key does not trap it in this client.
                    self.conn.ungrab_keyboard(CURRENT_TIME)?;
                    self.conn.flush()?;
                    let state = u16::from(e.state) & 0xff;
                    if e.detail == self.map.escape
                        && state & self.map.emergency == self.map.emergency
                    {
                        return Err("Emergency revert. Standard keyboard restored.".into());
                    }
                    if !self.map.locks.contains(&state) {
                        continue;
                    }
                    match self.actions.get(&e.detail) {
                        Some(Action::Shortcut(shortcut)) => {
                            let chord = self.map.chord(shortcut)?;
                            // Ordinary replacement keys repeat. Fire a command
                            // shortcut only once per physical press.
                            if chord.len() == 1 || held.insert(e.detail) {
                                self.send(e.detail, &chord, &mut lifted)?;
                            }
                        }
                        Some(Action::Application(path)) if held.insert(e.detail) => {
                            commands::open_application(path)?
                        }
                        Some(Action::Shell(body)) if held.insert(e.detail) => shell.run(body)?,
                        _ => {}
                    }
                }
                Event::Error(_) => return Err("X11 rejected a keyboard request.".into()),
                _ => {}
            }
        }
    }

    fn send(&self, source: u8, chord: &[u8], lifted: &mut HashSet<u8>) -> Result<()> {
        // A -> B must not trigger B's own binding. Temporarily lift only the
        // target's bare grabs. Batch the chord so all releases are queued
        // before waiting for the server to report an error.
        let key = *chord.last().ok_or("Shortcut has no target.")?;
        let restore = chord.len() == 1 && self.actions.contains_key(&key);
        if restore {
            for &locks in &self.map.locks {
                self.conn.ungrab_key(key, self.root, locks.into())?;
            }
        }
        let mut sent = Vec::with_capacity(chord.len() * 2);
        // XTEST ignores a press on a key still physically down. Release a
        // self-targeted source first so A -> Ctrl+A works even on slow taps.
        if source == key {
            sent.push(
                self.conn
                    .xtest_fake_input(KEY_RELEASE_EVENT, key, 0, NONE, 0, 0, 0)?,
            );
        }
        for &code in chord {
            sent.push(
                self.conn
                    .xtest_fake_input(KEY_PRESS_EVENT, code, 0, NONE, 0, 0, 0)?,
            );
        }
        for &code in chord.iter().rev() {
            sent.push(
                self.conn
                    .xtest_fake_input(KEY_RELEASE_EVENT, code, 0, NONE, 0, 0, 0)?,
            );
        }
        if restore {
            lifted.insert(key);
        }
        for request in sent {
            request.check()?;
        }
        Ok(())
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        let _ = self.conn.ungrab_keyboard(CURRENT_TIME);
        if let Ok(request) = self.conn.ungrab_key(0u8, self.root, ModMask::ANY) {
            let _ = request.check();
        }
    }
}
