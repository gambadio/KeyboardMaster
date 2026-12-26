//! The editor owns the only full-size image while a keyboard is being set up.
//! Decoding, scanning and encoding run off the UI thread, never in the tray.
mod straighten;
use crate::{
    detection,
    keyboard::TEMPLATES as LAYOUTS,
    template,
    theme::{primary, MUTED, PALE, TEAL},
    KeyCap,
};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Button, Color32, FontId, Layout, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextEdit, TextureHandle, Ui,
};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage};
use std::{
    io::Cursor,
    path::PathBuf,
    sync::{mpsc, Arc},
};

type Frame = [f32; 4];
type Saved = (String, Vec<KeyCap>, Vec<u8>, f32);

pub struct PhotoSetup {
    editor: Option<Editor>,
    worker: Option<mpsc::Receiver<Result<Work, String>>>,
    error: String,
    cameras: Vec<PathBuf>,
    device: usize,
    path: String,
    path_visible: bool,
}

enum Work {
    Review(RgbImage, Vec<KeyCap>, bool),
    Done(Saved),
}

impl PhotoSetup {
    pub fn new() -> Self {
        let cameras = camera::devices();
        Self {
            editor: None,
            worker: None,
            error: String::new(),
            cameras,
            device: 0,
            path: String::new(),
            path_visible: false,
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<Saved> {
        if let Some(worker) = &self.worker {
            match worker.try_recv() {
                Ok(Ok(Work::Review(image, keys, auto))) => {
                    let mut next = Editor::new(ui, image, keys, auto);
                    if let Some(mut old) = self.editor.take() {
                        old.tool = Tool::Edit;
                        old.corners.clear();
                        next.name = old.name.clone();
                        next.before = Some(Box::new(old));
                    }
                    self.editor = Some(next);
                }
                Ok(Ok(Work::Done(saved))) => {
                    self.worker = None;
                    return Some(saved);
                }
                Ok(Err(error)) => self.error = error,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = "Photo processing stopped. Try another photo.".into()
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.add_space(ui.available_height() * 0.35);
                    ui.vertical_centered(|ui| {
                        ui.spinner();
                        ui.label(
                            if self
                                .editor
                                .as_ref()
                                .is_some_and(|e| e.tool == Tool::Straighten)
                            {
                                "Straightening photo and finding keys…"
                            } else if self.editor.is_some() {
                                "Saving keyboard…"
                            } else {
                                "Finding keys…"
                            },
                        );
                    });
                    return None;
                }
            }
            self.worker = None;
        }
        if !self.error.is_empty() {
            ui.colored_label(Color32::from_rgb(173, 63, 42), &self.error);
        }
        if let Some(editor) = &mut self.editor {
            match editor.show(ui) {
                Action::Back => {
                    self.editor = None;
                    self.error.clear();
                }
                Action::Save => {
                    let (name, image, keys) = (
                        editor.name.trim().to_owned(),
                        editor.image.clone(),
                        editor.keys.clone(),
                    );
                    self.run(ui, move || finish(name, &image, keys).map(Work::Done));
                }
                Action::Straighten(corners) => {
                    let image = editor.image.clone();
                    editor.corners.clear();
                    self.run(ui, move || {
                        let image = straighten::warp(&image, corners)?;
                        Ok(scan(DynamicImage::ImageRgb8(image), true))
                    });
                }
                Action::None => {}
            }
        } else {
            self.source(ui);
        }
        None
    }

    fn run(&mut self, ui: &Ui, task: impl FnOnce() -> Result<Work, String> + Send + 'static) {
        self.error.clear();
        let ctx = ui.ctx().clone();
        let (sender, receiver) = mpsc::channel();
        self.worker = Some(receiver);
        std::thread::spawn(move || {
            let _ = sender.send(task());
            ctx.request_repaint();
        });
    }

    fn source(&mut self, ui: &mut Ui) {
        let mut path = ui.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        let mut photo = false;
        ui.add_space((ui.available_height() * 0.1).min(60.0));
        ui.vertical_centered(|ui| {
            ui.heading("Photograph your keyboard");
            ui.add_space(5.);
            ui.colored_label(
                MUTED,
                "Shoot from directly above, with every key visible and the rows level.",
            );
            ui.add_space(20.);
            let size = vec2(ui.available_width().min(580.), 172.);
            let (r, clicked) = ui.allocate_exact_size(size, Sense::click());
            let painter = ui.painter_at(r);
            painter.rect_filled(
                r,
                14,
                if clicked.hovered() {
                    Color32::from_rgb(217, 239, 232)
                } else {
                    PALE
                },
            );
            let center = r.center() - vec2(0., 28.);
            let camera = Rect::from_center_size(center, vec2(54., 37.));
            painter.rect_stroke(camera, 7, Stroke::new(2.5_f32, TEAL), StrokeKind::Inside);
            painter.rect_filled(
                Rect::from_center_size(camera.center_top(), vec2(20., 8.)),
                3,
                TEAL,
            );
            painter.circle_stroke(center, 10., Stroke::new(2.5_f32, TEAL));
            painter.circle_filled(camera.right_top() + vec2(-8., 8.), 2., TEAL);
            painter.text(
                center + vec2(0., 52.),
                Align2::CENTER_CENTER,
                "Drop a photo here or click to choose",
                FontId::proportional(17.),
                TEAL,
            );
            painter.text(
                center + vec2(0., 78.),
                Align2::CENTER_CENTER,
                "JPEG, PNG or WebP   ·   Processed on this computer",
                FontId::proportional(13.),
                MUTED,
            );
            if clicked
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                path = rfd::FileDialog::new()
                    .add_filter("Keyboard photo", &["jpg", "jpeg", "png", "webp"])
                    .pick_file();
            }
            ui.add_space(16.);
            if !self.cameras.is_empty() {
                let available = ui.available_width();
                ui.horizontal(|ui| {
                    ui.add_space((available / 2. - 148.).max(0.));
                    egui::ComboBox::from_id_salt("video_device")
                        .selected_text(self.cameras[self.device].display().to_string())
                        .show_ui(ui, |ui| {
                            for (i, dev) in self.cameras.iter().enumerate() {
                                ui.selectable_value(&mut self.device, i, dev.display().to_string());
                            }
                        });
                    photo = ui.add(primary("Take photo")).clicked();
                });
            } else {
                ui.colored_label(
                    MUTED,
                    "No camera detected. You can use a photo from your phone.",
                );
            }
            ui.add_space(12.);
            if self.path_visible {
                let available = ui.available_width();
                ui.horizontal(|ui| {
                    ui.add_space((available / 2. - 203.).max(0.));
                    let input = ui.add(
                        TextEdit::singleline(&mut self.path)
                            .desired_width(320.)
                            .hint_text("/path/to/keyboard.jpg"),
                    );
                    if ui.button("Open").clicked()
                        || (input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        path = Some(self.path.trim().into());
                    }
                });
            } else if ui.add(crate::theme::subtle("Enter a file path")).clicked() {
                self.path_visible = true;
            }
        });
        if let Some(path) = path {
            self.run(ui, move || {
                let metadata = path
                    .metadata()
                    .map_err(|_| "Can’t open that file. Check its path and permissions.")?;
                if !metadata.is_file() || metadata.len() > 64 * 1024 * 1024 {
                    return Err("Choose an image file smaller than 64 MB.".into());
                }
                let bytes = std::fs::read(path).map_err(|_| "Couldn’t read that file.")?;
                analyze(bytes)
            });
        } else if photo {
            let device = self.cameras[self.device].clone();
            self.run(ui, move || analyze(camera::capture(device)?));
        }
    }
}

