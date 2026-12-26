use crate::{code_name, template};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyCap {
    pub label: String,
    pub frame: [f32; 4],
    pub code: Option<u16>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub code: u16,
    pub command: bool,
    pub control: bool,
    pub option: bool,
    pub shift: bool,
}
impl Shortcut {
    pub fn label(self) -> String {
        let mut names = vec![];
        if self.command {
            names.push(if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Super"
            });
        }
        if self.control {
            names.push("Ctrl");
        }
        if self.option {
            names.push(if cfg!(target_os = "macos") {
                "Option"
            } else {
                "Alt"
            });
        }
        if self.shift {
            names.push("Shift");
        }
        let code = code_name(self.code);
        names.push(&code);
        names.join(" + ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Action {
    #[default]
    Standard,
    Shortcut(Shortcut),
    Application(String),
    AppleScript(String),
    Shell(String),
    Disabled,
}
impl Action {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Shortcut(_) => "Keyboard shortcut",
            Self::Application(_) => "Open application",
            Self::AppleScript(_) => "AppleScript",
            Self::Shell(_) => "Terminal command",
            Self::Disabled => "Disable key",
        }
    }
    pub fn summary(&self) -> String {
        match self {
            Self::Shortcut(s) => s.label(),
            Self::Application(path) => path.rsplit('/').next().unwrap_or_default().to_owned(),
            _ => self.kind().to_owned(),
        }
    }
    pub fn script(&self) -> bool {
        matches!(self, Self::Shell(_) | Self::AppleScript(_))
    }
    pub fn valid(&self) -> bool {
        match self {
            Self::Shortcut(s) => (8..=255).contains(&s.code),
            Self::Application(s) => s.starts_with('/') && !s.contains('\0'),
            Self::Shell(s) | Self::AppleScript(s) => {
                !s.trim().is_empty() && s.len() <= 65536 && !s.contains('\0')
            }
            _ => true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layout {
    pub name: String,
    pub actions: Vec<Action>,
}
impl Layout {
    pub fn blank(name: String, count: usize) -> Self {
        Self {
            name,
            actions: vec![Action::Standard; count],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Keyboard {
    pub name: String,
    pub keys: Vec<KeyCap>,
    pub aspect: f32,
    pub photo: Option<String>,
    pub layouts: Vec<Layout>,
    pub layout: usize,
}
impl Keyboard {
    pub fn new(name: String, keys: Vec<KeyCap>, aspect: f32, photo: Option<String>) -> Self {
        let initial = Layout::blank("Everyday".into(), keys.len());
        Self {
            name,
            keys,
            aspect,
            photo,
            layouts: vec![initial],
            layout: 0,
        }
    }
    pub fn current(&self) -> &Layout {
        &self.layouts[self.layout]
    }
    pub fn current_mut(&mut self) -> &mut Layout {
        &mut self.layouts[self.layout]
    }
    pub fn bind(&mut self, index: usize, code: u16) -> Result<(), String> {
        if let Some((i, key)) = self
            .keys
            .iter()
            .enumerate()
            .find(|(i, k)| *i != index && k.code == Some(code))
        {
            return Err(format!(
                "Already mapped to {} (key {}). Clear that mapping first.",
                key.label,
                i + 1
            ));
        }
        self.keys[index].code = Some(code);
        Ok(())
    }
    pub fn confirmed(&self) -> usize {
        self.keys.iter().filter(|k| k.code.is_some()).count()
    }
    pub fn mappings(&self) -> HashMap<u16, Action> {
        self.keys
            .iter()
            .zip(&self.current().actions)
            .filter(|(_, a)| **a != Action::Standard)
            .filter_map(|(k, a)| Some((k.code?, a.clone())))
            .collect()
    }
    pub fn valid(&self) -> bool {
        let mut codes = HashSet::new();
        !self.name.trim().is_empty()
            && !self.keys.is_empty()
            && self.keys.len() <= 512
            && self.aspect.is_finite()
            && self.aspect > 0.0
            && self.aspect < 100.
            && self.keys.iter().all(|k| {
                let [x, y, w, h] = k.frame;
                x >= 0.
                    && y >= 0.
                    && w > 0.
                    && h > 0.
                    && x + w <= 1.001
                    && y + h <= 1.001
                    && k.code
                        .is_none_or(|c| (8..=255).contains(&c) && codes.insert(c))
            })
            && self.layout < self.layouts.len()
            && self.layouts.iter().all(|l| {
                !l.name.trim().is_empty()
                    && l.actions.len() == self.keys.len()
                    && l.actions.iter().all(Action::valid)
            })
            && self.photo.as_ref().is_none_or(|s| {
                s.strip_suffix(".jpg").is_some_and(|stem| {
                    !stem.is_empty() && stem.bytes().all(|c| c.is_ascii_digit())
                })
            })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Library {
    pub version: u8,
    pub keyboards: Vec<Keyboard>,
    pub selected: usize,
}
impl Default for Library {
    fn default() -> Self {
        let (keys, aspect) = template(0);
        Self {
            version: 1,
            keyboards: vec![Keyboard::new("Studio keyboard".into(), keys, aspect, None)],
            selected: 0,
        }
    }
}
impl Library {
    pub fn board(&self) -> &Keyboard {
        &self.keyboards[self.selected]
    }
    pub fn board_mut(&mut self) -> &mut Keyboard {
        &mut self.keyboards[self.selected]
    }
    pub fn valid(&self) -> bool {
        self.version == 1
            && self.selected < self.keyboards.len()
            && self.keyboards.iter().all(Keyboard::valid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calibration_is_unique_across_layouts() {
        let mut lib = Library::default();
        let k = lib.board_mut();
        k.bind(1, 67).unwrap();
        assert!(k.bind(2, 67).is_err());
        assert!(k.keys[2].code.is_none());
        k.current_mut().actions[1] = Action::Disabled;
        k.layouts.push(Layout::blank("Office".into(), k.keys.len()));
        k.layout = 1;
        assert!(k.mappings().is_empty());
        k.layout = 0;
        assert_eq!(k.mappings().get(&67), Some(&Action::Disabled));
        k.keys[1].code = None;
        assert!(k.mappings().is_empty());
        assert!(lib.valid());
    }
    #[test]
    fn unsafe_photos_and_invalid_data_do_not_load() {
        let mut lib = Library::default();
        lib.board_mut().photo = Some("../1.jpg".into());
        assert!(!lib.valid());
        lib.board_mut().photo = None;
        lib.board_mut().current_mut().actions.pop();
        assert!(!lib.valid());
    }
}
