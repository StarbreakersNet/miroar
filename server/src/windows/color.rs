//! Image d'entrée de NVENC : YUV planaire en plage limitée (« vidéo »), matrice BT.709, calculée par le shader de conversion.
//!
//! Le client décode avec la même matrice et la même plage (il demande à VideoToolbox des tampons
//! « VideoRange ») ; elles sont aussi écrites dans le VUI du flux HEVC (`VUI_*`). En 10 bits, la
//! plage limitée garde 876 niveaux de luminance, plus que les 256 d'un bureau 8 bits : rien n'est perdu. Les plans se suivent dans une seule texture, comme NVENC les attend
//! dans un tampon CUDA : Y, puis U et V (4:4:4), ou Y puis UV entrelacés (4:2:0, NV12 ou P010).
//! En 10 bits, chaque échantillon occupe 16 bits, la valeur dans les 10 bits de poids fort.

use miroar_protocol::video::{BitDepth, ChromaSampling};

pub const VUI_PRIMARIES_BT709: u32 = 1;
/// BT.709, que suppose le client en SDR ; la courbe réelle du bureau (sRGB) en est proche.
pub const VUI_TRANSFER_BT709: u32 = 1;
pub const VUI_MATRIX_BT709: u32 = 1;

const KR: f32 = 0.2126;
const KB: f32 = 0.0722;
const KG: f32 = 1.0 - KR - KB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaneLayout {
    pub width: u32,
    pub height: u32,
    pub chroma: ChromaSampling,
    pub bit_depth: BitDepth,
}

/// Une ligne de coefficients : `valeur = r * c[0] + g * c[1] + b * c[2] + c[3]`, avec r, g, b entre 0 et 1.
pub type Row = [f32; 4];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coefficients {
    pub y: Row,
    pub u: Row,
    pub v: Row,
    pub max_value: u32,
    /// Décalage à gauche qui place la valeur dans les bits de poids fort de l'échantillon.
    pub shift: u32,
}

impl PlaneLayout {
    pub fn new(width: u32, height: u32, chroma: ChromaSampling, bit_depth: BitDepth) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err(format!("définition vide ({width}×{height})"));
        }
        if chroma == ChromaSampling::Yuv420 && (!width.is_multiple_of(2) || !height.is_multiple_of(2)) {
            return Err(format!("4:2:0 impossible en {width}×{height} : définition impaire"));
        }
        Ok(Self { width, height, chroma, bit_depth })
    }

    pub const fn bits(self) -> u32 {
        match self.bit_depth {
            BitDepth::Eight => 8,
            BitDepth::Ten => 10,
        }
    }

    pub const fn bytes_per_sample(self) -> u32 {
        match self.bit_depth {
            BitDepth::Eight => 1,
            BitDepth::Ten => 2,
        }
    }

    /// Hauteur de la texture qui porte tous les plans, en lignes de `width` échantillons.
    pub const fn texture_height(self) -> u32 {
        match self.chroma {
            ChromaSampling::Yuv444 => self.height * 3,
            ChromaSampling::Yuv420 => self.height + self.height / 2,
        }
    }

    pub const fn row_bytes(self) -> u32 {
        self.width * self.bytes_per_sample()
    }

    /// Plage limitée de la recommandation BT.709 : Y de 16 à 235, U et V de 16 à 240 (en 8 bits).
    pub fn coefficients(self) -> Coefficients {
        let scale = (1u32 << (self.bits() - 8)) as f32;
        let (luma, chroma) = (219.0 * scale, 224.0 * scale);
        let (black, middle) = (16.0 * scale, 128.0 * scale);
        let cb = 2.0 * (1.0 - KB);
        let cr = 2.0 * (1.0 - KR);
        Coefficients {
            y: [KR * luma, KG * luma, KB * luma, black],
            u: [-KR / cb * chroma, -KG / cb * chroma, 0.5 * chroma, middle],
            v: [0.5 * chroma, -KG / cr * chroma, -KB / cr * chroma, middle],
            max_value: (1 << self.bits()) - 1,
            shift: self.bytes_per_sample() * 8 - self.bits(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ce que fait le shader (`quantize` dans convert.hlsl).
    fn quantize(row: Row, rgb: [f32; 3], coefficients: &Coefficients) -> u32 {
        let value = row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2] + row[3];
        (value.round().clamp(0.0, coefficients.max_value as f32) as u32) << coefficients.shift
    }

    fn yuv(layout: PlaneLayout, rgb: [f32; 3]) -> [u32; 3] {
        let c = layout.coefficients();
        [quantize(c.y, rgb, &c), quantize(c.u, rgb, &c), quantize(c.v, rgb, &c)]
    }

    fn layout(bit_depth: BitDepth) -> PlaneLayout {
        PlaneLayout::new(3840, 1080, ChromaSampling::Yuv444, bit_depth).unwrap()
    }

    #[test]
    fn ten_bits_use_the_limited_range_in_the_high_bits() {
        let ten = layout(BitDepth::Ten);
        assert_eq!(yuv(ten, [1.0, 1.0, 1.0]), [940 << 6, 512 << 6, 512 << 6]);
        assert_eq!(yuv(ten, [0.0, 0.0, 0.0]), [64 << 6, 512 << 6, 512 << 6]);
        assert_eq!(yuv(ten, [0.5, 0.5, 0.5]), [502 << 6, 512 << 6, 512 << 6]);
    }

    #[test]
    fn eight_bits_are_not_shifted() {
        assert_eq!(yuv(layout(BitDepth::Eight), [1.0, 1.0, 1.0]), [235, 128, 128]);
        assert_eq!(yuv(layout(BitDepth::Eight), [0.0, 0.0, 0.0]), [16, 128, 128]);
    }

    #[test]
    fn saturated_colors_reach_the_chroma_limits() {
        let ten = layout(BitDepth::Ten);
        let [_, _, v] = yuv(ten, [1.0, 0.0, 0.0]);
        let [_, u, _] = yuv(ten, [0.0, 0.0, 1.0]);
        assert_eq!((v >> 6, u >> 6), (960, 960));
        let [_, _, v] = yuv(ten, [0.0, 1.0, 1.0]);
        assert_eq!(v >> 6, 64);
    }

    #[test]
    fn planes_fit_in_one_texture() {
        let yuv444 = layout(BitDepth::Ten);
        assert_eq!((yuv444.texture_height(), yuv444.row_bytes()), (3240, 7680));
        let yuv420 = PlaneLayout::new(3840, 1080, ChromaSampling::Yuv420, BitDepth::Eight).unwrap();
        assert_eq!((yuv420.texture_height(), yuv420.row_bytes()), (1620, 3840));
    }

    #[test]
    fn yuv420_needs_even_dimensions() {
        assert!(PlaneLayout::new(1919, 1080, ChromaSampling::Yuv420, BitDepth::Eight).is_err());
        assert!(PlaneLayout::new(1919, 1080, ChromaSampling::Yuv444, BitDepth::Eight).is_ok());
    }
}