mod camera;

fn analyze(data: Vec<u8>) -> Result<Work, String> {
    let mut decoder = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|_| "Couldn’t read that image.")?
        .into_decoder()
        .map_err(|_| "Choose a JPEG, PNG or WebP photo.")?;
    let (w, h) = decoder.dimensions();
    if w.min(h) < 32
        || w.max(h) > 16_384
        || w * h > 48_000_000
        || decoder.total_bytes() > 192 * 1024 * 1024
    {
        return Err(
            "Try a different photo, at least 32 pixels on each side and under 48 megapixels."
                .into(),
        );
    }
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)
        .map_err(|_| "Image decoding failed. Try another photo.")?;
    if w.max(h) > 2048 {
        image = image.thumbnail(2048, 2048);
    }
    image.apply_orientation(orientation);
    Ok(scan(image, false))
}

fn scan(image: DynamicImage, straightened: bool) -> Work {
    let (w, h) = (image.width(), image.height());
    let small = if w.max(h) > 960 {
        image.thumbnail(960, 960).into_luma8()
    } else {
        image.to_luma8()
    };
    let frames = detection::detect(&small, small.width() as usize, small.height() as usize);
    let ratio = w as f32 / h as f32;
    let (mut keys, mut auto) = estimate(frames, ratio);
    if straightened {
        let compact = (1.4..3.35).contains(&ratio) && straighten::short_function_row(&small);
        let kind = match ratio {
            r if r < 1.4 => 2,
            r if r > 3.35 => 1,
            _ if compact => 0,
            r if r > 2.95 => 3,
            _ => 0,
        };
        let (layout, _) = template(kind);
        let [_, _, w, h] = bounds(&keys);
        if !auto || w < 0.94 || h < 0.94 || keys.len().abs_diff(layout.len()) > layout.len() / 10 {
            keys = layout;
            if compact {
                straighten::compact_function_keys(&mut keys);
            }
            auto = false;
        }
        fit(&mut keys, [0., 0., 1., 1.]);
    }
    Work::Review(image.into_rgb8(), keys, auto)
}

