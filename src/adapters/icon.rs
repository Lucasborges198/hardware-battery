#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconColor {
    Gray,
    Green,
    Yellow,
    Red,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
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
    let n = size.clamp(16, 32);
    let mut rgba = vec![0; n as usize * n as usize * 4];
    let c = match color {
        IconColor::Gray => [130, 135, 140, 255],
        IconColor::Green => [35, 190, 80, 255],
        IconColor::Yellow => [245, 190, 35, 255],
        IconColor::Red => [220, 55, 55, 255],
    };
    let w = n as usize;
    for y in 5..n.saturating_sub(4) as usize {
        for x in 2..n.saturating_sub(3) as usize {
            if y == 5
                || y == n as usize - 5
                || x == 2
                || x == w - 4
                || ((x == w - 3) && y > n as usize / 3 && y < n as usize * 2 / 3)
            {
                pixel(&mut rgba, w, x, y, c)
            }
        }
    }
    let s = count.to_string();
    let scale = if s.len() > 1 { 1 } else { 2 };
    let scale_i = scale as i32;
    let dw = (s.len() * 4 * scale) as i32;
    let x0 = (n as i32 - dw) / 2;
    let y0 = (n as i32 - 5 * scale_i) / 2;
    for (i, ch) in s.chars().enumerate() {
        if let Some(d) = ch.to_digit(10) {
            for (row, bits) in DIGITS[d as usize].iter().enumerate() {
                for col in 0..3 {
                    if bits & (1 << (2 - col)) != 0 {
                        for yy in 0..scale {
                            for xx in 0..scale {
                                let x = x0 + i as i32 * 4 * scale_i + col * scale_i + xx as i32;
                                let y = y0 + row as i32 * scale_i + yy as i32;
                                if x >= 0 && y >= 0 && (x as u32) < n && (y as u32) < n {
                                    pixel(
                                        &mut rgba,
                                        w,
                                        x as usize,
                                        y as usize,
                                        [255, 255, 255, 255],
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if charging {
        for y in 7..10.min(n as usize) {
            for x in n as usize - 8..n as usize - 5 {
                pixel(&mut rgba, w, x, y, [255, 255, 255, 255]);
            }
        }
    }
    Raster {
        width: n,
        height: n,
        rgba,
    }
}
fn pixel(v: &mut [u8], w: usize, x: usize, y: usize, c: [u8; 4]) {
    let i = (y * w + x) * 4;
    v[i..i + 4].copy_from_slice(&c)
}
