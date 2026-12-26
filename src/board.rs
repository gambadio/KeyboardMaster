//! Small, demand-drawn 3D keyboard. World coordinates are key widths, Y down,
//! Z towards the user. All key faces share the original photograph's texture.
use crate::KeyCap;
use eframe::egui::{
    self, epaint::Vertex, pos2, vec2, Align2, Color32, FontId, Mesh, Pos2, Rect, Sense, TextureId,
    Vec2,
};
use std::collections::HashSet;
use std::f32::consts::FRAC_1_SQRT_2;

const TOP: f32 = 0.25;
const FLOOR: f32 = -0.36;
const IVORY: Color32 = Color32::from_rgb(244, 243, 235);
const SLATE: Color32 = Color32::from_rgb(70, 84, 91);
const TEAL: Color32 = Color32::from_rgb(0, 137, 123);
const AMBER: Color32 = Color32::from_rgb(255, 176, 55);

struct Camera {
    origin: Pos2,
    scale: f32,
    sin: f32,
    cos: f32,
    perspective: f32,
}

impl Camera {
    fn fit(area: Rect, case: Rect, degrees: f32) -> Self {
        let (sin, cos) = degrees.clamp(0.0, 50.0).to_radians().sin_cos();
        let mut camera = Self {
            origin: Pos2::ZERO,
            scale: 1.0,
            sin,
            cos,
            // A long lens keeps legends legible. Zero tilt is an exact plan view.
            perspective: sin / (case.width().max(case.height()) * 4.0),
        };
        let mut bounds = Rect::NOTHING;
        for p in [
            case.left_top(),
            case.left_bottom(),
            case.right_top(),
            case.right_bottom(),
        ] {
            for z in [FLOOR, TOP] {
                bounds.extend_with(camera.project(p, z));
            }
        }
        let margin = (area.width().min(area.height()) * 0.065).min(21.0);
        let available = area.shrink(margin);
        camera.scale =
            (available.width() / bounds.width()).min(available.height() / bounds.height());
        camera.origin = available.center() - bounds.center().to_vec2() * camera.scale;
        camera
    }

    fn project(&self, p: Pos2, z: f32) -> Pos2 {
        let depth = p.y * self.sin + z * self.cos;
        let k = self.scale / (1.0 - depth * self.perspective);
        self.origin + vec2(p.x, p.y * self.cos - z * self.sin) * k
    }

    // Intersect a viewing ray with a constant-height plane. Testing the face
    // and skirt keeps picking aligned with the keyboard at every angle.
    fn unproject(&self, screen: Pos2, z: f32) -> Pos2 {
        let q = (screen - self.origin) / self.scale;
        let y = (q.y * (1.0 - self.perspective * self.cos * z) + self.sin * z)
            / (self.cos + q.y * self.perspective * self.sin);
        pos2(
            q.x * (1.0 - self.perspective * (y * self.sin + z * self.cos)),
            y,
        )
    }
}

struct Cap {
    index: usize,
    uv: Rect,
    body: Rect,
}

impl Cap {
    fn unit(&self) -> f32 {
        self.body.width().min(self.body.height()).min(1.0)
    }

    fn face(&self) -> Rect {
        self.body.shrink(self.unit() * 0.067)
    }
}

