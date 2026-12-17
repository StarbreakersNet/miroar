//! Le flux vidéo de Windows : duplication DXGI → conversion YUV (D3D11) → copie CUDA → NVENC, sans quitter la carte.

use std::time::Duration;

use miroar_protocol::now_us;
use miroar_protocol::video::{BitDepth, Codec, Resolution, SourceColor, VideoFormat};

use super::capture::DesktopCapture;
use super::color::{Colorimetry, PlaneLayout};
use super::convert::{ColorPath, Converter};
use super::cuda::CudaInterop;
use super::nvenc::{Api, Encoder, Settings};
use super::{d3d, display};
use crate::media::{EncodedFrame, MediaError, VideoStream};

/// L'ordre des champs est celui de leur libération : la session NVENC avant le tampon CUDA
/// qu'elle a enregistré, et CUDA avant la texture D3D11 qu'il a enregistrée.
pub struct WindowsVideo {
    encoder: Encoder,
    cuda: CudaInterop,
    converter: Converter,
    capture: DesktopCapture,
    format: VideoFormat,
    buffer: Vec<u8>,
    has_image: bool,
    source_color: SourceColor,
    has_gpu_priority: bool,
}

impl WindowsVideo {
    pub fn open(display: u32, requested: &VideoFormat) -> Result<Self, MediaError> {
        let gpu = d3d::open(display)?;
        let display_color = display::query(&gpu.output);
        log::info!(
            "écran {} dans Windows, blanc SDR à {:.0} nits",
            if display_color.is_hdr { "en HDR" } else { "en SDR" },
            display_color.sdr_white_nits
        );
        let capture = DesktopCapture::new(&gpu, display_color.is_hdr)?;
        let (width, height) = capture.size();
        let mut cuda = CudaInterop::new(&gpu.adapter)?;
        let mut encoder = Encoder::open(Api::load()?, cuda.context())?;
        let capabilities = encoder.capabilities()?;
        if !capabilities.fits(width, height) {
            return Err(MediaError::Encoder(format!(
                "{width}×{height} dépasse ce que NVENC encode ({}×{})",
                capabilities.max_width, capabilities.max_height
            )));
        }
        let (chroma, bit_depth) = capabilities.clamp(requested.chroma, requested.bit_depth);
        let layout = PlaneLayout::new(width, height, chroma, bit_depth).map_err(MediaError::Encoder)?;
        let hdr = hdr_output(requested, bit_depth, display_color.is_hdr, capture.is_linear());
        let colorimetry = if hdr { Colorimetry::Hdr10 } else { Colorimetry::Sdr };
        let color = ColorPath {
            is_linear_input: capture.is_linear(),
            output: colorimetry,
            sdr_white_nits: display_color.sdr_white_nits,
        };
        let converter = Converter::new(&gpu.device, &gpu.context, layout, color)?;
        cuda.register(converter.planes(), layout)?;
        let settings = Settings { layout, colorimetry, fps: requested.fps, bitrate_kbps: requested.bitrate_kbps };
        encoder.initialize(&settings, cuda.buffer(), cuda.pitch())?;
        let format = VideoFormat {
            resolution: Resolution { width, height },
            codec: Codec::Hevc,
            chroma,
            bit_depth,
            hdr,
            ..*requested
        };
        log::info!("vidéo : {format:?}");
        let source_color = display_color.to_source(capture.is_linear());
        Ok(Self {
            encoder,
            cuda,
            converter,
            capture,
            format,
            buffer: Vec::new(),
            has_image: false,
            source_color,
            has_gpu_priority: gpu.has_priority,
        })
    }

    fn encode(&mut self, force_keyframe: bool) -> Result<bool, MediaError> {
        let desktop = self.capture.desktop_view().expect("encodé seulement après une première image").clone();
        self.converter.convert(&desktop, self.capture.pointer())?;
        self.cuda.copy_texture()?;
        self.encoder.encode(force_keyframe, &mut self.buffer)
    }
}

/// Le HDR n'a de sens que si Windows compose le bureau en HDR, et demande 10 bits.
fn hdr_output(requested: &VideoFormat, bit_depth: BitDepth, is_hdr_display: bool, is_linear: bool) -> bool {
    if !requested.hdr {
        return false;
    }
    let is_possible = bit_depth == BitDepth::Ten && is_hdr_display && is_linear;
    if !is_possible {
        log::warn!(
            "HDR demandé mais impossible : {}",
            if !is_hdr_display {
                "le HDR n'est pas activé dans Windows pour cet écran"
            } else if bit_depth != BitDepth::Ten {
                "il faut un flux 10 bits"
            } else {
                "le bureau HDR n'a pas pu être capturé"
            }
        );
    }
    is_possible
}

impl VideoStream for WindowsVideo {
    fn format(&self) -> VideoFormat {
        self.format
    }

    fn source_color(&self) -> Option<SourceColor> {
        Some(self.source_color)
    }

    fn take_screen_frames(&mut self) -> Option<u32> {
        Some(self.capture.take_screen_frames())
    }

    fn has_gpu_priority(&self) -> bool {
        self.has_gpu_priority
    }

    /// Une image clé demandée part tout de suite, avec la dernière image du bureau si rien n'a changé.
    fn next_frame(&mut self, timeout: Duration, force_keyframe: bool) -> Result<Option<EncodedFrame<'_>>, MediaError> {
        let wait = if force_keyframe && self.has_image { Duration::ZERO } else { timeout };
        let update = self.capture.acquire(wait)?;
        let capture_time_us = now_us();
        if update.shape {
            self.converter.set_cursor(self.capture.pointer().shape.as_ref())?;
        }
        self.has_image |= update.image;
        if !self.has_image || !(update.image || update.pointer || force_keyframe) {
            return Ok(None);
        }
        let is_keyframe = self.encode(force_keyframe)?;
        let qp = Some(self.encoder.last_qp());
        Ok(Some(EncodedFrame { data: &self.buffer, is_keyframe, capture_time_us, qp }))
    }
}

/// Le chemin complet sur une vraie carte NVIDIA : `cargo test -p miroar-server -- --ignored` sur le PC.
#[cfg(test)]
mod tests {
    use miroar_protocol::video::ChromaSampling;

    use super::*;

    fn has_start_code(data: &[u8]) -> bool {
        data.starts_with(&[0, 0, 0, 1]) || data.starts_with(&[0, 0, 1])
    }

    /// Type de la première unité NAL (HEVC : 6 bits après le premier bit).
    fn first_nal_type(data: &[u8]) -> u8 {
        let start = if data.starts_with(&[0, 0, 0, 1]) { 4 } else { 3 };
        (data[start] >> 1) & 0x3F
    }

    #[test]
    #[ignore = "demande un écran et une carte NVIDIA"]
    fn encodes_the_desktop_in_hevc_444_ten_bits() {
        let requested = VideoFormat::default();
        let mut video = WindowsVideo::open(0, &requested).expect("ouverture");
        let format = video.format();
        assert_eq!((format.chroma, format.bit_depth), (ChromaSampling::Yuv444, BitDepth::Ten));
        let mut keyframes = 0;
        for index in 0..60 {
            let Some(frame) = video.next_frame(Duration::from_millis(100), index % 20 == 0).expect("image") else {
                continue;
            };
            assert!(has_start_code(frame.data), "Annex B");
            if frame.is_keyframe {
                assert_eq!(first_nal_type(frame.data), 32, "VPS en tête d'une image clé");
                keyframes += 1;
            }
        }
        assert!(keyframes >= 3, "une image clé par demande, même sans changement à l'écran");
    }
}
