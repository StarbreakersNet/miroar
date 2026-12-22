//! The Windows video stream: DXGI duplication → YUV conversion (D3D11) → hardware encoder, without leaving the GPU.
//!
//! The encoder is the one of the GPU driving the captured display: NVENC (through CUDA, see
//! [`super::cuda`]), or experimentally AMF (AMD) and Quick Sync (Intel), which read a D3D11 texture
//! of a video format. Each one lowers the format to what the GPU encodes ([`fallback`]).

use std::time::Duration;

use miroar_protocol::now_us;
use miroar_protocol::video::{
    BitDepth, Codec, EncoderInfo, EncoderKind, FormatLimit, Resolution, SourceColor, VideoFormat,
};

use super::capture::DesktopCapture;
use super::color::{Colorimetry, PlaneLayout};
use super::convert::{ColorPath, Converter};
use super::cuda::CudaInterop;
use super::d3d::{Gpu, Vendor};
use super::display::DisplayColor;
use super::nvenc::{Api, Encoder, Settings};
use super::side_scan::SideScanner;
use super::{amf, d3d, display, qsv};
use crate::fallback::{self, Sampling};
use crate::media::{EncodedFrame, MediaError, VideoStream};
use crate::recovery::Recovery;
use crate::side_bars::{ScanPace, SideScan};

/// Longest wait for a frame while the sides of the last one are being scanned.
const SCAN_POLL: Duration = Duration::from_millis(5);

/// Conversion of the captured desktop, then encoding of the result.
pub trait FrameEncoder: Send {
    fn converter(&mut self) -> &mut Converter;

    /// Encodes what the converter last wrote into `out`; returns `true` for a keyframe. `out` stays
    /// empty if the encoder holds the frame back. Without [`Self::can_invalidate_frames`], any
    /// recovery is a keyframe.
    fn encode(&mut self, recovery: Recovery, out: &mut Vec<u8>) -> Result<bool, MediaError>;

    fn can_invalidate_frames(&self) -> bool {
        false
    }

    /// Average QP of the last frame, when the encoder reports it.
    fn last_qp(&self) -> Option<u32>;
}

pub struct OpenedEncoder {
    pub encoder: Box<dyn FrameEncoder>,
    pub sampling: Sampling,
}

pub struct EncodeTarget<'a> {
    pub gpu: &'a Gpu,
    /// The desktop's size; `width` and `height` are the stream's, at most as large.
    pub source: (u32, u32),
    pub width: u32,
    pub height: u32,
    pub requested: &'a VideoFormat,
    display: DisplayColor,
    is_linear_input: bool,
}

impl EncodeTarget<'_> {
    pub fn requested_sampling(&self) -> Sampling {
        (self.requested.chroma, self.requested.bit_depth)
    }

    /// The samplings to try, best first.
    pub fn ladder(&self) -> Vec<Sampling> {
        let is_hdr_possible = self.requested.hdr && self.display.is_hdr && self.is_linear_input;
        fallback::ladder(self.requested_sampling(), is_hdr_possible)
    }

    pub fn hdr(&self, bit_depth: BitDepth) -> HdrOutput {
        hdr_output(self.requested, bit_depth, self.display.is_hdr, self.is_linear_input)
    }

    pub fn colorimetry(&self, bit_depth: BitDepth) -> Colorimetry {
        if self.hdr(bit_depth).is_hdr { Colorimetry::Hdr10 } else { Colorimetry::Sdr }
    }

    pub fn layout(&self, (chroma, bit_depth): Sampling) -> Result<PlaneLayout, MediaError> {
        PlaneLayout::new(self.width, self.height, chroma, bit_depth).map_err(MediaError::Encoder)
    }

    pub fn color_path(&self, bit_depth: BitDepth) -> ColorPath {
        ColorPath {
            is_linear_input: self.is_linear_input,
            output: self.colorimetry(bit_depth),
            sdr_white_nits: self.display.sdr_white_nits,
        }
    }
}

/// Field order is drop order: the encoder and its textures before the capture.
pub struct WindowsVideo {
    encoder: Box<dyn FrameEncoder>,
    capture: DesktopCapture,
    side_scanner: Option<SideScanner>,
    format: VideoFormat,
    buffer: Vec<u8>,
    has_image: bool,
    source_color: SourceColor,
    has_gpu_priority: bool,
    encoder_info: EncoderInfo,
    limits: Vec<FormatLimit>,
    display_id: String,
}

