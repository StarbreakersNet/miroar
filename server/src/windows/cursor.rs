//! Pointer shape returned by DXGI, turned into a BGRA image that the conversion shader composes on the display.
//!
//! Desktop duplication does not draw the pointer. Two ways to compose it: `Blend`
//! (color pointer, non-premultiplied alpha) and `Xor` (monochrome and masked pointers):
//! a pixel with alpha 255 replaces the display, a pixel with alpha 0 XORs
//! its color into it, so black is transparent and white inverts the display.

use miroar_protocol::layout::CursorMask;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    /// 1 bit per pixel: AND mask then XOR mask, one below the other (double height).
    Monochrome,
    Color,
    /// Color whose alpha is a mask: 0 replaces the display, 255 applies a XOR.
    MaskedColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendMode {
    Blend,
    Xor,
}

pub struct RawShape<'a> {
    pub kind: ShapeKind,
    pub width: u32,
    /// Height reported by DXGI: twice the real height for a monochrome pointer.
    pub height: u32,
    pub pitch: u32,
    pub data: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorImage {
    pub width: u32,
    pub height: u32,
    pub mode: BlendMode,
    /// BGRA, `width * 4` bytes per row.
    pub pixels: Vec<u8>,
}

impl CursorImage {
    /// Which pixels the pointer changes on the display, for a client that hides what is around it.
    pub fn mask(&self) -> Option<CursorMask> {
        let opacity = self.pixels.as_chunks::<4>().0.iter().map(|pixel| match (self.mode, pixel) {
            (BlendMode::Blend, [.., alpha]) => *alpha,
            (BlendMode::Xor, [0, 0, 0, XOR]) => 0,
            (BlendMode::Xor, _) => OPAQUE,
        });
        CursorMask::new(u16::try_from(self.width).ok()?, u16::try_from(self.height).ok()?, opacity)
    }
}

const OPAQUE: u8 = 0xFF;
const XOR: u8 = 0;

/// `None` if the shape is empty or if `data` is shorter than its dimensions announce.
pub fn to_image(shape: &RawShape<'_>) -> Option<CursorImage> {
    let rows = match shape.kind {
        ShapeKind::Monochrome => shape.height / 2,
        ShapeKind::Color | ShapeKind::MaskedColor => shape.height,
    };
    if shape.width == 0 || rows == 0 || shape.data.len() < shape.pitch as usize * shape.height as usize {
        return None;
    }
    match shape.kind {
        ShapeKind::Monochrome => monochrome(shape, rows),
        ShapeKind::Color => color(shape, BlendMode::Blend),
        ShapeKind::MaskedColor => color(shape, BlendMode::Xor),
    }
}

fn monochrome(shape: &RawShape<'_>, rows: u32) -> Option<CursorImage> {
    if shape.pitch * 8 < shape.width {
        return None;
    }
    let mut pixels = Vec::with_capacity(shape.width as usize * rows as usize * 4);
    for y in 0..rows {
        for x in 0..shape.width {
            let and = mask_bit(shape, x, y);
            let xor = mask_bit(shape, x, y + rows);
            let value = if xor { 0xFF } else { 0 };
            let alpha = if and { XOR } else { OPAQUE };
            pixels.extend_from_slice(&[value, value, value, alpha]);
        }
    }
    Some(CursorImage { width: shape.width, height: rows, mode: BlendMode::Xor, pixels })
}

fn mask_bit(shape: &RawShape<'_>, x: u32, y: u32) -> bool {
    let byte = shape.data[(y * shape.pitch + x / 8) as usize];
    byte & (0x80 >> (x % 8)) != 0
}

fn color(shape: &RawShape<'_>, mode: BlendMode) -> Option<CursorImage> {
    let row_len = shape.width as usize * 4;
    if (shape.pitch as usize) < row_len {
        return None;
    }
    let mut pixels = Vec::with_capacity(row_len * shape.height as usize);
    for row in shape.data.chunks(shape.pitch as usize).take(shape.height as usize) {
        pixels.extend_from_slice(&row[..row_len]);
    }
    if mode == BlendMode::Xor {
        for alpha in pixels.iter_mut().skip(3).step_by(4) {
            *alpha = if *alpha == 0 { OPAQUE } else { XOR };
        }
    }
    Some(CursorImage { width: shape.width, height: shape.height, mode, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(image: &CursorImage, x: u32, y: u32) -> [u8; 4] {
        let start = ((y * image.width + x) * 4) as usize;
        image.pixels[start..start + 4].try_into().unwrap()
    }

    #[test]
    fn monochrome_covers_the_four_mask_combinations() {
        // 4 × 1: AND mask 0b0011, XOR mask 0b0101; one row of each, 1 byte per row.
        let data = [0b0011_0000, 0b0101_0000];
        let shape = RawShape { kind: ShapeKind::Monochrome, width: 4, height: 2, pitch: 1, data: &data };
        let image = to_image(&shape).unwrap();
        assert_eq!((image.width, image.height, image.mode), (4, 1, BlendMode::Xor));
        assert_eq!(pixel(&image, 0, 0), [0, 0, 0, OPAQUE], "noir");
        assert_eq!(pixel(&image, 1, 0), [0xFF, 0xFF, 0xFF, OPAQUE], "blanc");
        assert_eq!(pixel(&image, 2, 0), [0, 0, 0, XOR], "transparent");
        assert_eq!(pixel(&image, 3, 0), [0xFF, 0xFF, 0xFF, XOR], "inversion");
        assert_eq!(image.mask().unwrap().opacity(), [OPAQUE, OPAQUE, 0, OPAQUE]);
    }

    #[test]
    fn color_keeps_pixels_and_drops_row_padding() {
        let data = [1, 2, 3, 4, 9, 9, 9, 9, 5, 6, 7, 8, 9, 9, 9, 9];
        let shape = RawShape { kind: ShapeKind::Color, width: 1, height: 2, pitch: 8, data: &data };
        let image = to_image(&shape).unwrap();
        assert_eq!(image.mode, BlendMode::Blend);
        assert_eq!(image.pixels, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(image.mask().unwrap().opacity(), [4, 8]);
    }

    #[test]
    fn masked_color_turns_its_mask_into_alpha() {
        let data = [10, 20, 30, 0, 40, 50, 60, 0xFF];
        let shape = RawShape { kind: ShapeKind::MaskedColor, width: 2, height: 1, pitch: 8, data: &data };
        let image = to_image(&shape).unwrap();
        assert_eq!(image.mode, BlendMode::Xor);
        assert_eq!(image.pixels, [10, 20, 30, OPAQUE, 40, 50, 60, XOR]);
    }

    #[test]
    fn refuses_a_truncated_shape() {
        let data = [0u8; 7];
        let shape = RawShape { kind: ShapeKind::Color, width: 1, height: 2, pitch: 4, data: &data };
        assert_eq!(to_image(&shape), None);
    }
}
