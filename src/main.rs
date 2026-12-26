mod board;
mod detection;
mod input;
mod keyboard;
mod model;
mod photo;
mod remap;
mod storage;
mod tray;
pub use keyboard::{code_name, key_code, template};
pub use model::{Action, KeyCap, Keyboard, Layout, Library, Shortcut};

mod studio;
mod suggestions;
mod theme;
use eframe::egui;
const ICON: &[u8] = include_bytes!("../Assets/AppIcon.png");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let store = storage::Store::open()?;
    let library = store
        .load()
        .map_err(|e| std::io::Error::other(format!("Cannot load {}. {e}", store.0.display())))?;
    let icon = eframe::icon_data::from_png_bytes(ICON).expect("bundled Keyloom icon");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1250., 790.])
            .with_min_inner_size([1000., 660.])
            .with_app_id("app.keyloom.Keyloom"),
        ..Default::default()
    };
    eframe::run_native(
        "Keyloom",
        options,
        Box::new(move |cc| Ok(Box::new(studio::Studio::new(&cc.egui_ctx, store, library)))),
    )?;
    Ok(())
}
