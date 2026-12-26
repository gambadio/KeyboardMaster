use eframe::egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Stroke};
use image::{Rgb, RgbImage};

pub fn mark(points: &mut Vec<Pos2>, response: Response, image: Rect, painter: &Painter) {
    let hover = response.hover_pos().filter(|p| image.contains(*p));
    if response.clicked() && points.len() < 4 {
        if let Some(p) = hover {
            let uv = (p - image.min) / image.size();
            points.push(pos2(uv.x, uv.y));
        }
    }
    response.on_hover_cursor(eframe::egui::CursorIcon::Crosshair);
    let map = |p: Pos2| image.min + image.size() * p.to_vec2();
    let line = |a, b| {
        painter.line_segment([a, b], Stroke::new(4_f32, Color32::from_black_alpha(150)));
        painter.line_segment([a, b], Stroke::new(2_f32, Color32::from_rgb(78, 255, 214)));
    };
    for edge in points.windows(2) {
        line(map(edge[0]), map(edge[1]));
    }
    if let Some(last) = points.last() {
        if points.len() == 4 {
            line(map(*last), map(points[0]));
        } else if let Some(p) = hover {
            line(map(*last), p);
            if points.len() == 3 {
                line(p, map(points[0]));
            }
        }
    }
    for (i, &point) in points.iter().enumerate() {
        let p = map(point);
        painter.circle_filled(p, 5., Color32::WHITE);
        painter.circle_filled(p, 3., super::TEAL);
        let center = p + vec2(
            if i == 0 || i == 3 { 14. } else { -14. },
            if i < 2 { 14. } else { -14. },
        );
        painter.circle_filled(center, 10., super::TEAL);
        painter.text(
            center,
            Align2::CENTER_CENTER,
            i + 1,
            FontId::proportional(13.),
            Color32::WHITE,
        );
    }
}

/// Inverse-project the output rectangle into the source photo. A homography
/// keeps straight rows straight even when the far edge looks shorter.
pub fn warp(source: &RgbImage, corners: [Pos2; 4]) -> Result<RgbImage, String> {
    let size = vec2(source.width() as f32, source.height() as f32);
    let p = corners.map(|c| c.to_vec2() * size);
    for i in 0..4 {
        let v = p[(i + 1) % 4] - p[i];
        let w = p[(i + 2) % 4] - p[(i + 1) % 4];
        if v.x * w.y - v.y * w.x < 64. || v.length() < 16. {
            return Err(
                "Choose four different corners clockwise, starting at the top left.".into(),
            );
        }
    }
    let [a, b, c, d] = p;
    let width = (((a - b).length() + (c - d).length()) / 2.)
        .round()
        .min(2048.) as u32;
    let height = (((a - d).length() + (b - c).length()) / 2.)
        .round()
        .min(2048.) as u32;
    let e = b - c;
    let f = d - c;
    let s = a - b + c - d;
    let determinant = e.x * f.y - f.x * e.y;
    let g = (s.x * f.y - f.x * s.y) / determinant;
    let h = (e.x * s.y - s.x * e.y) / determinant;
    let du = b * (1. + g) - a;
    let dv = d * (1. + h) - a;
    Ok(RgbImage::from_fn(width, height, |x, y| {
        let u = (x as f32 + 0.5) / width as f32;
        let v = (y as f32 + 0.5) / height as f32;
        let uv = (a + du * u + dv * v) / (1. + g * u + h * v) - vec2(0.5, 0.5);
        let px = uv.x.clamp(0., size.x - 1.);
        let py = uv.y.clamp(0., size.y - 1.);
        let (x0, y0) = (px as u32, py as u32);
        let (x1, y1) = (
            (x0 + 1).min(source.width() - 1),
            (y0 + 1).min(source.height() - 1),
        );
        let sample = |i, j, k: usize| source.get_pixel(i, j)[k] as f32;
        Rgb(std::array::from_fn(|k| {
            let top = sample(x0, y0, k) * (1. - px.fract()) + sample(x1, y0, k) * px.fract();
            let bottom = sample(x0, y1, k) * (1. - px.fract()) + sample(x1, y1, k) * px.fract();
            (top * (1. - py.fract()) + bottom * py.fract()).round() as u8
        }))
    }))
}

