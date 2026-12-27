#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VisualState {
    Disconnected,
    Connected,
    LowBattery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

pub fn state_for_tray(
    connected_count: usize,
    severity: crate::application::tray_model::TraySeverity,
) -> VisualState {
    use crate::application::tray_model::TraySeverity;
    if connected_count == 0 {
        VisualState::Disconnected
    } else if severity == TraySeverity::Red {
        VisualState::LowBattery
    } else {
        VisualState::Connected
    }
}

const SUPERSAMPLE: usize = 4;

pub fn render(size: u32, state: VisualState) -> Raster {
    render_themed(size, state, TaskbarTheme::Dark)
}

pub fn render_themed(size: u32, state: VisualState, theme: TaskbarTheme) -> Raster {
    let n = size.max(16);
    let hi_size = n as usize * SUPERSAMPLE;
    let ink = match theme {
        TaskbarTheme::Light => [0x17, 0x2b, 0x3a, 0xff],
        TaskbarTheme::Dark => [0xf0, 0xf3, 0xf5, 0xff],
    };
    let (fill, fill_rect) = match state {
        VisualState::Disconnected => (
            match theme {
                TaskbarTheme::Light => [0x74, 0x83, 0x8c, 0xff],
                TaskbarTheme::Dark => [0xaa, 0xb5, 0xbc, 0xff],
            },
            None,
        ),
        VisualState::Connected => (
            match theme {
                TaskbarTheme::Light => [0x21, 0x86, 0x53, 0xff],
                TaskbarTheme::Dark => [0x2d, 0x9b, 0x65, 0xff],
            },
            Some((0.25, 0.3125, 0.625, 0.6875)),
        ),
        VisualState::LowBattery => (
            match theme {
                TaskbarTheme::Light => [0xc8, 0x3f, 0x3f, 0xff],
                TaskbarTheme::Dark => [0xf0, 0x6a, 0x6a, 0xff],
            },
            Some((0.25, 0.3125, 0.40625, 0.6875)),
        ),
    };

    let mut hi = vec![[0u8; 4]; hi_size * hi_size];
    for y in 0..hi_size {
        for x in 0..hi_size {
            let px = (x as f32 + 0.5) / hi_size as f32;
            let py = 1.0 - (y as f32 + 0.5) / hi_size as f32;
            let outer = rounded(px, py, 0.125, 0.1875, 0.75, 0.8125, 0.10);
            let interior = rounded(px, py, 0.1875, 0.25, 0.6875, 0.75, 0.045);
            let terminal = rounded(px, py, 0.75, 0.375, 0.875, 0.625, 0.04);
            let i = y * hi_size + x;
            if (outer && !interior) || terminal {
                hi[i] = ink;
            }
            if let Some((x0, y0, x1, y1)) = fill_rect {
                let radius = if state == VisualState::Connected {
                    0.0625
                } else {
                    0.0
                };
                if rounded(px, py, x0, y0, x1, y1, radius) {
                    hi[i] = fill;
                }
            }
            if state == VisualState::Disconnected
                && (0.3125..=0.5625).contains(&px)
                && (py - 0.5).abs() <= 0.0375
            {
                hi[i] = fill;
            }
        }
    }

    let n_usize = n as usize;
    let mut rgba = vec![0u8; n_usize * n_usize * 4];
    for y in 0..n_usize {
        for x in 0..n_usize {
            let mut alpha = 0u32;
            let mut premultiplied = [0u32; 3];
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let sample = hi[(y * SUPERSAMPLE + sy) * hi_size + x * SUPERSAMPLE + sx];
                    alpha += sample[3] as u32;
                    for channel in 0..3 {
                        premultiplied[channel] += sample[channel] as u32 * sample[3] as u32 / 255;
                    }
                }
            }
            let out = (y * n_usize + x) * 4;
            let averaged_alpha = alpha / (SUPERSAMPLE * SUPERSAMPLE) as u32;
            rgba[out + 3] = averaged_alpha as u8;
            if let Some(alpha) = std::num::NonZeroU32::new(alpha) {
                for channel in 0..3 {
                    rgba[out + channel] = (premultiplied[channel] * 255 / alpha) as u8;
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

fn rounded(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, radius: f32) -> bool {
    let cx = x.clamp(x0 + radius, x1 - radius);
    let cy = y.clamp(y0 + radius, y1 - radius);
    (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
        && x >= x0
        && x <= x1
        && y >= y0
        && y <= y1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raster(state: VisualState, size: u32, theme: TaskbarTheme) -> Raster {
        render_themed(size, state, theme)
    }

    fn color_pixels(raster: &Raster, color: [u8; 3]) -> usize {
        raster
            .rgba
            .chunks(4)
            .filter(|pixel| pixel[3] > 0 && pixel[..3] == color)
            .count()
    }

    fn alpha_mask(raster: &Raster) -> Vec<bool> {
        raster
            .rgba
            .chunks(4)
            .enumerate()
            .map(|(index, pixel)| {
                let x = (index % raster.width as usize) as f32 + 0.5;
                let y = 1.0 - ((index / raster.width as usize) as f32 + 0.5) / raster.height as f32;
                let x = x / raster.width as f32;
                let interior = x > 0.1875 && x < 0.6875 && y > 0.25 && y < 0.75;
                interior || pixel[3] > 0
            })
            .collect()
    }

    #[test]
    fn three_states_share_silhouette_and_have_distinct_interior_shapes() {
        for size in [16, 20, 24, 32] {
            for theme in [TaskbarTheme::Light, TaskbarTheme::Dark] {
                let disconnected = raster(VisualState::Disconnected, size, theme);
                let connected = raster(VisualState::Connected, size, theme);
                let low = raster(VisualState::LowBattery, size, theme);
                assert_eq!(alpha_mask(&disconnected), alpha_mask(&connected));
                assert_eq!(alpha_mask(&connected), alpha_mask(&low));
                assert!(disconnected.rgba.chunks(4).any(|px| px[3] == 0));
                let neutral = match theme {
                    TaskbarTheme::Light => [0x74, 0x83, 0x8c],
                    TaskbarTheme::Dark => [0xaa, 0xb5, 0xbc],
                };
                let green = match theme {
                    TaskbarTheme::Light => [0x21, 0x86, 0x53],
                    TaskbarTheme::Dark => [0x2d, 0x9b, 0x65],
                };
                let red = match theme {
                    TaskbarTheme::Light => [0xc8, 0x3f, 0x3f],
                    TaskbarTheme::Dark => [0xf0, 0x6a, 0x6a],
                };
                assert!(color_pixels(&disconnected, neutral) > 0);
                assert!(color_pixels(&connected, green) > color_pixels(&low, red));
                assert!(color_pixels(&low, red) > 0);
                assert_ne!(disconnected.rgba, connected.rgba);
                assert_ne!(connected.rgba, low.rgba);
            }
        }
    }

    #[test]
    fn raster_depends_only_on_visual_state_size_and_theme() {
        for size in [16, 20, 24, 32] {
            for theme in [TaskbarTheme::Light, TaskbarTheme::Dark] {
                let a = raster(VisualState::Connected, size, theme);
                let b = raster(VisualState::Connected, size, theme);
                assert_eq!(a, b);
                assert_eq!(a.rgba.len(), size as usize * size as usize * 4);
            }
        }
    }

    #[test]
    fn connected_block_has_two_pixel_rounded_corners_at_32px() {
        let raster = raster(VisualState::Connected, 32, TaskbarTheme::Dark);
        let pixel = |x: usize, y: usize| {
            let offset = (y * raster.width as usize + x) * 4;
            &raster.rgba[offset..offset + 4]
        };
        let green = [0x2d, 0x9b, 0x65, 0xff];
        assert_eq!(pixel(12, 10), green);
        for (x, y) in [(8, 10), (19, 10), (8, 21), (19, 21)] {
            assert_ne!(pixel(x, y), green, "rounded corner at ({x}, {y})");
        }
    }

    #[test]
    fn grayscale_shapes_remain_distinguishable_by_area_and_extent() {
        for size in [16, 20, 24, 32] {
            let rasters = [
                raster(VisualState::Disconnected, size, TaskbarTheme::Dark),
                raster(VisualState::Connected, size, TaskbarTheme::Dark),
                raster(VisualState::LowBattery, size, TaskbarTheme::Dark),
            ];
            let mut gray_areas = Vec::new();
            for source in rasters {
                let mut gray = source.clone();
                for pixel in gray.rgba.chunks_mut(4) {
                    if pixel[3] > 0 {
                        pixel[..3].fill(128);
                    }
                }
                gray_areas.push(
                    gray.rgba
                        .chunks(4)
                        .filter(|px| px[3] > 0 && px[0] < 200 && px[0] > 0)
                        .count(),
                );
            }
            assert!(gray_areas[1] > gray_areas[2]);
            assert!(gray_areas[2] > gray_areas[0]);
        }
    }
}
