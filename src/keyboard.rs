use crate::KeyCap;
use eframe::egui::Key;

pub const TEMPLATES: [&str; 4] = ["Laptop", "Full size", "Number pad", "Compact 60%"];

// Each row lists the printed legend and optional width in units of one key.
// All positions use top-left photo coordinates, independent of screen DPI.
const ALPHA: [&str; 4] = [
    "` 1 2 3 4 5 6 7 8 9 0 - = Backspace:2",
    "Tab:1.5 Q W E R T Y U I O P [ ] \\:1.5",
    "Caps:1.75 A S D F G H J K L ; ' Enter:2.25",
    "Shift:2.25 Z X C V B N M , . / Shift:2.75",
];
const PAD: [&str; 5] = [
    "Num / * -",
    "7 8 9 +:1:2",
    "4 5 6",
    "1 2 3 Enter:1:2",
    "0:2 .",
];

pub fn template(kind: usize) -> (Vec<KeyCap>, f32) {
    let (width, height) = match kind {
        1 => (23., 6.4),
        2 => (4., 5.),
        3 => (15., 5.),
        _ => (15., 6.),
    };
    let mut keys = Vec::new();
    let mut row = |mut x: f32, y: f32, s: &str| {
        for part in s.split_whitespace() {
            let mut items = part.split(':');
            let label = items.next().unwrap();
            let mut unit = || {
                items
                    .next()
                    .map(|n| n.parse::<f32>().unwrap())
                    .unwrap_or(1.)
            };
            let w = unit();
            let h = unit();
            if label != "_" {
                keys.push(KeyCap {
                    label: label.into(),
                    frame: [
                        (x + 0.035) / width,
                        (y + 0.035) / height,
                        (w - 0.07) / width,
                        (h - 0.07) / height,
                    ],
                    code: None,
                });
            }
            x += w;
        }
    };
    if kind != 2 {
        if kind == 0 {
            row(
                0.,
                0.,
                "Esc:1.5 F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 Del:1.5",
            );
        } else if kind == 1 {
            row(
                0.,
                0.,
                "Esc _ F1 F2 F3 F4 _:0.5 F5 F6 F7 F8 _:0.5 F9 F10 F11 F12 _:0.5 Prt Scr Pause",
            );
        }
        let y = match kind {
            1 => 1.4,
            3 => 0.,
            _ => 1.,
        };
        for (i, labels) in ALPHA.iter().enumerate() {
            row(0., i as f32 + y, labels);
        }
        if kind == 0 {
            row(
                0.,
                5.,
                "Fn Ctrl Alt:1.25 Cmd:1.25 Space:5 Cmd:1.25 Alt:1.25 ← ↑:1:0.5 →",
            );
            row(13., 5.5, "↓:1:0.5");
        } else {
            row(
                0.,
                y + 4.,
                "Ctrl:1.25 Super:1.25 Alt:1.25 Space:6.25 Alt:1.25 Super:1.25 Menu:1.25 Ctrl:1.25",
            );
        }
        if kind == 1 {
            row(15.5, 1.4, "Ins Home PgUp");
            row(15.5, 2.4, "Del End PgDn");
            row(16.5, 4.4, "↑");
            row(15.5, 5.4, "← ↓ →");
        }
    }
    if kind == 1 || kind == 2 {
        for (i, labels) in PAD.iter().enumerate() {
            row(width - 4., height - 5. + i as f32, labels);
        }
    }
    keys.sort_by(|a, b| {
        a.frame[1]
            .total_cmp(&b.frame[1])
            .then(a.frame[0].total_cmp(&b.frame[0]))
    });
    (keys, width / height)
}

// The persisted code is the Linux evdev position + 8 (the standard XKB mapping).
// In particular, keypad Enter and the return key have different identities.
const ROWS: &[(u16, &str)] = &[
    (9, "Esc 1 2 3 4 5 6 7 8 9 0 - = Backspace Tab Q W E R T Y U I O P [ ] Enter Ctrl A S D F G H J K L ; ' ` Shift \\ Z X C V B N M , . /"),
    (62, "RShift Pad* Alt Space Caps F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 Num Scroll Pad7 Pad8 Pad9 Pad- Pad4 Pad5 Pad6 Pad+ Pad1 Pad2 Pad3 Pad0 Pad."),
    (94, "ISO F11 F12"), (104, "PadEnter RCtrl Pad/ Print RAlt"),
    (110, "Home ↑ PgUp ← → End ↓ PgDn Ins Del"), (127,"Pause"), (133,"Super RSuper Menu"),
    (191, "F13 F14 F15 F16 F17 F18 F19 F20 F21 F22 F23 F24"),
];
pub fn code_name(code: u16) -> String {
    ROWS.iter()
        .find_map(|(first, labels)| {
            labels
                .split_whitespace()
                .nth(code.checked_sub(*first)? as usize)
        })
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Code {code}"))
}

