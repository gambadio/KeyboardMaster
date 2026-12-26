//! Resolve modifier keycodes once from the active server. Grab every combination
//! of toggle locks while leaving ordinary modifier shortcuts to the desktop.
use super::Result;
use crate::Shortcut;
use x11rb::{
    connection::Connection, protocol::xproto::ConnectionExt, rust_connection::RustConnection,
};

pub(super) struct Keymap {
    min: u8,
    max: u8,
    modifiers: Vec<u8>,
    // Keycode and X11 modifier bit for Shift, Control, Alt, Super.
    keys: [(u8, u16); 4],
    pub escape: u8,
    pub emergency: u16,
    pub locks: Vec<u16>,
}

impl Keymap {
    pub fn read(conn: &RustConnection) -> Result<Self> {
        let min = conn.setup().min_keycode;
        let max = conn.setup().max_keycode;
        let keyboard = conn.get_keyboard_mapping(min, max - min + 1)?.reply()?;
        let map = conn.get_modifier_mapping()?.reply()?;
        let width = usize::from(keyboard.keysyms_per_keycode);
        let columns = usize::from(map.keycodes_per_modifier());
        if width == 0 || columns == 0 {
            return Err("No keyboard modifier map is available.".into());
        }
        let symbols = |code: u8| {
            let start = usize::from(code.saturating_sub(min)) * width;
            keyboard
                .keysyms
                .get(start..start + width)
                .unwrap_or_default()
        };
        let mut locks = vec![0u16];
        let mut keys = [(0, 0); 4];
        for (index, codes) in map.keycodes.chunks(columns).enumerate() {
            let mask = 1u16 << index;
            let mut is_lock = false;
            for &code in codes.iter().filter(|&&c| c != 0) {
                match symbols(code).first().copied() {
                    Some(0xffe5 | 0xffe6 | 0xff7f | 0xff14) => is_lock = true,
                    Some(sym) => {
                        // X keysyms for left and right Shift, Control, Alt and Super.
                        let position = match sym {
                            0xffe1 | 0xffe2 => 0,
                            0xffe3 | 0xffe4 => 1,
                            0xffe9 | 0xffea => 2,
                            0xffeb | 0xffec => 3,
                            _ => continue,
                        };
                        if keys[position].0 == 0 {
                            keys[position] = (code, mask);
                        }
                    }
                    None => {}
                }
            }
            if is_lock {
                for i in 0..locks.len() {
                    locks.push(locks[i] | mask);
                }
            }
        }
        let escape = (min..=max)
            .find(|&c| symbols(c).first() == Some(&0xff1b))
            .ok_or("Escape is required for emergency revert.")?;
        let emergency = keys[1].1 | keys[2].1 | keys[3].1;
        if emergency.count_ones() != 3 {
            return Err("Control, Alt and Super are required for emergency revert.".into());
        }
        Ok(Self {
            min,
            max,
            modifiers: map.keycodes,
            keys,
            escape,
            emergency,
            locks,
        })
    }

    pub fn code(&self, code: u16) -> Result<u8> {
        let key = u8::try_from(code).map_err(|_| "Invalid X11 keycode.")?;
        if !(self.min..=self.max).contains(&key) {
            return Err("The layout contains a key the X server doesn't support.".into());
        }
        if self.modifiers.contains(&key) || super::super::is_modifier(code) {
            return Err("Leave modifier and lock keys at Standard.".into());
        }
        Ok(key)
    }

    pub fn chord(&self, shortcut: &Shortcut) -> Result<Vec<u8>> {
        let target = self.code(shortcut.code)?;
        if target == self.escape && shortcut.command && shortcut.control && shortcut.option {
            return Err("Ctrl+Alt+Super+Escape is reserved for emergency revert.".into());
        }
        let mut chord = Vec::with_capacity(5);
        let selected = [
            shortcut.shift,
            shortcut.control,
            shortcut.option,
            shortcut.command,
        ];
        for (used, (code, _)) in selected.into_iter().zip(self.keys) {
            if used {
                if code == 0 {
                    return Err("A shortcut modifier is not available.".into());
                }
                chord.push(code);
            }
        }
        chord.push(target);
        Ok(chord)
    }
}
