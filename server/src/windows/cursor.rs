//! Forme du pointeur rendue par DXGI, ramenée à une image BGRA que le shader de conversion compose sur l'écran.
//!
//! La duplication d'écran ne dessine pas le pointeur. Deux façons de le composer : `Blend`
//! (pointeur couleur, alpha non prémultiplié) et `Xor` (pointeurs monochromes et à masque) :
//! un pixel d'alpha 255 remplace l'écran, un pixel d'alpha 0 lui applique un ou exclusif avec
//! sa couleur, donc le noir est transparent et le blanc inverse l'écran.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    /// 1 bit par pixel : masque ET puis masque XOR, l'un sous l'autre (hauteur doublée).
    Monochrome,
    Color,
    /// Couleur dont l'alpha est un masque : 0 remplace l'écran, 255 applique un XOR.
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
    /// Hauteur donnée par DXGI : double de la hauteur réelle pour un pointeur monochrome.
    pub height: u32,
    pub pitch: u32,
    pub data: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorImage {
    pub width: u32,
    pub height: u32,
    pub mode: BlendMode,
    /// BGRA, `width * 4` octets par ligne.
    pub pixels: Vec<u8>,
}

const OPAQUE: u8 = 0xFF;
const XOR: u8 = 0;

/// `None` si la forme est vide ou si `data` est plus court que ce qu'annoncent ses dimensions.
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
        // 4 × 1 : masque ET 0b0011, masque XOR 0b0101 ; une ligne de chaque, 1 octet par ligne.
        let data = [0b0011_0000, 0b0101_0000];
        let shape = RawShape { kind: ShapeKind::Monochrome, width: 4, height: 2, pitch: 1, data: &data };
        let image = to_image(&shape).unwrap();
        assert_eq!((image.width, image.height, image.mode), (4, 1, BlendMode::Xor));
        assert_eq!(pixel(&image, 0, 0), [0, 0, 0, OPAQUE], "noir");
        assert_eq!(pixel(&image, 1, 0), [0xFF, 0xFF, 0xFF, OPAQUE], "blanc");
        assert_eq!(pixel(&image, 2, 0), [0, 0, 0, XOR], "transparent");
        assert_eq!(pixel(&image, 3, 0), [0xFF, 0xFF, 0xFF, XOR], "inversion");
    }

    #[test]
    fn color_keeps_pixels_and_drops_row_padding() {
        let data = [1, 2, 3, 4, 9, 9, 9, 9, 5, 6, 7, 8, 9, 9, 9, 9];
        let shape = RawShape { kind: ShapeKind::Color, width: 1, height: 2, pitch: 8, data: &data };
        let image = to_image(&shape).unwrap();
        assert_eq!(image.mode, BlendMode::Blend);
        assert_eq!(image.pixels, [1, 2, 3, 4, 5, 6, 7, 8]);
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
