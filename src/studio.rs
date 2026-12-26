use crate::{
    board,
    input::Recorder,
    keyboard::TEMPLATES,
    photo::PhotoSetup,
    remap::{self, Remapper},
    storage::Store,
    suggestions,
    theme::*,
    tray::{Event, Tray},
    Action, KeyCap, Keyboard, Layout as Profile, Library, Shortcut,
};
use eframe::egui;
use eframe::egui::*;
use std::collections::HashSet;

mod dialogs;
mod inspector;
mod workspace;

#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    Add,
    NewLayout,
    RenameKeyboard,
    RenameLayout,
    DeleteKeyboard,
    DeleteLayout,
    Activate,
    Reset,
}

#[derive(Clone, Copy, PartialEq)]
enum Seed {
    Blank,
    Copy,
    Functions,
}

#[cfg(target_os = "macos")]
const RESET_CHORD: &str = "Ctrl + Option + Cmd + Esc";
#[cfg(not(target_os = "macos"))]
const RESET_CHORD: &str = "Ctrl + Alt + Super + Esc";

pub struct Studio {
    store: Store,
    lib: Library,
    logo: TextureHandle,
    photo: Option<TextureHandle>,
    photos_on: bool,
    setup: Option<PhotoSetup>,
    selected: usize,
    draft: Action,
    preferred: Vec<usize>,
    #[cfg(target_os = "macos")]
    ranking: Option<std::sync::mpsc::Receiver<Vec<usize>>>,
    tilt: f32,
    dialog: Option<Dialog>,
    name: String,
    seed: Seed,
    review_all: bool,
    template: usize,
    guide: bool,
    recorder: Option<Recorder>,
    message: Option<(String, bool)>,
    unsaved: bool,
    tray: Option<Tray>,
    hidden: bool,
    quitting: bool,
    active: bool,
    running: bool,
    engine: Remapper,
}
fn distinct_name<'a>(base: &str, existing: impl Iterator<Item = &'a str>) -> String {
    let base = base.trim();
    let used: HashSet<_> = existing.collect();
    let mut candidate = base.to_owned();
    let mut number = 2;
    while used.contains(candidate.as_str()) {
        candidate = format!("{base} {number}");
        number += 1;
    }
    candidate
}