impl WindowsVideo {
    pub fn open(display: Option<&str>, fallback: u32, requested: &VideoFormat) -> Result<Self, MediaError> {
        let gpu = d3d::open(display, fallback)?;
        let kind = encoder_kind(&gpu)?;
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
        let target = EncodeTarget {
            gpu: &gpu,
            source,
            width,
            height,
            requested,
            display: display_color,
            is_linear_input: capture.is_linear(),
        };
        if kind.is_experimental() {
            log::warn!(
                "{} support is experimental: it was written without this hardware at hand, the host's logs help fix it",
                kind.name()
            );
        }
        let opened = match kind {
            EncoderKind::Amf => amf::open(&target)?,
            EncoderKind::Qsv => qsv::open(&target)?,
            EncoderKind::Nvenc | EncoderKind::TestPattern => open_nvenc(&target)?,
        };
        let (chroma, bit_depth) = opened.sampling;
        let hdr = target.hdr(bit_depth);
        let mut limits = fallback::encoder_limits(target.requested_sampling(), opened.sampling);
        limits.extend(hdr.limit);
        let format = VideoFormat {
            resolution: Resolution { width, height },
            codec: Codec::Hevc,
            chroma,
            bit_depth,
            hdr: hdr.is_hdr,
            ..*requested
        };
        log::info!("Video format: {format:?}, encoder {} on {:?}", kind.name(), gpu.name);
        let source_color = display_color.to_source(capture.is_linear());
        let side_scanner = SideScanner::new(&gpu, source, width, capture.is_linear())
            .inspect_err(|error| log::warn!("Cannot look for black side bars: {error}"))
            .ok();
        Ok(Self {
            encoder: opened.encoder,
            capture,
            side_scanner,
            format,
            buffer: Vec::new(),
            has_image: false,
            source_color,
            has_gpu_priority: gpu.has_priority,
            encoder_info: EncoderInfo { kind, gpu: gpu.name.clone() },
            limits,
            display_id: gpu.display_id,
        })
    }

    fn encode(&mut self, recovery: Recovery) -> Result<bool, MediaError> {
        let desktop = self.capture.desktop_view().expect("encoded only after a first frame").clone();
        self.encoder.converter().convert(&desktop, self.capture.pointer())?;
        self.encoder.encode(recovery, &mut self.buffer)
    }
}

fn encoder_kind(gpu: &Gpu) -> Result<EncoderKind, MediaError> {
    match gpu.vendor {
        Vendor::Nvidia => Ok(EncoderKind::Nvenc),
        Vendor::Amd => Ok(EncoderKind::Amf),
        Vendor::Intel => Ok(EncoderKind::Qsv),
        Vendor::Other(id) => Err(MediaError::Encoder(format!(
            "the display is connected to {:?} (vendor {id:#06x}), which has no supported hardware encoder",
            gpu.name
        ))),
    }
}

/// NVENC reads a CUDA copy of the planes texture: it refuses 10-bit 4:4:4 from a D3D11 texture.
/// Field order is drop order: the NVENC session before the CUDA buffer it registered, and CUDA
/// before the D3D11 texture it registered.
struct NvencEncoder {
    encoder: Encoder,
    cuda: CudaInterop,
    converter: Converter,
}

impl FrameEncoder for NvencEncoder {
    fn converter(&mut self) -> &mut Converter {
        &mut self.converter
    }

    fn encode(&mut self, recovery: Recovery, out: &mut Vec<u8>) -> Result<bool, MediaError> {
        self.cuda.copy_texture()?;
        self.encoder.encode(recovery, out)
    }

    fn can_invalidate_frames(&self) -> bool {
        self.encoder.can_invalidate_frames()
    }

    fn last_qp(&self) -> Option<u32> {
        Some(self.encoder.last_qp())
    }
}

fn open_nvenc(target: &EncodeTarget) -> Result<OpenedEncoder, MediaError> {
    let (width, height) = (target.width, target.height);
    let mut cuda = CudaInterop::new(&target.gpu.adapter)?;
    let mut encoder = Encoder::open(Api::load()?, cuda.context())?;
    let capabilities = encoder.capabilities()?;
    if !capabilities.fits(width, height) {
        return Err(MediaError::Encoder(format!(
            "{width}x{height} exceeds what NVENC can encode ({}x{})",
            capabilities.max_width, capabilities.max_height
        )));
    }
    let (chroma, bit_depth) = capabilities.clamp(target.requested.chroma, target.requested.bit_depth);
    let layout = target.layout((chroma, bit_depth))?;
    let color = target.color_path(bit_depth);
    let converter = Converter::new(&target.gpu.device, &target.gpu.context, target.source, layout, color)?;
    cuda.register(converter.texture(), layout)?;
    let settings = Settings {
        layout,
        colorimetry: color.output,
        fps: target.requested.fps,
        bitrate_kbps: target.requested.bitrate_kbps,
    };
    encoder.initialize(&settings, cuda.buffer(), cuda.pitch())?;
    Ok(OpenedEncoder { encoder: Box::new(NvencEncoder { encoder, cuda, converter }), sampling: (chroma, bit_depth) })
}