fn bounds(keys: &[KeyCap]) -> Frame {
    let (mut l, mut t, mut r, mut b) = (1f32, 1f32, 0f32, 0f32);
    for key in keys {
        let [x, y, w, h] = key.frame;
        l = l.min(x);
        t = t.min(y);
        r = r.max(x + w);
        b = b.max(y + h);
    }
    [l, t, r - l, b - t]
}

fn fit(keys: &mut [KeyCap], [x, y, w, h]: Frame) {
    let [l, t, a, b] = bounds(keys);
    if a <= 0. || b <= 0. {
        return;
    }
    for key in keys {
        let [u, v, r, s] = key.frame;
        let left = (x + (u - l) * w / a).clamp(0., 1.);
        let top = (y + (v - t) * h / b).clamp(0., 1.);
        key.frame = [
            left,
            top,
            (r * w / a).min(1. - left),
            (s * h / b).min(1. - top),
        ];
    }
}

fn reading_order(keys: &mut [KeyCap]) {
    if keys.is_empty() {
        return;
    }
    keys.sort_by(|a, b| a.frame[1].total_cmp(&b.frame[1]));
    let mut heights: Vec<f32> = keys.iter().map(|k| k.frame[3]).collect();
    heights.sort_by(f32::total_cmp);
    let tolerance = heights[heights.len() / 2] * 0.46;
    let mut start = 0;
    while start < keys.len() {
        let limit = keys[start].frame[1] + tolerance;
        let n = keys[start..].partition_point(|k| k.frame[1] <= limit);
        keys[start..start + n].sort_by(|a, b| a.frame[0].total_cmp(&b.frame[0]));
        start += n;
    }
}

