//! Encoder input frame: limited-range ("video") YUV, computed by the conversion shader.
//!
//! In SDR, the frame is the desktop's (sRGB) with the BT.709 matrix. In HDR, it is HDR10:
//! PQ curve, BT.2020 primaries and matrix. The client decodes with the same matrix and range
//! (it asks VideoToolbox for "VideoRange" buffers); they are also written to the VUI
//! of the HEVC stream. At 10-bit, limited range keeps 876 luma levels, more than the 256
//! of an 8-bit desktop: nothing is lost. For NVENC, planes follow each other in a single texture, as it
//! expects them in a CUDA buffer: Y, then U and V (4:4:4), or Y then interleaved UV (4:2:0, NV12 or P010).
//! At 10-bit, each sample takes 16 bits, the value in the 10 most significant bits. Other encoders
//! read a texture of a video format ([`VideoSurface`]).

use miroar_protocol::video::{BitDepth, ChromaSampling};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colorimetry {
    /// The desktop as is: BT.709 primaries (sRGB's), sRGB curve.
    Sdr,
    /// HDR10: BT.2020 primaries, PQ curve (SMPTE ST 2084).
    Hdr10,
}

/// HEVC VUI codes (ITU-T H.273).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VuiColor {
    pub primaries: u32,
    pub transfer: u32,
    pub matrix: u32,
}

impl Colorimetry {
    pub const fn vui(self) -> VuiColor {
        match self {
            Self::Sdr => VuiColor { primaries: 1, transfer: 13, matrix: 1 },
            Self::Hdr10 => VuiColor { primaries: 9, transfer: 16, matrix: 9 },
        }
    }

    /// Weight of red and blue in luma (KR, KB).
    const fn weights(self) -> (f32, f32) {
        match self {
            Self::Sdr => (0.2126, 0.0722),
            Self::Hdr10 => (0.2627, 0.0593),
        }
    }
}

/// The texture formats AMD and Intel encoders read as they are, filled by the conversion shader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoSurface {
    /// 4:2:0 8-bit: Y plane, then interleaved UV at half resolution.
    Nv12,
    /// 4:2:0 10-bit, as NV12 with 16-bit samples, the value in the 10 most significant bits.
    P010,
    /// 4:4:4 8-bit, packed: V, U, Y, A in one 32-bit word.
    Ayuv,
    /// 4:4:4 10-bit, packed: U, Y, V on 10 bits, A on 2.
    Y410,
}

impl VideoSurface {
    pub const fn of(chroma: ChromaSampling, bit_depth: BitDepth) -> Self {
        match (chroma, bit_depth) {
            (ChromaSampling::Yuv420, BitDepth::Eight) => Self::Nv12,
            (ChromaSampling::Yuv420, BitDepth::Ten) => Self::P010,
            (ChromaSampling::Yuv444, BitDepth::Eight) => Self::Ayuv,
            (ChromaSampling::Yuv444, BitDepth::Ten) => Self::Y410,
        }
    }

