//! A desktop without a StatusNotifier watcher must never strand a hidden editor.
use eframe::egui;
#[cfg(target_os = "linux")]
use std::sync::mpsc::Sender;
use std::sync::mpsc::{self, Receiver};
pub enum Event {
    Show,
    Revert,
    Quit,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Offline,
}
pub struct Tray {
    pub events: Receiver<Event>,
    #[cfg(target_os = "macos")]
    _handle: tray_icon::TrayIcon,
    #[cfg(target_os = "linux")]
    _handle: ksni::blocking::Handle<Item>,
}
impl Tray {
    pub fn start(ctx: &egui::Context) -> Option<Self> {
        #[cfg(target_os = "linux")]
        {
            use ksni::blocking::TrayMethods;
            let (send, events) = mpsc::channel();
            let item = Item {
                send,
                ctx: ctx.clone(),
            };
            let handle = item.spawn().ok()?;
            Some(Tray {
                events,
                _handle: handle,
            })
        }
        #[cfg(target_os = "macos")]
        {
            use tray_icon::{
                menu::{Menu, MenuEvent, MenuItem},
                Icon, TrayIconBuilder,
            };
            let (send, events) = mpsc::channel();
            let ctx = ctx.clone();
            let open = MenuItem::new("Open Keyloom", true, None);
            let reset = MenuItem::new("Revert to Standard", true, None);
            let quit = MenuItem::new("Quit Keyloom", true, None);
            let menu = Menu::with_items(&[&open, &reset, &quit]).ok()?;
            let ids = [open.id().clone(), reset.id().clone(), quit.id().clone()];
            // macOS template icons use the alpha channel as a silhouette.
            let mut rgba = image::load_from_memory(include_bytes!("../Assets/MenuIcon.png"))
                .ok()?
                .thumbnail_exact(36, 36)
                .into_rgba8();
            for px in rgba.pixels_mut() {
                px.0 = [0, 0, 0, 255 - px.0[0]];
            }
            let icon = Icon::from_rgba(rgba.into_raw(), 36, 36).ok()?;
            let handle = TrayIconBuilder::new()
                .with_icon(icon)
                .with_icon_as_template(true)
                .with_menu(Box::new(menu))
                .build()
                .ok()?;
            MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
                let event = if e.id == ids[0] {
                    Event::Show
                } else if e.id == ids[1] {
                    Event::Revert
                } else if e.id == ids[2] {
                    Event::Quit
                } else {
                    return;
                };
                let _ = send.send(event);
                ctx.request_repaint();
            }));
            Some(Tray {
                events,
                _handle: handle,
            })
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = ctx;
            None
        }
    }
}
#[cfg(target_os = "linux")]
struct Item {
    send: Sender<Event>,
    ctx: egui::Context,
}
#[cfg(target_os = "linux")]
impl Item {
    fn tell(&self, event: Event) {
        let _ = self.send.send(event);
        self.ctx.request_repaint();
    }
}
#[cfg(target_os = "linux")]
impl ksni::Tray for Item {
    fn id(&self) -> String {
        "keyloom".into()
    }
    fn title(&self) -> String {
        "Keyloom".into()
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        self.tell(Event::Show)
    }
    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        self.tell(Event::Offline);
        false
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let img = image::load_from_memory(include_bytes!("../Assets/MenuIcon.png")).unwrap();
        [24, 48]
            .into_iter()
            .map(|size| {
                let mut data = img.thumbnail_exact(size, size).into_rgba8().into_vec();
                // Tint the Canva silhouette and outline its edges for dark panels.
                for c in data.as_chunks_mut::<4>().0 {
                    let t = u16::from(c[0]);
                    c.copy_from_slice(&[
                        255,
                        (10 + t * 225 / 255) as u8,
                        (92 + t * 153 / 255) as u8,
                        (88 + t * 156 / 255) as u8,
                    ]);
                }
                ksni::Icon {
                    width: size as i32,
                    height: size as i32,
                    data,
                }
            })
            .collect()
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem {
                label: "Open Keyloom".into(),
                activate: Box::new(|s: &mut Self| s.tell(Event::Show)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Revert to Standard".into(),
                activate: Box::new(|s: &mut Self| s.tell(Event::Revert)),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: "Quit Keyloom".into(),
                activate: Box::new(|s: &mut Self| s.tell(Event::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}