fn estimate(frames: Vec<Frame>, aspect: f32) -> (Vec<KeyCap>, bool) {
    let mut keys: Vec<KeyCap> = frames
        .into_iter()
        .map(|frame| KeyCap {
            frame,
            code: None,
            label: String::new(),
        })
        .collect();
    let mut area = bounds(&keys);
    let auto = keys.len() >= 8 && area[2] > 0.35 && area[3] > 0.18;
    if !auto {
        area = [0.05, 0.10, 0.90, 0.80];
    }
    let ratio = aspect * area[2] / area[3];
    let mut suggested = (0..LAYOUTS.len())
        .map(template)
        .min_by(|(a, ar), (b, br)| {
            let score = |n: usize, r: f32| {
                (ratio / r).ln().abs()
                    + if auto {
                        (n.abs_diff(keys.len()) as f32 / n as f32).min(1.) * 0.35
                    } else {
                        0.
                    }
            };
            score(a.len(), *ar).total_cmp(&score(b.len(), *br))
        })
        .unwrap()
        .0;
    fit(&mut suggested, area);
    if !auto {
        return (suggested, false);
    }
    reading_order(&mut keys);
    let mut matched = 0;
    for (i, key) in keys.iter_mut().enumerate() {
        let [x, y, w, h] = key.frame;
        let matching = suggested.iter().find(|other| {
            let [u, v, a, b] = other.frame;
            (u + a / 2. - x - w / 2.).abs() < a.min(w) * 0.48
                && (v + b / 2. - y - h / 2.).abs() < b.min(h) * 0.48
                && (0.65..=1.5).contains(&(a / w))
        });
        matched += usize::from(matching.is_some());
        key.label = matching
            .map(|k| k.label.clone())
            .unwrap_or_else(|| format!("Key {}", i + 1));
    }
    // A nearly exact layout with missing keys usually means the detector
    // missed a low-contrast modifier cluster. Keep custom layouts untouched
    // unless the detected positions strongly agree with a standard layout.
    if keys.len() < suggested.len()
        && matched * 100 >= keys.len() * 94
        && matched * 100 >= suggested.len() * 80
    {
        return (suggested, true);
    }
    (keys, true)
}

fn finish(name: String, image: &RgbImage, mut keys: Vec<KeyCap>) -> Result<Saved, String> {
    if keys.is_empty() {
        return Err("Draw at least one key.".into());
    }
    reading_order(&mut keys);
    // Strip original metadata and crop to the reviewed key positions. Adjust
    // every texture coordinate using the *actual* rounded pixel bounds.
    let [x, y, w, h] = bounds(&keys);
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    let pad = ((w * iw).min(h * ih) * 0.035).max(2.);
    let left = (x * iw - pad).floor().max(0.);
    let top = (y * ih - pad).floor().max(0.);
    let width = ((x + w) * iw + pad).ceil().min(iw) - left;
    let height = ((y + h) * ih + pad).ceil().min(ih) - top;
    if width < 4. || height < 4. || width >= height * 100. {
        return Err("Draw a larger keyboard with more height.".into());
    }
    let cropped =
        image::imageops::crop_imm(image, left as u32, top as u32, width as u32, height as u32)
            .to_image();
    fit(
        &mut keys,
        [
            (x * iw - left) / width,
            (y * ih - top) / height,
            w * iw / width,
            h * ih / height,
        ],
    );
    let mut jpeg = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92)
        .encode_image(&cropped)
        .map_err(|_| "Couldn’t encode this image as JPEG.")?;
    Ok((name, keys, jpeg, width / height))
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Edit,
    Draw,
    Fit,
    Straighten,
}
enum Action {
    None,
    Back,
    Save,
    Straighten([Pos2; 4]),
}

struct Drag {
    origin: Pos2,
    original: Option<Frame>,
    resize: bool,
}

struct Editor {
    image: Arc<RgbImage>,
    texture: TextureHandle,
    name: String,
    keys: Vec<KeyCap>,
    initial: Vec<KeyCap>,
    history: Vec<Vec<KeyCap>>,
    selection: Option<usize>,
    tool: Tool,
    drag: Option<Drag>,
    labels: bool,
    detected: bool,
    corners: Vec<Pos2>,
    before: Option<Box<Editor>>,
}

impl Editor {
    fn new(ui: &Ui, image: RgbImage, keys: Vec<KeyCap>, detected: bool) -> Self {
        let size = [image.width() as usize, image.height() as usize];
        let texture = ui.ctx().load_texture(
            "keyboard-setup",
            egui::ColorImage::from_rgb(size, &image),
            egui::TextureOptions::LINEAR,
        );
        Self {
            image: Arc::new(image),
            texture,
            name: "My keyboard".into(),
            initial: keys.clone(),
            keys,
            history: vec![],
            selection: None,
            tool: Tool::Edit,
            drag: None,
            labels: false,
            detected,
            corners: vec![],
            before: None,
        }
    }

    fn checkpoint(&mut self) {
        if self.history.last() == Some(&self.keys) {
            return;
        }
        if self.history.len() >= 24 {
            self.history.remove(0);
        }
        self.history.push(self.keys.clone());
    }