impl Studio {
    pub fn new(ctx: &Context, store: Store, lib: Library) -> Self {
        setup(ctx);
        let logo = texture(
            ctx,
            "Keyloom",
            image::load_from_memory(crate::ICON)
                .unwrap()
                .thumbnail(96, 96),
        );
        let mut s = Self {
            store,
            lib,
            logo,
            photo: None,
            photos_on: true,
            setup: None,
            selected: 0,
            draft: Action::Standard,
            preferred: vec![],
            #[cfg(target_os = "macos")]
            ranking: None,
            tilt: 26.,
            dialog: None,
            name: String::new(),
            seed: Seed::Blank,
            review_all: false,
            template: 0,
            guide: false,
            recorder: None,
            message: None,
            unsaved: false,
            tray: Tray::start(ctx),
            hidden: false,
            quitting: false,
            active: false,
            running: false,
            engine: Remapper::new(),
        };
        s.load_keyboard(ctx);
        s
    }
    fn board(&self) -> &Keyboard {
        self.lib.board()
    }
    fn note(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), false));
    }
    fn error(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), true));
    }
    fn save(&mut self) {
        match self.store.save(&self.lib) {
            Ok(()) => {
                self.unsaved = false;
            }
            Err(e) => {
                self.unsaved = true;
                self.error(format!("Could not save changes. {e}"))
            }
        }
    }
    fn select(&mut self, index: usize) {
        self.selected = index;
        self.draft = self.board().current().actions[index].clone();
        self.preferred.clear();
        #[cfg(target_os = "macos")]
        {
            self.ranking = None;
        }
        self.message = None;
        self.recorder = None;
    }
    fn load_keyboard(&mut self, ctx: &Context) {
        self.revert();
        self.select(
            self.board()
                .keys
                .iter()
                .position(|k| k.label == "F1")
                .unwrap_or(0),
        );
        self.photos_on = true;
        self.load_texture(ctx);
    }
    fn load_texture(&mut self, ctx: &Context) {
        self.photo = None;
        if let Some(name) = &self.board().photo {
            match image::open(self.store.0.join(name)) {
                Ok(img) => self.photo = Some(texture(ctx, "Keyboard", img)),
                Err(_) => self.error("Photo unavailable. You can still use your saved keys."),
            }
        }
    }
    fn add(&mut self, ctx: &Context, name: String, keys: Vec<KeyCap>, jpeg: Vec<u8>, aspect: f32) {
        let photo = if jpeg.is_empty() {
            None
        } else {
            match self.store.add_photo(&jpeg) {
                Ok(path) => Some(path),
                Err(e) => {
                    self.error(e.to_string());
                    return;
                }
            }
        };
        let name = distinct_name(&name, self.lib.keyboards.iter().map(|b| b.name.as_str()));
        let new = Keyboard::new(name, keys, aspect, photo);
        if !new.valid() {
            self.error("Review key positions and keyboard name.");
            return;
        }
        self.lib.selected = self.lib.keyboards.len();
        self.lib.keyboards.push(new);
        self.load_keyboard(ctx);
        self.setup = None;
        self.start_guide();
        self.save();
    }
    fn revert(&mut self) {
        self.engine.stop();
        self.running = false;
        self.active = false;
        self.guide = false;
        self.recorder = None;
    }
    fn activate(&mut self) {
        self.revert();
        if self.board().mappings().is_empty() {
            self.note("Map a physical key and save a custom action to activate this layout.");
            return;
        }
        if self.unsaved {
            self.error("Save your changes before activating.");
            return;
        }
        // Check platform support, conflicts and all actions before claiming success.
        match self.engine.start(self.board().mappings()) {
            Err(e) => self.error(e),
            Ok(()) => {
                self.engine.stop();
                self.active = true;
                self.note(format!(
                    "Active in other apps. Emergency reset is {RESET_CHORD}."
                ));
            }
        }
    }
    fn suspend_or_resume(&mut self, focused: bool) {
        if let Some(e) = self.engine.poll_error() {
            self.revert();
            self.error(e);
        }
        if self.active && !focused && !self.running {
            match self.engine.start(self.board().mappings()) {
                Ok(()) => self.running = true,
                Err(e) => {
                    self.revert();
                    self.error(e);
                }
            }
        } else if self.running && focused {
            self.engine.stop();
            self.running = false;
        }
    }
    fn start_guide(&mut self) {
        self.revert();
        self.guide = true;
        self.review_all = self.board().confirmed() == self.board().keys.len();
        self.select(
            self.board()
                .keys
                .iter()
                .position(|k| k.code.is_none())
                .unwrap_or(0),
        );
        self.recorder = Some(Recorder::new(false));
    }
    fn advance(&mut self) {
        let next = (self.selected + 1..self.board().keys.len())
            .find(|&i| self.review_all || self.board().keys[i].code.is_none());
        if let Some(i) = next {
            self.select(i);
            self.recorder = Some(Recorder::new(false));
        } else {
            self.recorder = None;
            self.guide = false;
            let remaining = self.board().keys.len() - self.board().confirmed();
            self.note(if remaining == 0 {
                "All keys mapped. Choose a key to customize.".into()
            } else {
                format!("{remaining} keys left at standard. Resume mapping anytime.")
            });
        }
    }
    fn record(&mut self, ctx: &Context) {
        let Some(rec) = &mut self.recorder else {
            return;
        };
        let shortcut = rec.shortcut;
        let Some(value) = rec.next(ctx) else { return };
        // A recorded Space or Enter must not also click the focused button.
        ctx.input_mut(|i| {
            i.events
                .retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)))
        });
        if shortcut {
            self.draft = Action::Shortcut(value);
            self.recorder = None;
            self.message = None;
        } else {
            if let Err(e) = self.lib.board_mut().bind(self.selected, value.code) {
                self.error(e);
                return;
            }
            self.recorder = None;
            self.message = None;
            if self.guide {
                self.advance();
            }
            self.save();
        }
    }
    fn background(&mut self, ctx: &Context) {
        while let Some(event) = self.tray.as_ref().and_then(|t| t.events.try_recv().ok()) {
            match event {
                Event::Show | Event::Offline => {
                    if matches!(event, Event::Offline) {
                        self.tray = None;
                    }
                    if self.hidden {
                        self.load_texture(ctx);
                    }
                    self.hidden = false;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                Event::Revert => {
                    self.revert();
                    self.dialog = None;
                    self.note("Standard keyboard restored.");
                }
                Event::Quit => {
                    self.quitting = true;
                    self.revert();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        if !self.quitting && ctx.input(|i| i.viewport().close_requested()) && self.tray.is_some() {
            self.hidden = true;
            self.photo = None;
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.background(ctx);
        let focused = !self.hidden && ctx.input(|i| i.focused);
        self.suspend_or_resume(focused);
        if !focused && self.recorder.take().is_some() {
            self.guide = false;
            self.note("Recording paused when Keyloom lost focus.");
        }
        if self.hidden || self.quitting {
            return;
        }
        if focused && self.dialog.is_none() {
            self.record(ctx);
        }
        self.top_bar(ctx);
        self.footer(ctx);
        if self.setup.is_some() {
            CentralPanel::default()
                .frame(Frame::NONE.inner_margin(24).fill(PAPER))
                .show(ctx, |ui| {
                    if let Some((name, keys, jpeg, aspect)) = self.setup.as_mut().unwrap().show(ui)
                    {
                        self.add(ctx, name, keys, jpeg, aspect);
                    }
                });
        } else {
            SidePanel::right("inspector")
                .exact_width(314.)
                .resizable(false)
                .frame(
                    Frame::NONE
                        .fill(WHITE)
                        .inner_margin(Margin::symmetric(24, 22)),
                )
                .show(ctx, |ui| {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.inspector(ui));
                });
            CentralPanel::default()
                .frame(
                    Frame::NONE
                        .fill(PAPER)
                        .inner_margin(Margin::symmetric(30, 24)),
                )
                .show(ctx, |ui| self.workspace(ui));
        }
        self.show_dialog(ctx);
    }
}
