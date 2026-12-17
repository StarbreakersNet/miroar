//! Le flux vidéo de Windows : duplication DXGI → conversion YUV (D3D11) → copie CUDA → NVENC, sans quitter la carte.

use std::time::Duration;

use miroar_protocol::now_us;
use miroar_protocol::video::{Codec, Resolution, VideoFormat};

use super::capture::DesktopCapture;
use super::color::PlaneLayout;
use super::convert::Converter;
use super::cuda::CudaInterop;
use super::d3d;
use super::nvenc::{Api, Encoder, Settings};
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
}

impl WindowsVideo {
    pub fn open(display: u32, requested: &VideoFormat) -> Result<Self, MediaError> {
        let gpu = d3d::open(display)?;
        let capture = DesktopCapture::new(&gpu)?;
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
        let converter = Converter::new(&gpu.device, &gpu.context, layout)?;
        cuda.register(converter.planes(), layout)?;
        let settings = Settings { layout, fps: requested.fps, bitrate_kbps: requested.bitrate_kbps };
        encoder.initialize(&settings, cuda.buffer(), cuda.pitch())?;
        let format = VideoFormat {
            resolution: Resolution { width, height },
            codec: Codec::Hevc,
            chroma,
            bit_depth,
            hdr: false,
            ..*requested
        };
        log::info!("vidéo : {format:?}");
        Ok(Self { encoder, cuda, converter, capture, format, buffer: Vec::new(), has_image: false })
    }

    fn encode(&mut self, force_keyframe: bool) -> Result<bool, MediaError> {
        let desktop = self.capture.desktop_view().expect("encodé seulement après une première image").clone();
        self.converter.convert(&desktop, self.capture.pointer())?;
        self.cuda.copy_texture()?;
        self.encoder.encode(force_keyframe, &mut self.buffer)
    }
}

impl VideoStream for WindowsVideo {
    fn format(&self) -> VideoFormat {
        self.format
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
        Ok(Some(EncodedFrame { data: &self.buffer, is_keyframe, capture_time_us }))
    }
}

/// Le chemin complet sur une vraie carte NVIDIA : `cargo test -p miroar-server -- --ignored` sur le PC.
#[cfg(test)]
mod tests {
    use miroar_protocol::video::{BitDepth, ChromaSampling};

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