    fn replace(&mut self, keys: Vec<KeyCap>) {
        self.checkpoint();
        self.keys = keys;
        self.selection = None;
        self.tool = Tool::Edit;
        self.drag = None;
    }

    fn show(&mut self, ui: &mut Ui) -> Action {
        let mut action = Action::None;
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(
                TextEdit::singleline(&mut self.name)
                    .desired_width(220.)
                    .char_limit(48),
            );
            ui.colored_label(MUTED, format!("{} keys", self.keys.len()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let valid = !self.name.trim().is_empty()
                    && !self.keys.is_empty()
                    && self.tool != Tool::Straighten;
                if ui
                    .add_enabled(valid, primary("Save & map keys"))
                    .on_disabled_hover_text("Enter a keyboard name and draw at least one key.")
                    .clicked()
                {
                    for (i, k) in self.keys.iter_mut().enumerate() {
                        if k.label.trim().is_empty() {
                            k.label = format!("Key {}", i + 1);
                        }
                    }
                    action = Action::Save;
                }
                if ui.button("Change photo").clicked() {
                    action = Action::Back;
                }
            });
        });
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.tool, Tool::Edit, "Edit keys");
            ui.selectable_value(&mut self.tool, Tool::Draw, "Draw key");
            ui.selectable_value(&mut self.tool, Tool::Fit, "Fit all");
            if self.before.is_none() {
                if ui.selectable_value(&mut self.tool, Tool::Straighten, "Straighten")
                    .on_hover_text("Correct an angled photo by marking the four outer key corners. This replaces the current outlines.")
                    .clicked() {
                    self.corners.clear();
                    self.selection = None;
                }
            } else if ui.button("Original photo").clicked() {
                let name = self.name.clone();
                *self = *self.before.take().unwrap();
                self.name = name;
            }
            if self.tool == Tool::Straighten {
                if ui.add_enabled(!self.corners.is_empty(), Button::new("Undo corner")).clicked() { self.corners.pop(); }
                return;
            }
            ui.separator();
            ui.menu_button("Layout", |ui| {
                for (i, label) in LAYOUTS.iter().chain([&"Low-profile laptop"]).enumerate() {
                    if ui.button(*label).clicked() {
                        let compact = i == LAYOUTS.len();
                        let (mut keys, _) = template(if compact { 0 } else { i });
                        if compact { straighten::compact_function_keys(&mut keys); }
                        if self.before.is_some() {
                            fit(&mut keys, [0.,0.,1.,1.]);
                        } else if !self.keys.is_empty() {
                            fit(&mut keys, bounds(&self.keys));
                        }
                        self.replace(keys);
                        if self.before.is_none() { self.tool = Tool::Fit; }
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("Reset to first estimate").clicked() {
                    self.replace(self.initial.clone());
                    ui.close_menu();
                }
                if ui.button("Start empty").clicked() {
                    self.replace(vec![]);
                    self.tool = Tool::Draw;
                    ui.close_menu();
                }
            });
            ui.checkbox(&mut self.labels, "Labels");
            if ui
                .add_enabled(!self.history.is_empty(), Button::new("Undo"))
                .clicked()
            {
                self.keys = self.history.pop().unwrap();
                self.selection = None;
                self.tool = Tool::Edit;
            }
        });
        let help = match self.tool {
            Tool::Straighten => [
                "1 of 4    Click the top left corner of the keys, excluding the case.",
                "2 of 4    Click the top right corner of the keys.",
                "3 of 4    Click the bottom right corner of the keys.",
                "4 of 4    Click the bottom left corner of the keys.",
                "Straightening…",
            ][self.corners.len()],
            Tool::Edit if self.before.is_some() && !self.detected => "A layout was fitted to the four corners. Use Layout to switch keyboard types if needed.",
            Tool::Edit if self.before.is_none() && self.keys.len() < 45 && self.image.width() > self.image.height() =>
                "Missing keys? Use Straighten for an angled photo, or choose a layout and Fit all.",
            Tool::Draw => "Drag a rectangle around one key. Switch to Edit keys when finished.",
            Tool::Fit => "Drag from the top left to the bottom right of all the keys to fit the layout.",
            Tool::Edit if !self.detected && self.history.is_empty() => "Few keys were visible. Pick a layout, then use Fit all to outline the keyboard.",
            Tool::Edit => "Check the outlines and labels. Drag to move, or pull the bottom right corner to resize.",
        };
        ui.colored_label(MUTED, help);
        ui.add_space(6.);
        self.canvas(ui);
        ui.add_space(8.);
        if self.tool == Tool::Straighten {
            ui.colored_label(MUTED, "Work clockwise around the entire key area. The fourth click corrects the photo and replaces the outlines.");
            if let Ok(corners) = self.corners.as_slice().try_into() {
                action = Action::Straighten(corners);
            }
            return action;
        }
        ui.horizontal(|ui| {
            if let Some(i) = self.selection {
                ui.label("Key label");
                let mut text = self.keys[i].label.clone();
                if ui
                    .add(
                        TextEdit::singleline(&mut text)
                            .desired_width(145.)
                            .char_limit(18),
                    )
                    .changed()
                {
                    self.checkpoint();
                    self.keys[i].label = text;
                }
                if ui.button("Remove key").clicked() {
                    self.checkpoint();
                    self.keys.remove(i);
                    self.selection = None;
                    if self.keys.is_empty() {
                        self.tool = Tool::Draw;
                    }
                }
            } else {
                ui.colored_label(MUTED, "Click a key to rename or remove it.");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.small("Only the area around your keys is saved.");
            });
        });
        action
    }

    fn canvas(&mut self, ui: &mut Ui) {
        let size = vec2(
            ui.available_width(),
            (ui.available_height() - 52.).max(150.),
        );
        let (area, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 10, Color32::from_rgb(225, 229, 225));
        let image_size = self.texture.size_vec2();
        let scale = ((size.x - 16.) / image_size.x).min((size.y - 16.) / image_size.y);
        let image = Rect::from_center_size(area.center(), image_size * scale);
        let unit = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        painter.image(self.texture.id(), image, unit, Color32::WHITE);
        if self.tool == Tool::Straighten {
            straighten::mark(&mut self.corners, response, image, &painter);
            return;
        }
        let to_screen = |[x, y, w, h]: Frame| {
            Rect::from_min_size(
                image.min + image.size() * vec2(x, y),
                image.size() * vec2(w, h),
            )
        };
        let hit = |keys: &[KeyCap], p: Pos2| {
            keys.iter()
                .rposition(|key| to_screen(key.frame).contains(p))
        };
        if response.clicked() && self.tool == Tool::Edit {
            self.selection = response
                .interact_pointer_pos()
                .and_then(|p| hit(&self.keys, p));
        }
        if response.drag_started() {
            if let Some(p) = ui
                .input(|i| i.pointer.press_origin())
                .filter(|p| image.contains(*p))
            {
                let mut drag = Drag {
                    origin: p,
                    original: None,
                    resize: false,
                };
                if self.tool == Tool::Edit {
                    let selected = self
                        .selection
                        .filter(|&i| to_screen(self.keys[i].frame).max.distance(p) < 10.);
                    self.selection = selected.or_else(|| hit(&self.keys, p));
                    if let Some(i) = self.selection {
                        drag.original = Some(self.keys[i].frame);
                        drag.resize = to_screen(self.keys[i].frame).max.distance(p) < 10.;
                        self.checkpoint();
                    }
                }
                self.drag = Some(drag);
            }
        }
        if let (Some(drag), Some(p)) = (&self.drag, response.interact_pointer_pos()) {
            let end = image.clamp(p);
            if self.tool == Tool::Edit {
                if let (Some(i), Some([x, y, w, h])) = (self.selection, drag.original) {
                    let delta = (end - drag.origin) / image.size();
                    self.keys[i].frame = if drag.resize {
                        [
                            x,
                            y,
                            (w + delta.x).max(0.009).min(1. - x),
                            (h + delta.y).max(0.012).min(1. - y),
                        ]
                    } else {
                        [
                            (x + delta.x).clamp(0., 1. - w),
                            (y + delta.y).clamp(0., 1. - h),
                            w,
                            h,
                        ]
                    };
                }
            } else {
                let r = Rect::from_two_pos(drag.origin, end);
                painter.rect_stroke(
                    r,
                    3,
                    Stroke::new(2_f32, Color32::YELLOW),
                    StrokeKind::Inside,
                );
                if response.drag_stopped() && r.width() >= 6. && r.height() >= 6. {
                    let corner = (r.min - image.min) / image.size();
                    let delta = r.size() / image.size();
                    let frame = [corner.x, corner.y, delta.x, delta.y];
                    self.checkpoint();
                    if self.tool == Tool::Fit {
                        if delta.x > 0.1 && delta.y > 0.1 {
                            fit(&mut self.keys, frame);
                            self.tool = Tool::Edit;
                        }
                    } else if self.keys.len() < 160 {
                        self.keys.push(KeyCap {
                            frame,
                            code: None,
                            label: format!("Key {}", self.keys.len() + 1),
                        });
                        self.selection = Some(self.keys.len() - 1);
                    }
                }
            }
        }
        if response.drag_stopped() {
            self.drag = None;
        }
        let hover = response.hover_pos().and_then(|p| hit(&self.keys, p));
        let cursor = if self.tool != Tool::Edit {
            egui::CursorIcon::Crosshair
        } else if let (Some(i), Some(p)) = (self.selection, response.hover_pos()) {
            if to_screen(self.keys[i].frame).max.distance(p) < 10. {
                egui::CursorIcon::ResizeNwSe
            } else if hover.is_some() {
                egui::CursorIcon::Grab
            } else {
                egui::CursorIcon::Default
            }
        } else {
            egui::CursorIcon::PointingHand
        };
        response.on_hover_cursor(cursor);
        for (i, key) in self.keys.iter().enumerate() {
            let r = to_screen(key.frame);
            let selected = self.selection == Some(i);
            let color = if selected {
                Color32::from_rgb(255, 194, 70)
            } else {
                Color32::from_rgb(80, 242, 215)
            };
            painter.rect_stroke(
                r,
                3,
                Stroke::new(2.5_f32, Color32::from_black_alpha(130)),
                StrokeKind::Outside,
            );
            if hover == Some(i) || selected {
                painter.rect_filled(r, 3, color.gamma_multiply(0.28));
            }
            painter.rect_stroke(
                r,
                3,
                Stroke::new(if selected { 2.5_f32 } else { 1.25_f32 }, color),
                StrokeKind::Inside,
            );
            if selected {
                painter.circle_filled(r.max, 5., color);
            }
            if self.labels && r.height() > 12. {
                let text = painter.with_clip_rect(r.shrink(1.));
                text.rect_filled(r, 3, Color32::from_black_alpha(142));
                text.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    &key.label,
                    FontId::proportional(12.),
                    Color32::WHITE,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb};

    #[test]
    fn jpeg_import_preserves_key_order_and_requires_confirmation() {
        for kind in 0..4 {
            let (original, aspect) = template(kind);
            let mut photo = RgbImage::from_pixel(900, (900. / aspect) as u32, Rgb([40, 44, 48]));
            let (w, h) = (photo.width() as f32, photo.height() as f32);
            for k in &original {
                let [x, y, a, b] = k.frame;
                for row in (y * h).round() as u32..((y + b) * h).round() as u32 {
                    for col in (x * w).round() as u32..((x + a) * w).round() as u32 {
                        photo.put_pixel(col, row, Rgb([208, 225, 215]));
                    }
                }
            }
            let mut bytes = Cursor::new(vec![]);
            photo.write_to(&mut bytes, ImageFormat::Jpeg).unwrap();
            let Work::Review(_, keys, detected) = analyze(bytes.into_inner()).unwrap() else {
                panic!()
            };
            assert!(detected, "template {kind}");
            assert_eq!(keys.len(), original.len(), "template {kind}");
            assert!(keys.iter().all(|key| key.code.is_none()));
            assert_eq!(keys[0].label, original[0].label);
        }
    }

    #[test]
    fn phone_jpeg_orientation_is_applied_before_mapping_and_metadata_removed() {
        let mut bytes = Cursor::new(vec![]);
        RgbImage::new(60, 150)
            .write_to(&mut bytes, ImageFormat::Jpeg)
            .unwrap();
        let mut bytes = bytes.into_inner();
        // APP1 with one little-endian TIFF orientation tag (6 = 90° clockwise).
        let exif = b"\xff\xe1\x00\x22Exif\x00\x00II\x2a\x00\x08\x00\x00\x00\x01\x00\x12\x01\x03\x00\x01\x00\x00\x00\x06\x00\x00\x00\x00\x00\x00\x00";
        bytes.splice(2..2, exif.iter().copied());
        let Work::Review(image, keys, _) = analyze(bytes).unwrap() else {
            panic!()
        };
        assert_eq!(image.dimensions(), (150, 60));
        let (_, _, jpeg, _) = finish("Rotated".into(), &image, keys).unwrap();
        assert!(!jpeg.windows(6).any(|header| header == b"Exif\x00\x00"));
    }

    #[test]
    fn invalid_data_errors_and_uniform_photo_uses_template() {
        assert!(analyze(vec![0; 80]).is_err());
        let mut bytes = Cursor::new(vec![]);
        RgbImage::new(150, 60)
            .write_to(&mut bytes, ImageFormat::Png)
            .unwrap();
        let Work::Review(_, keys, detected) = analyze(bytes.into_inner()).unwrap() else {
            panic!()
        };
        assert!(!detected);
        assert!(!keys.is_empty());
    }

    #[test]
    fn fit_then_crop_retains_photographic_positions() {
        let (mut keys, _) = template(3);
        fit(&mut keys, [0.13, 0.12, 0.70, 0.68]);
        let mut image = RgbImage::new(740, 350);
        for k in &keys {
            let [x, y, w, h] = k.frame;
            for px in (x * 740.) as u32..((x + w) * 740.) as u32 {
                for py in (y * 350.) as u32..((y + h) * 350.) as u32 {
                    image.put_pixel(px, py, Rgb([235, 220, 203]));
                }
            }
        }
        keys.reverse();
        let (_, keys, jpeg, aspect) = finish("Home".into(), &image, keys).unwrap();
        let crop = image::load_from_memory(&jpeg).unwrap().into_rgb8();
        assert!(crop.width() < image.width() && crop.height() < image.height());
        assert_eq!(aspect, crop.width() as f32 / crop.height() as f32);
        assert_eq!(keys[0].label, "`");
        for k in keys {
            let [x, y, w, h] = k.frame;
            let cx = ((x + w / 2.) * crop.width() as f32) as u32;
            let cy = ((y + h / 2.) * crop.height() as f32) as u32;
            assert!(crop.get_pixel(cx, cy)[0] > 200);
        }
    }

    #[test]
    fn edit_canvas_draw_move_and_resize() {
        let context = egui::Context::default();
        let mut editor = None;
        let mut frame = |events: Vec<egui::Event>, tool: Tool| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 500.))),
                events,
                ..Default::default()
            };
            let _ = context.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let editor = editor.get_or_insert_with(|| {
                        Editor::new(ui, RgbImage::new(600, 300), vec![], false)
                    });
                    editor.tool = tool;
                    editor.canvas(ui);
                });
            });
            editor.as_ref().unwrap().keys.clone()
        };
        frame(vec![], Tool::Draw);
        let mut drag = |a: Pos2, b: Pos2, tool| {
            let press = |pos: Pos2, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(a), press(a, true)], tool);
            frame(vec![egui::Event::PointerMoved(b)], tool);
            frame(vec![press(b, false)], tool)
        };
        let drawn = drag(pos2(150., 150.), pos2(250., 250.), Tool::Draw);
        assert_eq!(drawn.len(), 1);
        let moved = drag(pos2(180., 180.), pos2(220., 220.), Tool::Edit);
        assert!(moved[0].frame[0] > drawn[0].frame[0]);
        let resized = drag(pos2(290., 290.), pos2(315., 315.), Tool::Edit);
        assert!(resized[0].frame[2] > moved[0].frame[2]);
    }
}
