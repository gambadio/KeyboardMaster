//! Only allow predefined shortcuts. No generated commands or automatic bindings.
use crate::{Action, Shortcut};

pub const PRESETS: [(&str, u16); 18] = [
    ("Copy", 54),
    ("Paste", 55),
    ("Undo", 52),
    ("Save", 39),
    ("Find", 41),
    ("Select all", 38),
    ("Cut", 53),
    ("Redo", 52),
    ("New tab", 28),
    ("Close tab", 25),
    ("Print", 33),
    ("Open", 32),
    ("New", 57),
    ("Bold", 56),
    ("Italic", 31),
    ("Refresh", 27),
    ("Zoom in", 21),
    ("Zoom out", 20),
];

pub fn preset(i: usize) -> Action {
    Action::Shortcut(Shortcut {
        code: PRESETS[i].1,
        control: !cfg!(target_os = "macos"),
        command: cfg!(target_os = "macos"),
        shift: i == 7,
        ..Default::default()
    })
}
pub fn function_action(key: &crate::KeyCap) -> Action {
    let function = key.label.to_ascii_uppercase();
    let number = function
        .strip_prefix('F')
        .and_then(|n| n.parse::<usize>().ok());
    match number {
        Some(n @ 1..=12) if !key.code.is_some_and(crate::remap::is_modifier) => preset(n - 1),
        _ => Action::Standard,
    }
}

pub fn ranked(label: &str, preferred: &[usize]) -> Vec<usize> {
    let mut order = vec![];
    let s = label.to_lowercase();
    let f = s
        .strip_prefix('f')
        .and_then(|n| n.parse::<usize>().ok())
        .and_then(|n| n.checked_sub(1));
    let first = PRESETS
        .iter()
        .position(|(name, code)| {
            name.eq_ignore_ascii_case(&s) || crate::code_name(*code).eq_ignore_ascii_case(label)
        })
        .or(f);
    for i in preferred
        .iter()
        .copied()
        .chain(first)
        .chain(0..PRESETS.len())
    {
        if i < PRESETS.len() && !order.contains(&i) {
            order.push(i);
        }
    }
    order
}
#[cfg(target_os = "macos")]
pub fn intelligent(
    label: String,
    ctx: eframe::egui::Context,
) -> std::sync::mpsc::Receiver<Vec<usize>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| {
            let helper = std::env::current_exe()
                .ok()?
                .with_file_name("KeyloomSuggestions");
            let list = PRESETS.map(|p| p.0).join(", ");
            let out = std::process::Command::new(helper)
                .arg(label)
                .arg(list)
                .output()
                .ok()?;
            if !out.status.success() {
                return None;
            }
            let names = serde_json::from_slice::<Vec<String>>(&out.stdout).ok()?;
            Some(
                names
                    .iter()
                    .filter_map(|n| PRESETS.iter().position(|p| p.0.eq_ignore_ascii_case(n)))
                    .collect(),
            )
        })();
        let _ = tx.send(result.unwrap_or_default());
        ctx.request_repaint();
    });
    rx
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starter_layout_never_activates_unconfirmed_keys() {
        let mut library = crate::Library::default();
        let b = library.board_mut();
        b.current_mut().actions = b.keys.iter().map(function_action).collect();
        assert_eq!(
            b.current()
                .actions
                .iter()
                .filter(|a| **a != Action::Standard)
                .count(),
            12
        );
        assert!(b.mappings().is_empty());
        b.bind(1, 67).unwrap();
        assert_eq!(b.mappings().get(&67), Some(&preset(0)));
    }
    #[test]
    fn suggestions_rank_but_cannot_inject_actions() {
        assert_eq!(ranked("F5", &[])[0], 4);
        assert_eq!(ranked("s", &[])[0], 3);
        let choices = ranked("Copy", &[50, 3, 3, 1]);
        assert_eq!(choices.len(), PRESETS.len());
        assert!(choices
            .iter()
            .all(|i| matches!(preset(*i), Action::Shortcut(_))));
    }
}
