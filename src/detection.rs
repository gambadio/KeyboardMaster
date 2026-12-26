//! Upright photo -> normalized top-left key rectangles. Pure Rust, no model
//! download or background computer vision service.
type Frame = [f32; 4];

pub fn detect(pixels: &[u8], width: usize, height: usize) -> Vec<Frame> {
    if !(32..=2048).contains(&width)
        || !(32..=2048).contains(&height)
        || width * height != pixels.len()
    {
        return vec![];
    }

    // Integral image for constant-time local means. Local thresholds compensate
    // for the shadow of the camera and uneven lighting across the keyboard.
    let stride = width + 1;
    let mut sums = vec![0u32; stride * (height + 1)];
    let mut histogram = [0usize; 256];
    for y in 0..height {
        let mut row = 0;
        for x in 0..width {
            let p = pixels[y * width + x];
            histogram[p as usize] += 1;
            row += p as u32;
            sums[(y + 1) * stride + x + 1] = row + sums[y * stride + x + 1];
        }
    }
    let radius = (width / 15).min(height / 7).max(5);
    let mut means = vec![0u8; pixels.len()];
    for y in 0..height {
        let (a, b) = (y.saturating_sub(radius), (y + radius + 1).min(height));
        for x in 0..width {
            let (l, r) = (x.saturating_sub(radius), (x + radius + 1).min(width));
            let sum = sums[b * stride + r] + sums[a * stride + l]
                - sums[b * stride + l]
                - sums[a * stride + r];
            means[y * width + x] = (sum as usize / ((b - a) * (r - l))) as u8;
        }
    }
    let global = (sums[sums.len() - 1] as usize / pixels.len()) as i16;
    drop(sums);
    // Mixed-color keyboards can have very dark modifiers alongside white
    // letter keys. Try isolating just the dark or light gaps between keys.
    let quantile = |percent: usize| {
        let mut count = 0;
        histogram
            .iter()
            .position(|n| {
                count += n;
                count >= pixels.len() * percent / 100
            })
            .unwrap() as i16
    };
    let (dark, light) = (quantile(1), quantile(99));
    let step = (light - dark) / 7;
    let mut best = vec![];
    for (base, offset) in [
        (global, 0),
        (dark + step, 0),
        (light - step, 0),
        (0, 4),
        (0, -4),
    ] {
        let mut mask: Vec<u8> = pixels
            .iter()
            .zip(&means)
            .map(|(&p, &mean)| {
                let threshold = if offset == 0 {
                    base
                } else {
                    mean as i16 + offset
                };
                u8::from(p as i16 > threshold)
            })
            .collect();
        let boxes = cluster(components(&mut mask, width, height));
        if boxes.len() > best.len() {
            best = boxes;
        }
    }
    let (w, h) = (width as f32, height as f32);
    best.into_iter()
        .map(|[x, y, a, b]| [x / w, y / h, a / w, b / h])
        .collect()
}

fn components(mask: &mut [u8], width: usize, height: usize) -> Vec<Frame> {
    let mut results = vec![];
    let mut stack = vec![];
    for seed in 0..mask.len() {
        let color = mask[seed];
        if color == 2 {
            continue;
        }
        mask[seed] = 2;
        stack.push(seed);
        let (mut left, mut top, mut right, mut bottom, mut area) = (width, height, 0, 0, 0);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % width, i / width);
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
            area += 1;
            let mut visit = |j: usize| {
                if mask[j] == color {
                    mask[j] = 2;
                    stack.push(j);
                }
            };
            if x > 0 {
                visit(i - 1);
            }
            if x + 1 < width {
                visit(i + 1);
            }
            if y > 0 {
                visit(i - width);
            }
            if y + 1 < height {
                visit(i + width);
            }
        }
        let (w, h) = (right - left + 1, bottom - top + 1);
        // Exclude tiny legends, sparse edges and very large background regions.
        if w >= (width / 48).max(4)
            && h >= (height / 32).max(4)
            && h * 2 <= height
            && w * 3 <= width * 2
            && w * 3 > h
            && w < h * 9
            && area * 100 >= w * h * 56
        {
            results.push([left as f32, top as f32, w as f32, h as f32]);
        }
    }
    results
}

fn cluster(mut boxes: Vec<Frame>) -> Vec<Frame> {
    let sides: Vec<f32> = boxes
        .iter()
        .filter(|b| (0.65..=1.5).contains(&(b[2] / b[3])))
        .map(|b| b[3])
        .collect();
    if sides.len() < 3 {
        return vec![];
    }
    let score = |size: f32| {
        let n = sides
            .iter()
            .filter(|&&h| (h - size).abs() < size * 0.23)
            .count();
        n as f32 * size.sqrt()
    };
    let common = *sides
        .iter()
        .max_by(|&&a, &&b| score(a).total_cmp(&score(b)))
        .unwrap();
    boxes.retain(|b| {
        (0.4..=2.3).contains(&(b[3] / common)) && (0.60..=8.8).contains(&(b[2] / common))
    });
    boxes.sort_by(|a, b| (b[2] * b[3]).total_cmp(&(a[2] * a[3])));
    let mut keys: Vec<Frame> = Vec::new();
    for &[x, y, w, h] in &boxes {
        let (cx, cy) = (x + w / 2., y + h / 2.);
        if keys
            .iter()
            .any(|&[l, t, a, b]| (l..l + a).contains(&cx) && (t..t + b).contains(&cy))
        {
            continue;
        }
        let neighbor = boxes.iter().any(|&[l, t, a, b]| {
            let dx = (cx - l - a / 2.).abs();
            let dy = (cy - t - b / 2.).abs();
            let gap = dx - (w + a) / 2.;
            (dy < common * 0.38 && (0.0..common * 0.85).contains(&gap))
                || (dx < common * 0.6 && (0.0..common * 0.8).contains(&(dy - (h + b) / 2.0)))
        });
        if neighbor {
            keys.push([x, y, w, h]);
        }
    }
    if (4..=160).contains(&keys.len()) {
        keys
    } else {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(dark: bool, gradient: bool) -> Vec<u8> {
        let mut pixels = vec![0; 360 * 150];
        for y in 10..142 {
            for x in 10..350 {
                let (col, row) = ((x - 10) / 34, (y - 10) / 33);
                let gap = (x - 10) % 34 >= 29 && !(row == 3 && (3..=5).contains(&col));
                let legend =
                    (12..=16).contains(&((x - 10) % 34)) && (9..=15).contains(&((y - 10) % 33));
                if !gap && !legend && (y - 10) % 33 < 28 {
                    pixels[y * 360 + x] = 130;
                }
            }
        }
        for (i, value) in pixels.iter_mut().enumerate() {
            *value += if gradient {
                30 + ((i % 360) / 4) as u8
            } else {
                30
            };
            if dark {
                *value = 255 - *value;
            }
        }
        pixels
    }

    #[test]
    fn finds_keys_and_space_bar_in_light_dark_and_shadow() {
        for dark in [true, false] {
            for gradient in [true, false] {
                let frames = detect(&fixture(dark, gradient), 360, 150);
                assert_eq!(frames.len(), 37);
                assert!(frames.iter().any(|b| b[2] > 0.34));
                assert!(frames
                    .iter()
                    .all(|b| b[0] + b[2] <= 1.0 && b[1] + b[3] <= 1.0));
            }
        }
    }

    #[test]
    fn ignores_empty_and_malformed_images() {
        assert!(detect(&[], 350, 120).is_empty());
        assert!(detect(&vec![99; 350 * 120], 350, 120).is_empty());
        assert!(detect(&[], usize::MAX, usize::MAX).is_empty());
    }
}
