#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconColor {
    Gray,
    Green,
    Yellow,
    Red,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskbarTheme {
    Light,
    Dark,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
const DIGITS: [[u8; 7]; 10] = [
    [
        0b1111110, 0b1000010, 0b1000010, 0b1000010, 0b1000010, 0b1000010, 0b1111110,
    ],
    [
        0b0010000, 0b0110000, 0b0010000, 0b0010000, 0b0010000, 0b0010000, 0b0111000,
    ],
    [
        0b1111110, 0b0000010, 0b0000010, 0b1111110, 0b1000000, 0b1000000, 0b1111110,
    ],
    [
        0b1111110, 0b0000010, 0b0000010, 0b0111110, 0b0000010, 0b0000010, 0b1111110,
    ],
    [
        0b1000010, 0b1000010, 0b1000010, 0b1111110, 0b0000010, 0b0000010, 0b0000010,
    ],
    [
        0b1111110, 0b1000000, 0b1000000, 0b1111110, 0b0000010, 0b0000010, 0b1111110,
    ],
    [
        0b1111110, 0b1000000, 0b1000000, 0b1111110, 0b1000010, 0b1000010, 0b1111110,
    ],
    [
        0b1111110, 0b0000010, 0b0000100, 0b0001000, 0b0010000, 0b0010000, 0b0010000,
    ],
    [
        0b1111110, 0b1000010, 0b1000010, 0b1111110, 0b1000010, 0b1000010, 0b1111110,
    ],
    [
        0b1111110, 0b1000010, 0b1000010, 0b1111110, 0b0000010, 0b0000010, 0b1111110,
    ],
];
pub fn color_for(percent: Option<u8>, threshold: u8) -> IconColor {
    match percent {
        None => IconColor::Gray,
        Some(n) if n <= threshold => IconColor::Red,
        Some(n) if n <= 50 => IconColor::Yellow,
        Some(_) => IconColor::Green,
    }
}
pub fn render(size: u32, count: usize, color: IconColor, charging: bool) -> Raster {
    render_themed(size, count, color, charging, TaskbarTheme::Dark)
}
pub fn render_themed(
    size: u32,
    count: usize,
    color: IconColor,
    charging: bool,
    theme: TaskbarTheme,
) -> Raster {
    let n = size.max(16);
    let h = n as usize * 4;
    let mut hi = vec![[0u8; 4]; h * h];
    let fill = match color {
        IconColor::Gray => [135, 147, 155, 255],
        IconColor::Green => [46, 170, 105, 255],
        IconColor::Yellow => [232, 165, 42, 255],
        IconColor::Red => [216, 75, 75, 255],
    };
    let ink = match theme {
        TaskbarTheme::Light => [23, 43, 58, 255],
        TaskbarTheme::Dark => [244, 240, 232, 255],
    };
    // Normalized geometry is sampled at 4x. Pixel centers keep edges stable at all DPI sizes.
    for y in 0..h {
        for x in 0..h {
            let px = (x as f32 + 0.5) / h as f32;
            let py = 1.0 - (y as f32 + 0.5) / h as f32;
            let body = rounded(px, py, 0.12, 0.22, 0.82, 0.78, 0.105);
            let inner = rounded(px, py, 0.205, 0.305, 0.735, 0.695, 0.045);
            let terminal = rounded(px, py, 0.82, 0.4, 0.92, 0.6, 0.035);
            let i = y * h + x;
            if body && !inner {
                hi[i] = ink
            }
            if inner {
                hi[i] = fill
            }
            if terminal {
                hi[i] = ink
            }
        }
    }
    let label = if count >= 4 {
        "4+".to_string()
    } else {
        count.to_string()
    };
    let (gw, gh) = if label.len() > 1 {
        (0.20, 0.25)
    } else {
        (0.31, 0.31)
    };
    let gap = if label.len() > 1 { 0.03 } else { 0.0 };
    let total = gw * label.len() as f32 + gap;
    let left = 0.47 - total / 2.0 - if charging { 0.075 } else { 0.0 };
    for (di, ch) in label.chars().enumerate() {
        if let Some(d) = ch.to_digit(10) {
            let x0 = left + di as f32 * (gw + gap);
            let y0 = 0.5 - gh / 2.0;
            for (row, digit_row) in DIGITS[d as usize].iter().enumerate() {
                for col in 0..6 {
                    if digit_row & (1 << (6 - col)) != 0 {
                        let x = x0 + col as f32 * gw / 6.0;
                        let y = y0 + (6 - row) as f32 * gh / 7.0;
                        paint_rect(&mut hi, n as usize, x, y, x + gw / 6.0, y + gh / 7.0, ink)
                    }
                }
            }
        } else if ch == '+' {
            let x = left + di as f32 * (gw + gap) + gw * 0.1;
            paint_rect(&mut hi, n as usize, x, 0.475, x + gw * 0.8, 0.525, ink);
            paint_rect(
                &mut hi,
                n as usize,
                x + gw * 0.4,
                0.425,
                x + gw * 0.4 + 0.04,
                0.575,
                ink,
            );
        }
    }
    if charging {
        polyline(
            &mut hi,
            n as usize,
            &[
                (0.715, 0.345),
                (0.675, 0.385),
                (0.715, 0.385),
                (0.685, 0.425),
            ],
            0.035,
            ink,
        );
    }
    let mut rgba = vec![0u8; (n * n * 4) as usize];
    let nn = n as usize;
    for y in 0..nn {
        for x in 0..nn {
            let mut a = 0u32;
            let mut p = [0u32; 3];
            for sy in 0..4 {
                for sx in 0..4 {
                    let c = hi[(y * 4 + sy) * h + x * 4 + sx];
                    let aa = c[3] as u32;
                    a += aa;
                    for k in 0..3 {
                        p[k] += c[k] as u32 * aa / 255;
                    }
                }
            }
            let o = (y * nn + x) * 4;
            let alpha = a / 16;
            rgba[o + 3] = alpha as u8;
            if alpha > 0 {
                for k in 0..3 {
                    rgba[o + k] = (p[k] * 255 / a) as u8;
                }
            }
        }
    }
    Raster {
        width: n,
        height: n,
        rgba,
    }
}
fn rounded(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r && x >= x0 && x <= x1 && y >= y0 && y <= y1
}
fn paint_rect(buf: &mut [[u8; 4]], n: usize, x0: f32, y0: f32, x1: f32, y1: f32, c: [u8; 4]) {
    let h = n * 4;
    for y in 0..h {
        for x in 0..h {
            let px = (x as f32 + 0.5) / h as f32;
            let py = 1.0 - (y as f32 + 0.5) / h as f32;
            if px >= x0 && px <= x1 && py >= y0 && py <= y1 {
                buf[y * h + x] = c
            }
        }
    }
}
fn polyline(buf: &mut [[u8; 4]], n: usize, pts: &[(f32, f32)], w: f32, c: [u8; 4]) {
    let h = n * 4;
    for y in 0..h {
        for x in 0..h {
            let px = (x as f32 + 0.5) / h as f32;
            let py = 1.0 - (y as f32 + 0.5) / h as f32;
            for seg in pts.windows(2) {
                if distance(px, py, seg[0], seg[1]) <= w / 2.0 {
                    buf[y * h + x] = c;
                    break;
                }
            }
        }
    }
}
fn distance(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let vx = b.0 - a.0;
    let vy = b.1 - a.1;
    let t = (((x - a.0) * vx + (y - a.1) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
    ((x - a.0 - t * vx).powi(2) + (y - a.1 - t * vy).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(r: &Raster, x: f32, y: f32) -> [u8; 4] {
        let px = (x * r.width as f32) as usize;
        let py = ((1.0 - y) * r.height as f32) as usize;
        let i = (py * r.width as usize + px) * 4;
        r.rgba[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn dpi_counts_states_colors_theme_and_charge_are_distinct() {
        for size in [16, 20, 24, 32, 40] {
            let rasters: Vec<_> = (0..=4)
                .map(|c| render_themed(size, c, IconColor::Green, false, TaskbarTheme::Dark))
                .collect();
            for r in &rasters {
                assert_eq!(r.width, size);
                assert_eq!(r.rgba.len(), size as usize * size as usize * 4);
                assert!(r.rgba.iter().any(|v| *v != 0));
            }
            for i in 0..4 {
                assert_ne!(rasters[i].rgba, rasters[i + 1].rgba)
            }
            let green = render_themed(size, 1, IconColor::Green, false, TaskbarTheme::Dark);
            for color in [IconColor::Gray, IconColor::Yellow, IconColor::Red] {
                assert_ne!(
                    green.rgba,
                    render_themed(size, 1, color, false, TaskbarTheme::Dark).rgba
                )
            }
            assert_ne!(
                green.rgba,
                render_themed(size, 1, IconColor::Green, true, TaskbarTheme::Dark).rgba
            );
            assert_ne!(
                green.rgba,
                render_themed(size, 1, IconColor::Green, false, TaskbarTheme::Light).rgba
            )
        }
    }

    #[test]
    fn glyphs_close_on_the_right_and_one_is_upright() {
        let zero = render_themed(64, 0, IconColor::Green, false, TaskbarTheme::Dark);
        let one = render_themed(64, 1, IconColor::Green, false, TaskbarTheme::Dark);
        let three = render_themed(64, 3, IconColor::Green, false, TaskbarTheme::Dark);
        let ink = [244, 240, 232, 255];
        assert_eq!(
            pixel(&zero, 0.598, 0.625),
            ink,
            "zero right stroke is closed"
        );
        assert_eq!(
            pixel(&three, 0.598, 0.625),
            ink,
            "three right stroke is closed"
        );
        assert_ne!(pixel(&one, 0.34, 0.64), ink, "one has a narrow top");
        assert_eq!(pixel(&one, 0.38, 0.37), ink, "one has a wider base");
    }

    #[test]
    fn four_plus_and_charge_pixels_stay_inside_battery_body() {
        let plain = render_themed(64, 4, IconColor::Green, false, TaskbarTheme::Dark);
        let charged = render_themed(64, 4, IconColor::Green, true, TaskbarTheme::Dark);
        let ink = [244, 240, 232, 255];
        for y in 0..plain.height {
            for x in 0..plain.width {
                let nx = (x as f32 + 0.5) / plain.width as f32;
                let ny = 1.0 - (y as f32 + 0.5) / plain.height as f32;
                if pixel(&plain, nx, ny) == ink && nx > 0.24 && nx < 0.70 && ny > 0.36 && ny < 0.64
                {
                    assert!(
                        rounded(nx, ny, 0.205, 0.305, 0.735, 0.695, 0.045),
                        "4+ escaped cell at ({nx}, {ny})"
                    );
                }
                if pixel(&plain, nx, ny) != pixel(&charged, nx, ny) {
                    let body = rounded(nx, ny, 0.12, 0.22, 0.82, 0.78, 0.105);
                    let terminal = rounded(nx, ny, 0.82, 0.4, 0.92, 0.6, 0.035);
                    assert!(
                        body || terminal,
                        "charge escaped battery silhouette at ({nx}, {ny})"
                    );
                }
            }
        }
    }

    #[test]
    fn digits_and_charging_marker_keep_high_contrast_at_small_sizes() {
        for size in [16, 32] {
            for count in [0, 1, 2, 3, 4] {
                let raster =
                    render_themed(size, count, IconColor::Green, false, TaskbarTheme::Dark);
                let bright = raster
                    .rgba
                    .chunks(4)
                    .filter(|px| px[0] >= 180 && px[1] >= 180 && px[2] >= 180 && px[3] > 0)
                    .count();
                assert!(
                    bright > if size == 16 { 8 } else { 24 },
                    "digit {count} is washed out at {size}px"
                );
            }
            let plain = render_themed(size, 1, IconColor::Green, false, TaskbarTheme::Dark);
            let charged = render_themed(size, 1, IconColor::Green, true, TaskbarTheme::Dark);
            let charge_ink_pixels = plain
                .rgba
                .chunks(4)
                .zip(charged.rgba.chunks(4))
                .filter(|(before, after)| {
                    before != after && after[0] > 100 && after[1] > 170 && after[2] > 115
                })
                .count();
            assert!(
                charge_ink_pixels > 0,
                "charging marker must use visible ink at {size}px"
            );
        }
    }

    #[test]
    fn charge_mark_is_separated_from_outer_edge_for_both_labels_and_themes() {
        for size in [16, 20, 24, 32] {
            for theme in [TaskbarTheme::Dark, TaskbarTheme::Light] {
                for count in [1, 4] {
                    let plain = render_themed(size, count, IconColor::Green, false, theme);
                    let charged = render_themed(size, count, IconColor::Green, true, theme);
                    let changed: Vec<_> = plain
                        .rgba
                        .chunks(4)
                        .zip(charged.rgba.chunks(4))
                        .enumerate()
                        .filter(|(_, (a, b))| a != b)
                        .map(|(i, _)| i)
                        .collect();
                    assert!(!changed.is_empty(), "charge marker missing at {size}px");
                    for i in changed {
                        let x = (i % size as usize) as f32 / size as f32;
                        let y = 1.0 - (i / size as usize) as f32 / size as f32;
                        assert!(x < 0.76, "charge marker too close to outer right edge");
                        assert!(y > 0.30, "charge marker too close to outer bottom edge");
                    }
                }
            }
        }
    }
}