pub fn key_code(key: Key) -> Option<u16> {
    use Key::*;
    let label = match key {
        ArrowLeft => "←",
        ArrowRight => "→",
        ArrowUp => "↑",
        ArrowDown => "↓",
        Minus => "-",
        Quote => "'",
        Escape => "Esc",
        PageUp => "PgUp",
        PageDown => "PgDn",
        Insert => "Ins",
        Delete => "Del",
        _ => key.symbol_or_name(),
    };
    ROWS.iter().find_map(|(first, labels)| {
        labels
            .split_whitespace()
            .position(|s| s == label)
            .map(|i| *first + i as u16)
    })
}

// Translate physical positions to Carbon virtual key codes. Unknown vendor
// keys must not silently turn into unrelated Mac shortcuts.
#[cfg(any(test, target_os = "macos"))]
pub fn mac_code(code: u16) -> Option<u16> {
    let mac = match code {
        9..=23 => [53, 18, 19, 20, 21, 23, 22, 26, 28, 25, 29, 27, 24, 51, 48][(code - 9) as usize],
        24..=37 => [12, 13, 14, 15, 17, 16, 32, 34, 31, 35, 33, 30, 36, 59][(code - 24) as usize],
        38..=51 => [0, 1, 2, 3, 5, 4, 38, 40, 37, 41, 39, 50, 56, 42][(code - 38) as usize],
        52..=66 => [6, 7, 8, 9, 11, 45, 46, 43, 47, 44, 60, 67, 58, 49, 57][(code - 52) as usize],
        67..=77 => [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 71][(code - 67) as usize],
        79..=91 => [89, 91, 92, 78, 86, 87, 88, 69, 83, 84, 85, 82, 65][(code - 79) as usize],
        94 => 10,
        95 => 103,
        96 => 111,
        104 => 76,
        105 => 62,
        106 => 75,
        108 => 61,
        110..=119 => [115, 126, 116, 123, 124, 119, 125, 121, 114, 117][(code - 110) as usize],
        133 => 55,
        134 => 54,
        191..=198 => [105, 107, 113, 106, 64, 79, 80, 90][(code - 191) as usize],
        _ => return None,
    };
    Some(mac)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn geometry_in_bounds_and_separated() {
        for (kind, count) in [78, 104, 17, 61].into_iter().enumerate() {
            let (keys, _) = template(kind);
            assert_eq!(keys.len(), count);
            for (i, key) in keys.iter().enumerate() {
                let [x, y, w, h] = key.frame;
                assert!(x >= 0. && y >= 0. && x + w <= 1. && y + h <= 1. && key.code.is_none());
                for other in &keys[..i] {
                    let [a, b, c, d] = other.frame;
                    assert!(x + w <= a || a + c <= x || y + h <= b || b + d <= y);
                }
            }
        }
    }
    #[test]
    fn mac_shortcuts_are_unambiguous() {
        let mut occupied = std::collections::HashSet::new();
        for mac in (8..=255).filter_map(mac_code) {
            assert!(occupied.insert(mac));
        }
        assert_eq!(mac_code(9), Some(53));
        assert_eq!(mac_code(38), Some(0));
        assert_eq!(mac_code(54), Some(8));
        assert_eq!(mac_code(55), Some(9));
        assert_eq!(mac_code(255), None);
    }
    #[test]
    fn physical_positions() {
        for (key, code) in [
            (Key::A, 38),
            (Key::Num0, 19),
            (Key::F12, 96),
            (Key::Tab, 23),
            (Key::Space, 65),
            (Key::ArrowUp, 111),
        ] {
            assert_eq!(key_code(key), Some(code));
        }
        assert_eq!(code_name(104), "PadEnter");
    }
}