fn arrange(keys: &[KeyCap], aspect: f32) -> Option<(Rect, Vec<Cap>)> {
    let mut caps = Vec::with_capacity(keys.len());
    let mut widths = Vec::with_capacity(keys.len());
    let mut extent = Rect::NOTHING;
    for (index, key) in keys.iter().enumerate() {
        let [x, y, w, h] = key.frame;
        let uv = Rect::from_min_size(pos2(x, y), vec2(w, h))
            .intersect(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
        if !key.frame.iter().all(|v| v.is_finite()) || !uv.is_positive() {
            continue;
        }
        let aspect = aspect.clamp(0.01, 100.0);
        let body = Rect::from_min_max(
            pos2(uv.min.x * aspect, uv.min.y),
            pos2(uv.max.x * aspect, uv.max.y),
        );
        extent = extent.union(body);
        widths.push(body.width().min(body.height()));
        caps.push(Cap { index, uv, body });
    }
    widths.sort_unstable_by(f32::total_cmp);
    let pitch = widths.get(widths.len() / 2)?.max(0.001);
    for cap in &mut caps {
        let center = (cap.body.center() - extent.center()) / pitch;
        cap.body = Rect::from_center_size(center.to_pos2(), cap.body.size() / pitch);
        cap.body = cap.body.shrink(cap.unit() * 0.035);
    }
    // Paint from the rear row to the front, independent of calibration order.
    caps.sort_by(|a, b| a.body.top().total_cmp(&b.body.top()));
    let case = Rect::from_center_size(Pos2::ZERO, extent.size() / pitch).expand(0.29);
    Some((case, caps))
}

fn pick(camera: &Camera, caps: &[Cap], pointer: Pos2) -> Option<usize> {
    let top = camera.unproject(pointer, TOP);
    let base = camera.unproject(pointer, 0.0);
    let mut front_first = caps.iter().rev();
    front_first
        .clone()
        .find(|cap| cap.face().contains(top))
        .or_else(|| {
            front_first
                .find(|cap| cap.body.contains(base) || cap.body.contains(top.lerp(base, 0.5)))
        })
        .map(|cap| cap.index)
}

// Each bevel is a strip joining two rounded rectangular cross sections.
// Sample four segments per corner, reusing the same normals across the board.
const N: usize = 20;
const QUARTER: [Vec2; 5] = [
    vec2(1.0, 0.0),
    vec2(0.92388, 0.38268),
    vec2(FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    vec2(0.38268, 0.92388),
    vec2(0.0, 1.0),
];

fn perimeter(r: Rect, radius: f32, i: usize) -> (Pos2, Vec2) {
    let d = QUARTER[i % 5];
    let inner = r.shrink(radius);
    let (center, normal) = match i / 5 {
        0 => (inner.right_bottom(), d),
        1 => (inner.left_bottom(), vec2(-d.y, d.x)),
        2 => (inner.left_top(), -d),
        _ => (inner.right_top(), vec2(d.y, -d.x)),
    };
    (center + normal * radius, normal)
}

fn light(color: Color32, delta: f32) -> Color32 {
    let adjust = |c: u8| (c as f32 + delta) as u8;
    Color32::from_rgb(adjust(color.r()), adjust(color.g()), adjust(color.b()))
}

fn shell(mesh: &mut Mesh, camera: &Camera, profiles: &[(Rect, f32, f32, Color32)]) {
    for (level, &(rect, radius, z, color)) in profiles.iter().enumerate() {
        let start = mesh.vertices.len() as u32;
        for i in 0..N {
            let (p, normal) = perimeter(rect, radius, i);
            let shade = -normal.dot(vec2(7.0, 10.0));
            let lit = if color.is_opaque() {
                light(color, shade)
            } else {
                color
            };
            mesh.colored_vertex(camera.project(p, z), lit);
            if level > 0 {
                let a = start + i as u32;
                let b = start + ((i + 1) % N) as u32;
                let c = a - N as u32;
                let d = b - N as u32;
                mesh.add_triangle(c, d, a);
                mesh.add_triangle(a, d, b);
            }
        }
    }
}

fn surface(
    mesh: &mut Mesh,
    camera: &Camera,
    rect: Rect,
    radius: f32,
    z: f32,
    color: Color32,
    photo: Option<Rect>,
) {
    let center = mesh.vertices.len() as u32;
    for i in 0..=N {
        let p = if i == 0 {
            rect.center()
        } else {
            perimeter(rect, radius, i - 1).0
        };
        let t = (p - rect.min) / rect.size();
        let (uv, color) = match photo {
            Some(uv) => (uv.min + uv.size() * t, Color32::WHITE),
            None => (
                egui::epaint::WHITE_UV,
                light(color, 6.0 - 4.0 * t.x - 9.0 * t.y),
            ),
        };
        mesh.vertices.push(Vertex {
            pos: camera.project(p, z),
            uv,
            color,
        });
        if i != 0 {
            mesh.add_triangle(center, center + i as u32, center + 1 + (i % N) as u32);
        }
    }
}

fn draw_case(camera: &Camera, case: Rect, mesh: &mut Mesh) {
    let spread = (15.0 / camera.scale).min(0.35);
    let shadow = |a| Color32::from_rgba_unmultiplied(17, 39, 39, a);
    shell(
        mesh,
        camera,
        &[
            (case.shrink(0.05), 0.25, FLOOR, shadow(110)),
            (
                case.expand(spread * 0.35),
                0.30 + spread * 0.35,
                FLOOR - spread * 0.30,
                shadow(39),
            ),
            (
                case.expand(spread),
                0.30 + spread,
                FLOOR - spread * 0.52,
                shadow(0),
            ),
        ],
    );
    let plate = case.shrink(0.17);
    shell(
        mesh,
        camera,
        &[
            (
                case.shrink(0.04),
                0.26,
                FLOOR,
                Color32::from_rgb(20, 28, 31),
            ),
            (case, 0.30, FLOOR + 0.09, Color32::from_rgb(48, 60, 64)),
            (case, 0.30, -0.04, Color32::from_rgb(59, 71, 76)),
            (
                case.shrink(0.04),
                0.26,
                0.02,
                Color32::from_rgb(97, 110, 115),
            ),
            (case.shrink(0.13), 0.18, 0.02, Color32::from_rgb(61, 72, 78)),
            (plate, 0.14, 0.0, Color32::from_rgb(21, 29, 33)),
        ],
    );
    surface(
        mesh,
        camera,
        plate,
        0.14,
        0.0,
        Color32::from_rgb(21, 29, 33),
        None,
    );
}

fn dark_key(label: &str) -> bool {
    label.chars().count() > 1
        && !label
            .strip_prefix('F')
            .is_some_and(|n| n.parse::<u8>().is_ok())
        || matches!(
            label,
            "⌘" | "⌥" | "⇧" | "⇪" | "↩" | "⌫" | "⇥" | "←" | "↑" | "↓" | "→"
        )
}

fn legend(painter: &egui::Painter, rect: Rect, label: &str, size: f32, dark: bool) {
    let arrow = match label {
        "←" => Some(-Vec2::X),
        "→" => Some(Vec2::X),
        "↑" => Some(-Vec2::Y),
        "↓" => Some(Vec2::Y),
        _ => None,
    };
    if let Some(direction) = arrow {
        let length = (rect.width().min(rect.height()) * 0.52).min(24.0);
        let d = direction * length;
        painter.arrow(
            rect.center() - d * 0.5,
            d,
            egui::Stroke::new((length * 0.10).clamp(1.0, 2.25), Color32::WHITE),
        );
        return;
    }
    let narrow = rect.width() < 26.0;
    let text = match label {
        "Enter" if narrow => "Ent",
        "Pause" if narrow => "Pau",
        "Home" if narrow => "Hm",
        "PgUp" if narrow => "Pg+",
        "PgDn" if narrow => "Pg-",
        "Ctrl" if narrow => "Ctl",
        "Super" if narrow => "Su",
        "Backspace" => "Bksp",
        "Control" => "Ctrl",
        "Escape" => "Esc",
        "Command" => "Cmd",
        "Option" => "Opt",
        _ => label,
    };
    let chars = text.chars().count().max(1) as f32;
    let font = (size * 0.365)
        .min(rect.height() * 0.62)
        .min(rect.width() / (chars * 0.63 + 0.45))
        .min(24.0)
        .round();
    if font >= 6.0 {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(font),
            if dark {
                Color32::WHITE
            } else {
                Color32::from_rgb(38, 51, 55)
            },
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    size: Vec2,
    keys: &[KeyCap],
    aspect: f32,
    photo: Option<TextureId>,
    selected: Option<usize>,
    marked: &HashSet<usize>,
    tilt: f32,
) -> Option<usize> {
    let (area, response) = ui.allocate_exact_size(size, Sense::click());
    if !area.is_positive() || !ui.is_rect_visible(area) {
        return None;
    }
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 14, Color32::from_rgb(237, 243, 241));
    let (case, caps) = arrange(keys, aspect)?;
    let camera = Camera::fit(area, case, tilt);
    let hover = response.hover_pos().and_then(|p| pick(&camera, &caps, p));
    if hover.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let mut deck = Mesh::default();
    let mut faces = Mesh::with_texture(photo.unwrap_or_default());
    deck.reserve_vertices((caps.len() * 4 + 11) * N);
    deck.reserve_triangles((caps.len() * 6 + 15) * N);
    faces.reserve_vertices(caps.len() * (N + 1));
    faces.reserve_triangles(caps.len() * N);
    draw_case(&camera, case, &mut deck);
    for cap in &caps {
        let index = cap.index;
        let active = selected == Some(index);
        let hovered = hover == Some(index);
        let normal = if photo.is_some() || dark_key(&keys[index].label) {
            SLATE
        } else {
            IVORY
        };
        let fill = if active {
            TEAL
        } else if hovered {
            light(normal, 9.0)
        } else {
            normal
        };
        let edge = if hovered && !active {
            Color32::from_rgb(57, 174, 159)
        } else {
            fill
        };
        let u = cap.unit();
        let body = cap.body;
        let face = cap.face();
        shell(
            &mut deck,
            &camera,
            &[
                (body, 0.13 * u, 0.0, light(edge, -69.0)),
                (body, 0.13 * u, 0.045, light(edge, -45.0)),
                (
                    body.shrink(0.035 * u),
                    0.11 * u,
                    TOP - 0.045,
                    light(edge, -26.0),
                ),
                (face, 0.095 * u, TOP, light(edge, 13.0)),
            ],
        );
        surface(
            &mut faces,
            &camera,
            face,
            0.095 * u,
            TOP,
            fill,
            photo.map(|_| cap.uv),
        );
    }
    painter.add(egui::Shape::mesh(deck));
    painter.add(egui::Shape::mesh(faces));

    for cap in &caps {
        let face = cap.face();
        // A subpixel edge smooths the outer silhouette even on GL contexts
        // without MSAA. The visible contour changes as the camera tilts.
        let skirt = (camera.sin * 5.0).min(1.0);
        let edge = (0..=N / 2)
            .map(|i| (i, 0.0))
            .chain((N / 2..N).map(|i| (i, skirt)))
            .chain([(N - 1, 0.0)])
            .map(|(i, t)| {
                let (p, _) = perimeter(
                    cap.body.shrink(0.035 * cap.unit() * t),
                    (0.13 - 0.02 * t) * cap.unit(),
                    i,
                );
                camera.project(p, (TOP - 0.045) * t)
            })
            .collect();
        painter.add(egui::Shape::closed_line(
            edge,
            egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(12, 23, 29, 128)),
        ));
        let rect = Rect::from_min_max(camera.project(face.min, TOP), camera.project(face.max, TOP));
        let label = &keys[cap.index].label;
        let active = selected == Some(cap.index);
        if photo.is_none() {
            legend(
                &painter,
                rect,
                label,
                camera.scale,
                active || dark_key(label),
            );
        }
        if hover == Some(cap.index) || (active && photo.is_some()) {
            let ring: Vec<_> = (0..N)
                .map(|i| camera.project(perimeter(face, 0.095 * cap.unit(), i).0, TOP))
                .collect();
            let color = if active {
                Color32::from_rgb(46, 238, 199)
            } else {
                Color32::from_rgb(44, 189, 168)
            };
            painter.add(egui::Shape::closed_line(
                ring,
                egui::Stroke::new((camera.scale * 0.065).clamp(1.5, 3.5), color),
            ));
        }
        if marked.contains(&cap.index) {
            let r = (camera.scale * 0.066).clamp(1.6, 4.2);
            let center = camera.project(face.right_top() + vec2(-0.13, 0.13) * cap.unit(), TOP);
            painter.circle_filled(center, r + 0.75, Color32::from_rgb(89, 68, 32));
            painter.circle_filled(center, r, AMBER);
        }
    }
    let clicked = response.clicked();
    if let Some(index) = hover {
        let label = &keys[index].label;
        if photo.is_some() || camera.scale < 32.0 || label.chars().count() > 5 {
            response.on_hover_text_at_pointer(label);
        }
    }
    if clicked {
        hover
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_key_can_be_picked_from_the_projected_face() {
        for kind in 0..4 {
            let (keys, aspect) = crate::template(kind);
            let (case, caps) = arrange(&keys, aspect).unwrap();
            assert_eq!(caps.len(), keys.len());
            for (size, tilt) in [
                (vec2(495., 305.), 0.),
                (vec2(840., 280.), 26.),
                (vec2(720., 420.), 50.),
            ] {
                let area = Rect::from_min_size(pos2(33., 42.), size);
                let camera = Camera::fit(area, case, tilt);
                assert_eq!(pick(&camera, &caps, area.min), None);
                for cap in &caps {
                    for p in [
                        cap.face().center(),
                        cap.face().center_bottom() - vec2(0., 0.01),
                    ] {
                        let point = camera.project(p, TOP);
                        assert!(area.contains(point));
                        assert_eq!(pick(&camera, &caps, point), Some(cap.index));
                    }
                }
            }
        }
    }

    #[test]
    fn tilted_faces_use_their_own_upright_part_of_one_photo() {
        let (keys, aspect) = crate::template(0);
        let (case, caps) = arrange(&keys, aspect).unwrap();
        let camera = Camera::fit(Rect::from_min_size(Pos2::ZERO, vec2(800., 380.)), case, 38.);
        let mut faces = Mesh::with_texture(TextureId::User(42));
        for cap in &caps {
            let start = faces.vertices.len();
            surface(
                &mut faces,
                &camera,
                cap.face(),
                0.025,
                TOP,
                IVORY,
                Some(cap.uv),
            );
            let center = faces.vertices[start];
            assert!(center.uv.distance(cap.uv.center()) < 1e-5);
            for vertex in &faces.vertices[start..] {
                assert!(cap.uv.expand(1e-5).contains(vertex.uv));
                assert_eq!(vertex.pos.y > center.pos.y, vertex.uv.y > center.uv.y);
            }
        }
        assert_eq!(faces.texture_id, TextureId::User(42));
        assert!(faces.is_valid());
    }

    #[test]
    fn egui_click_selects_a_key_once_and_clicking_the_background_does_nothing() {
        let ctx = egui::Context::default();
        let (keys, aspect) = crate::template(2);
        let (case, caps) = arrange(&keys, aspect).unwrap();
        let mut area = Rect::NOTHING;
        let mut draw = |events| {
            let mut clicked = None;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let size = vec2(420., 350.);
                        area = Rect::from_min_size(ui.next_widget_position(), size);
                        clicked = show(ui, size, &keys, aspect, None, None, &HashSet::new(), 26.);
                    });
                },
            );
            (area, clicked)
        };
        let (rect, _) = draw(vec![]);
        let camera = Camera::fit(rect, case, 26.);
        let target = camera.project(caps[8].face().center(), TOP);
        for (pos, expected) in [(target, Some(8)), (rect.min + Vec2::splat(1.), None)] {
            let click = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            assert_eq!(
                draw(vec![egui::Event::PointerMoved(pos), click(true)]).1,
                None
            );
            assert_eq!(draw(vec![click(false)]).1, expected);
            assert_eq!(draw(vec![]).1, None);
        }
    }
}