// Low-profile keyboards often have a half-height strip of function keys.
// Compare the horizontal edge energy near the expected gaps against five-
// and six-row alternatives, rather than relying on the photo's aspect alone.
pub fn short_function_row(gray: &image::GrayImage) -> bool {
    let w = gray.width() as usize;
    let h = gray.height() as f32;
    let rows: Vec<_> = gray.as_raw().chunks_exact(w).collect();
    let energy: Vec<_> = rows
        .windows(2)
        .map(|row| {
            row[0]
                .iter()
                .zip(row[1])
                .map(|(&a, &b)| a.abs_diff(b) as u32)
                .sum::<u32>() as f32
                / w as f32
        })
        .collect();
    let score = |first: f32| {
        let mut total = 0.;
        let start = usize::from(first == 0.);
        for i in start..5 {
            let gap = (first + i as f32) / (first + 5.);
            let l = ((gap - 0.026) * h) as usize;
            let r = (((gap + 0.026) * h) as usize).min(energy.len());
            total += energy[l..r].iter().copied().fold(0., f32::max);
        }
        total / (5 - start) as f32
    };
    score(0.6) > score(1.0).max(score(0.0)).max(2.) * 1.12
}

pub fn compact_function_keys(keys: &mut [super::KeyCap]) {
    let row_count = keys.iter().take_while(|k| k.frame[1] < 0.1).count() as f32;
    for (i, key) in keys.iter_mut().enumerate() {
        let [_, y, _, h] = key.frame;
        if y < 0.1 {
            key.frame = [(i as f32 + 0.055) / row_count, 0., 0.89 / row_count, 0.099];
        } else {
            // A 14.5-unit plate with narrower end keys and 1u Option keys.
            let mut left = key.frame[0] * 15.;
            let mut width = key.frame[2] * 15.;
            if y > 0.8 {
                if key.label == "Alt" {
                    width -= 0.25;
                }
                if left > 3. {
                    left -= 0.25;
                }
                if left > 11. {
                    left -= 0.25;
                }
            } else if left + width > 14.9 {
                width -= 0.5;
            }
            key.frame[0] = left / 14.5;
            key.frame[2] = width / 14.5;
            key.frame[1] = (y * 6. - 0.4) / 5.6;
            key.frame[3] = h * 6. / 5.6;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn low_profile_keys_keep_their_labels_and_do_not_overlap() {
        let (mut keys, _) = crate::template(0);
        compact_function_keys(&mut keys);
        assert_eq!(keys[0].frame[2], keys[2].frame[2]);
        for (i, key) in keys.iter().enumerate() {
            let [x, y, w, h] = key.frame;
            assert!(w > 0. && h > 0. && x + w <= 1. && y + h <= 1.);
            for other in &keys[..i] {
                let [u, v, a, b] = other.frame;
                assert!(x + w <= u || u + a <= x || y + h <= v || v + b <= y);
            }
        }
    }
    #[test]
    fn warp_maps_trapezoid_and_rejects_crossed_corners() {
        let image = RgbImage::from_fn(200, 100, |x, y| Rgb([x as u8, y as u8, 0]));
        let [a, b, c, d] = [pos2(0.25, 0.), pos2(0.75, 0.), pos2(1., 1.), pos2(0., 1.)];
        let result = warp(&image, [a, b, c, d]).unwrap();
        let (w, h) = result.dimensions();
        assert_eq!(w, 150);
        assert!((49..=51).contains(&result.get_pixel(0, 0)[0]));
        assert!(result.get_pixel(w - 1, h - 1)[0] >= 198);
        // The projective midpoint is at one third of the source height.
        assert!((32..=34).contains(&result.get_pixel(w / 2, h / 2)[1]));
        assert!(warp(&image, [a, c, b, d]).is_err());
        assert!(warp(&image, [a, b, b, d]).is_err());
    }
}
