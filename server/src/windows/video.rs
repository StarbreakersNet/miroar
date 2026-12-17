//! The Windows video stream: DXGI duplication → YUV conversion (D3D11) → CUDA copy → NVENC, without leaving the GPU.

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

/// Field order is drop order: the NVENC session before the CUDA buffer
/// it registered, and CUDA before the D3D11 texture it registered.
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
    display_id: String,
}

impl WindowsVideo {
    pub fn open(display: Option<&str>, fallback: u32, requested: &VideoFormat) -> Result<Self, MediaError> {
        let gpu = d3d::open(display, fallback)?;
        let display_color = display::query(&gpu.output);
        log::info!(
            "Display is {} in Windows, SDR white at {:.0} nits",
            if display_color.is_hdr { "HDR" } else { "SDR" },
            display_color.sdr_white_nits
        );
        let capture = DesktopCapture::new(&gpu, display_color.is_hdr)?;
        let source = capture.size();
        let Resolution { width, height } =
            Resolution { width: source.0, height: source.1 }.fit_within(requested.resolution);
        if (width, height) != source {
            log::info!("Reducing the display's {}x{} to {width}x{height}", source.0, source.1);
        }
        let mut cuda = CudaInterop::new(&gpu.adapter)?;
        let mut encoder = Encoder::open(Api::load()?, cuda.context())?;
        let capabilities = encoder.capabilities()?;
        if !capabilities.fits(width, height) {
            return Err(MediaError::Encoder(format!(
                "{width}x{height} exceeds what NVENC can encode ({}x{})",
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
        let converter = Converter::new(&gpu.device, &gpu.context, source, layout, color)?;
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
        log::info!("Video format: {format:?}");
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
            display_id: gpu.display_id,
        })
    }

    fn encode(&mut self, force_keyframe: bool) -> Result<bool, MediaError> {
        let desktop = self.capture.desktop_view().expect("encoded only after a first frame").clone();
        self.converter.convert(&desktop, self.capture.pointer())?;
        self.cuda.copy_texture()?;
        self.encoder.encode(force_keyframe, &mut self.buffer)
    }
}

/// HDR only makes sense if Windows composes the desktop in HDR, and requires 10-bit.
fn hdr_output(requested: &VideoFormat, bit_depth: BitDepth, is_hdr_display: bool, is_linear: bool) -> bool {
    if !requested.hdr {
        return false;
    }
    let is_possible = bit_depth == BitDepth::Ten && is_hdr_display && is_linear;
    if !is_possible {
        log::warn!(
            "HDR requested but unavailable: {}",
            if !is_hdr_display {
                "HDR is not enabled in Windows for this display"
            } else if bit_depth != BitDepth::Ten {
                "a 10-bit stream is required"
            } else {
                "the HDR desktop could not be captured"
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

    fn display_id(&self) -> Option<String> {
        Some(self.display_id.clone())
    }

    fn take_screen_frames(&mut self) -> Option<u32> {
        Some(self.capture.take_screen_frames())
    }

    fn has_gpu_priority(&self) -> bool {
        self.has_gpu_priority
    }

    /// A requested keyframe leaves right away, with the last desktop image if nothing changed.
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

/// The full pipeline on a real NVIDIA GPU: `cargo test -p miroar-server -- --ignored` on the host.
#[cfg(test)]
mod tests {
    use miroar_protocol::video::ChromaSampling;

    use super::*;

    fn has_start_code(data: &[u8]) -> bool {
        data.starts_with(&[0, 0, 0, 1]) || data.starts_with(&[0, 0, 1])
    }

    /// Type of the first NAL unit (HEVC: 6 bits after the first bit).
    fn first_nal_type(data: &[u8]) -> u8 {
        let start = if data.starts_with(&[0, 0, 0, 1]) { 4 } else { 3 };
        (data[start] >> 1) & 0x3F
    }

    #[test]
    #[ignore = "needs a display and an NVIDIA GPU"]
    fn encodes_the_desktop_in_hevc_444_ten_bits() {
        let requested = VideoFormat::default();
        let mut video = WindowsVideo::open(None, 0, &requested).expect("open");
        let format = video.format();
        assert_eq!((format.chroma, format.bit_depth), (ChromaSampling::Yuv444, BitDepth::Ten));
        let mut keyframes = 0;
        for index in 0..60 {
            let Some(frame) = video.next_frame(Duration::from_millis(100), index % 20 == 0).expect("frame") else {
                continue;
            };
            assert!(has_start_code(frame.data), "Annex B");
            if frame.is_keyframe {
                assert_eq!(first_nal_type(frame.data), 32, "VPS at the start of a keyframe");
                keyframes += 1;
            }
        }
        assert!(keyframes >= 3, "one keyframe per request, even without any change on screen");
    }
}
