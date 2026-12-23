//! A tiny 5x7 bitmap font and line drawing for the dimension labels.

use crate::image::Image;

/// Rows of 5 bits, top to bottom.
fn glyph(c: char) -> Option<[u8; 7]> {
    Some(match c {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        '.' => [0, 0, 0, 0, 0, 0b00110, 0b00110],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        'x' => [0, 0, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001],
        'm' => [0, 0, 0b11010, 0b10101, 0b10101, 0b10101, 0b10101],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        ' ' => [0; 7],
        _ => return None,
    })
}

/// Width in pixels of `text` at the given integer scale.
pub fn text_width(text: &str, scale: u32) -> u32 {
    text.chars().count() as u32 * 6 * scale
}

pub fn text_height(scale: u32) -> u32 {
    7 * scale
}

/// Draw text with its top-left corner at (x, y); unknown characters are skipped.
pub fn draw_text(img: &mut Image, x: i32, y: i32, text: &str, scale: u32, rgb: [u8; 3]) {
    let mut cx = x;
    for c in text.chars() {
        if let Some(rows) = glyph(c) {
            for (ry, row) in rows.iter().enumerate() {
                for rx in 0..5 {
                    if row >> (4 - rx) & 1 == 1 {
                        fill(
                            img,
                            cx + (rx * scale) as i32,
                            y + (ry as u32 * scale) as i32,
                            scale,
                            scale,
                            rgb,
                        );
                    }
                }
            }
        }
        cx += (6 * scale) as i32;
    }
}

fn fill(img: &mut Image, x: i32, y: i32, w: u32, h: u32, rgb: [u8; 3]) {
    for py in y.max(0)..(y + h as i32).min(img.height as i32) {
        for px in x.max(0)..(x + w as i32).min(img.width as i32) {
            img.set(px as u32, py as u32, rgb);
        }
    }
}

/// One pixel wide line (Bresenham), clipped to the image.
pub fn draw_line(img: &mut Image, from: (i32, i32), to: (i32, i32), rgb: [u8; 3]) {
    let (mut x, mut y) = from;
    let (dx, dy) = ((to.0 - x).abs(), -(to.1 - y).abs());
    let (sx, sy) = (if x < to.0 { 1 } else { -1 }, if y < to.1 { 1 } else { -1 });
    let mut err = dx + dy;
    loop {
        if x >= 0 && y >= 0 && (x as u32) < img.width && (y as u32) < img.height {
            img.set(x as u32, y as u32, rgb);
        }
        if (x, y) == to {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_draws_pixels_inside_its_box() {
        let mut img = Image::new(60, 20, [0, 0, 0]);
        draw_text(&mut img, 2, 2, "12.5", 2, [255, 255, 255]);
        let lit = img.data.chunks(3).filter(|p| p[0] == 255).count();
        assert!(lit > 40);
        assert_eq!(img.get(59, 19), [0, 0, 0]);
        assert_eq!(text_width("12.5", 2), 48);
    }

    #[test]
    fn every_label_character_has_a_glyph() {
        for c in "0123456789.-xmXYZ ISOFRNTPGH".chars() {
            assert!(glyph(c).is_some(), "{c}");
        }
    }

    #[test]
    fn line_touches_both_ends_and_clips() {
        let mut img = Image::new(10, 10, [0, 0, 0]);
        draw_line(&mut img, (0, 0), (9, 9), [1, 1, 1]);
        assert_eq!(img.get(0, 0), [1, 1, 1]);
        assert_eq!(img.get(9, 9), [1, 1, 1]);
        draw_line(&mut img, (-5, 5), (20, 5), [2, 2, 2]);
        assert_eq!(img.get(0, 5), [2, 2, 2]);
    }
}