pub struct HdrOutput {
    pub is_hdr: bool,
    /// Why HDR was asked for but not kept, when the bit depth does not already say it.
    pub limit: Option<FormatLimit>,
}

/// HDR only makes sense if Windows composes the desktop in HDR, and requires 10-bit.
fn hdr_output(requested: &VideoFormat, bit_depth: BitDepth, is_hdr_display: bool, is_linear: bool) -> HdrOutput {
    let limit = if !requested.hdr {
        None
    } else if !is_hdr_display {
        Some(FormatLimit::HostDisplaySdr)
    } else if !is_linear {
        Some(FormatLimit::HdrCaptureUnavailable)
    } else {
        None
    };
    let is_hdr = requested.hdr && limit.is_none() && bit_depth == BitDepth::Ten;
    HdrOutput { is_hdr, limit }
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

    fn encoder(&self) -> Option<EncoderInfo> {
        Some(self.encoder_info.clone())
    }

    fn limits(&self) -> Vec<FormatLimit> {
        self.limits.clone()
    }

    fn can_invalidate_frames(&self) -> bool {
        self.encoder.can_invalidate_frames()
    }

    fn can_scan_sides(&self) -> bool {
        self.side_scanner.is_some()
    }

    fn scan_sides(&mut self, pace: ScanPace) -> Option<SideScan> {
        let scanner = self.side_scanner.as_mut()?;
        match scanner.take() {
            Ok(scan) => {
                if let Some(desktop) = self.capture.desktop_view() {
                    scanner.scan_if_due(desktop, pace);
                }
                scan
            }
            Err(error) => {
                log::warn!("Black side bars are no longer looked for: {error}");
                self.side_scanner = None;
                None
            }
        }
    }

    /// A recovery leaves right away, with the last desktop image if nothing changed.
    fn next_frame(&mut self, timeout: Duration, recovery: Recovery) -> Result<Option<EncodedFrame<'_>>, MediaError> {
        let is_scanning = self.side_scanner.as_ref().is_some_and(SideScanner::is_busy);
        let wait = match (recovery.is_needed() && self.has_image, is_scanning) {
            (true, _) => Duration::ZERO,
            (false, true) => timeout.min(SCAN_POLL),
            (false, false) => timeout,
        };
        let update = self.capture.acquire(wait)?;
        if let Some(scanner) = self.side_scanner.as_mut().filter(|_| update.image) {
            scanner.desktop_changed();
        }
        let capture_time_us = update.shown_at_us.unwrap_or_else(now_us);
        if update.shape {
            self.encoder.converter().set_cursor(self.capture.pointer().shape.as_ref())?;
        }
        self.has_image |= update.image;
        if !self.has_image || !(update.image || update.pointer || recovery.is_needed()) {
            return Ok(None);
        }
        let is_keyframe = self.encode(recovery)?;
        if self.buffer.is_empty() {
            return Ok(None);
        }
        let is_recovery =
            !is_keyframe && matches!(recovery, Recovery::Invalidate { .. }) && self.encoder.can_invalidate_frames();
        let qp = self.encoder.last_qp();
        Ok(Some(EncodedFrame { data: &self.buffer, is_keyframe, is_recovery, capture_time_us, qp }))
    }
}

/// The full pipeline on a real GPU: `cargo test -p miroar-server -- --ignored` on the host.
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
        assert!(video.limits().is_empty());
        let mut keyframes = 0;
        for index in 0..60 {
            let recovery = if index % 20 == 0 { Recovery::Keyframe } else { Recovery::None };
            let Some(frame) = video.next_frame(Duration::from_millis(100), recovery).expect("frame") else {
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

#[cfg(test)]
mod hdr_tests {
    use super::*;

    fn hdr_request() -> VideoFormat {
        VideoFormat { hdr: true, ..VideoFormat::default() }
    }

    #[test]
    fn hdr_needs_an_hdr_display() {
        let hdr = hdr_output(&hdr_request(), BitDepth::Ten, false, false);
        assert!(!hdr.is_hdr);
        assert_eq!(hdr.limit, Some(FormatLimit::HostDisplaySdr));
    }

    #[test]
    fn eight_bits_turn_hdr_off_without_a_second_reason() {
        let hdr = hdr_output(&hdr_request(), BitDepth::Eight, true, true);
        assert!(!hdr.is_hdr);
        assert_eq!(hdr.limit, None);
        assert!(hdr_output(&hdr_request(), BitDepth::Ten, true, true).is_hdr);
    }
}
