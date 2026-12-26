use eframe::egui::{self, *};

pub const WHITE: Color32 = Color32::WHITE;
pub const PAPER: Color32 = Color32::from_rgb(248, 250, 249);
pub const INK: Color32 = Color32::from_rgb(28, 49, 51);
pub const MUTED: Color32 = Color32::from_rgb(87, 108, 111);
pub const LINE: Color32 = Color32::from_rgb(215, 225, 222);
pub const TEAL: Color32 = Color32::from_rgb(9, 106, 96);
pub const PALE: Color32 = Color32::from_rgb(223, 243, 237);
pub const RED: Color32 = Color32::from_rgb(172, 56, 31);
pub const CANVAS: Color32 = Color32::from_rgb(237, 243, 241);

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "sans".into(),
        FontData::from_static(include_bytes!("../Assets/OpenSans-Regular.ttf")).into(),
    );
    fonts.font_data.insert(
        "weight".into(),
        FontData::from_static(include_bytes!("../Assets/OpenSans-Semibold.ttf")).into(),
    );
    let proportional = fonts.families.get_mut(&FontFamily::Proportional).unwrap();
    proportional.insert(0, "sans".into());
    let mut heavy = proportional.clone();
    heavy.insert(0, "weight".into());
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), heavy);
    ctx.set_fonts(fonts);
    let mut v = Visuals::light();
    v.override_text_color = Some(INK);
    v.panel_fill = PAPER;
    v.window_fill = WHITE;
    v.extreme_bg_color = WHITE;
    v.faint_bg_color = CANVAS;
    v.hyperlink_color = TEAL;
    v.selection.bg_fill = Color32::from_rgb(186, 229, 220);
    v.selection.stroke = Stroke::new(1.0_f32, TEAL);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.inactive.weak_bg_fill = WHITE;
    v.widgets.inactive.bg_fill = LINE;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.hovered.weak_bg_fill = PALE;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, TEAL);
    v.widgets.active.weak_bg_fill = PALE;
    v.widgets.active.bg_fill = TEAL;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, TEAL);
    for style in [
        &mut v.widgets.inactive,
        &mut v.widgets.active,
        &mut v.widgets.hovered,
        &mut v.widgets.open,
    ] {
        style.corner_radius = CornerRadius::same(7);
        style.expansion = 0.;
    }
    v.interact_cursor = Some(CursorIcon::PointingHand);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(9., 8.);
        s.spacing.button_padding = vec2(12., 7.);
        s.spacing.interact_size.y = 32.;
        s.spacing.combo_width = 150.;
        s.spacing.slider_width = 90.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        s.text_styles.insert(TextStyle::Button, bold(13.));
        s.text_styles.insert(TextStyle::Heading, bold(23.));
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(12.));
    });
}
pub fn primary(text: &str) -> Button<'static> {
    Button::new(RichText::new(text.to_owned()).color(WHITE).font(bold(13.5)))
        .fill(TEAL)
        .stroke(Stroke::NONE)
        .min_size(vec2(0., 36.))
}
pub fn subtle(text: &str) -> Button<'static> {
    Button::new(RichText::new(text.to_owned()).color(TEAL).font(bold(13.))).frame(false)
}
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.).color(MUTED)
}
pub fn heading(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(bold(size))
}
pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        heading(text.to_uppercase(), 11.)
            .extra_letter_spacing(1.1)
            .color(MUTED),
    );
}
pub fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, LINE));
}
pub fn dot(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(8., 8.), Sense::hover());
    ui.painter().circle_filled(r.center(), 4., color);
}
pub fn texture(ctx: &Context, name: &str, img: image::DynamicImage) -> TextureHandle {
    let pixels = img.into_rgba8();
    ctx.load_texture(
        name,
        egui::ColorImage::from_rgba_unmultiplied(
            [pixels.width() as usize, pixels.height() as usize],
            pixels.as_raw(),
        ),
        TextureOptions::LINEAR,
    )
}