    pub const fn is_packed(self) -> bool {
        matches!(self, Self::Ayuv | Self::Y410)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaneLayout {
    pub width: u32,
    pub height: u32,
    pub chroma: ChromaSampling,
    pub bit_depth: BitDepth,
}

/// One row of coefficients: `value = r * c[0] + g * c[1] + b * c[2] + c[3]`, with r, g, b between 0 and 1.
pub type Row = [f32; 4];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coefficients {
    pub y: Row,
    pub u: Row,
    pub v: Row,
    pub max_value: u32,
    /// Left shift that puts the value in the sample's most significant bits.
    pub shift: u32,
}

impl PlaneLayout {
    pub fn new(width: u32, height: u32, chroma: ChromaSampling, bit_depth: BitDepth) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err(format!("empty resolution ({width}x{height})"));
        }
        if chroma == ChromaSampling::Yuv420 && (!width.is_multiple_of(2) || !height.is_multiple_of(2)) {
            return Err(format!("4:2:0 impossible at {width}x{height}: odd resolution"));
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

    /// Height of the texture holding all planes, in rows of `width` samples.
    pub const fn texture_height(self) -> u32 {
        match self.chroma {
            ChromaSampling::Yuv444 => self.height * 3,
            ChromaSampling::Yuv420 => self.height + self.height / 2,
        }
    }

    /// The layout of `surface`'s samples: packed formats keep each value in its own bits, unshifted.
    pub fn video_coefficients(self, colorimetry: Colorimetry, surface: VideoSurface) -> Coefficients {
        let coefficients = self.coefficients(colorimetry);
        if surface.is_packed() { Coefficients { shift: 0, ..coefficients } } else { coefficients }
    }

    pub const fn row_bytes(self) -> u32 {
        self.width * self.bytes_per_sample()
    }

    /// Limited range: Y from 16 to 235, U and V from 16 to 240 (in 8-bit).
    pub fn coefficients(self, colorimetry: Colorimetry) -> Coefficients {
        let (kr, kb) = colorimetry.weights();
        let kg = 1.0 - kr - kb;
        let scale = (1u32 << (self.bits() - 8)) as f32;
        let (luma, chroma) = (219.0 * scale, 224.0 * scale);
        let (black, middle) = (16.0 * scale, 128.0 * scale);
        let cb = 2.0 * (1.0 - kb);
        let cr = 2.0 * (1.0 - kr);
        Coefficients {
            y: [kr * luma, kg * luma, kb * luma, black],
            u: [-kr / cb * chroma, -kg / cb * chroma, 0.5 * chroma, middle],
            v: [0.5 * chroma, -kg / cr * chroma, -kb / cr * chroma, middle],
            max_value: (1 << self.bits()) - 1,
            shift: self.bytes_per_sample() * 8 - self.bits(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the shader does (`quantize` in convert.hlsl).
    fn quantize(row: Row, rgb: [f32; 3], coefficients: &Coefficients) -> u32 {
        let value = row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2] + row[3];
        (value.round().clamp(0.0, coefficients.max_value as f32) as u32) << coefficients.shift
    }

    fn yuv(layout: PlaneLayout, rgb: [f32; 3]) -> [u32; 3] {
        yuv_in(layout, Colorimetry::Sdr, rgb)
    }

    fn yuv_in(layout: PlaneLayout, colorimetry: Colorimetry, rgb: [f32; 3]) -> [u32; 3] {
        let c = layout.coefficients(colorimetry);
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
    fn hdr10_uses_the_bt2020_matrix() {
        let ten = layout(BitDepth::Ten);
        // Pure BT.2020 red in 10-bit, limited range: Y 294, Cb 387, Cr 960.
        let red = yuv_in(ten, Colorimetry::Hdr10, [1.0, 0.0, 0.0]).map(|value| value >> 6);
        assert_eq!(red, [294, 387, 960]);
        assert_eq!(Colorimetry::Hdr10.vui(), VuiColor { primaries: 9, transfer: 16, matrix: 9 });
    }

    #[test]
    fn planes_fit_in_one_texture() {
        let yuv444 = layout(BitDepth::Ten);
        assert_eq!((yuv444.texture_height(), yuv444.row_bytes()), (3240, 7680));
        let yuv420 = PlaneLayout::new(3840, 1080, ChromaSampling::Yuv420, BitDepth::Eight).unwrap();
        assert_eq!((yuv420.texture_height(), yuv420.row_bytes()), (1620, 3840));
    }

    #[test]
    fn packed_samples_are_not_shifted() {
        let ten = PlaneLayout::new(3840, 1080, ChromaSampling::Yuv444, BitDepth::Ten).unwrap();
        assert_eq!(VideoSurface::of(ten.chroma, ten.bit_depth), VideoSurface::Y410);
        assert_eq!(ten.video_coefficients(Colorimetry::Sdr, VideoSurface::Y410).shift, 0);
        let p010 = PlaneLayout::new(3840, 1080, ChromaSampling::Yuv420, BitDepth::Ten).unwrap();
        assert_eq!(p010.video_coefficients(Colorimetry::Sdr, VideoSurface::P010).shift, 6);
    }

    #[test]
    fn yuv420_needs_even_dimensions() {
        assert!(PlaneLayout::new(1919, 1080, ChromaSampling::Yuv420, BitDepth::Eight).is_err());
        assert!(PlaneLayout::new(1919, 1080, ChromaSampling::Yuv444, BitDepth::Eight).is_ok());
    }
}
