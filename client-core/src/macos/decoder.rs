//! Décodage HEVC par VideoToolbox, sur le décodeur matériel du Mac.
//!
//! NVENC envoie de l'Annex B ; VideoToolbox veut une description de format bâtie sur les VPS,
//! SPS et PPS, puis des unités à longueurs préfixées. La session est recréée quand les jeux de
//! paramètres changent (nouvelle résolution) ou quand le système l'invalide (veille, changement
//! de GPU). Les images décodées restent en mémoire vidéo (IOSurface) et partent vers le rendu.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use miroar_protocol::fec::CompleteFrame;
use miroar_protocol::now_us;
use miroar_protocol::video::{BitDepth, ChromaSampling, VideoFormat};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{
    CMBlockBuffer, CMFormatDescription, CMSampleBuffer, CMTime, CMVideoFormatDescriptionCreateFromHEVCParameterSets,
    kCMBlockBufferAssureMemoryNowFlag,
};
use objc2_core_video::{
    CVImageBuffer, kCVPixelBufferIOSurfacePropertiesKey, kCVPixelBufferMetalCompatibilityKey,
    kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange, kCVPixelFormatType_444YpCbCr8BiPlanarVideoRange,
    kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange,
};
use objc2_video_toolbox::{
    VTDecodeFrameFlags, VTDecodeInfoFlags, VTDecompressionOutputCallbackRecord, VTDecompressionSession,
    VTSessionSetProperty, kVTDecompressionPropertyKey_RealTime, kVTInvalidSessionErr, kVTVideoDecoderBadDataErr,
    kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder,
};

use super::frame::{DecodedFrame, FrameSlot};
use crate::annexb::{self, LENGTH_PREFIX, ParameterSets};
use crate::platform::OutputError;

/// Partagé avec la fonction de rappel de VideoToolbox, qui tourne sur un thread du système.
struct Shared {
    slot: Arc<FrameSlot>,
    decode_us: AtomicU64,
    decoded: AtomicU64,
    has_failed: AtomicBool,
}

pub struct Decoder {
    shared: Arc<Shared>,
    pixel_format: u32,
    active: Option<ActiveSession>,
    parameter_sets: Option<ParameterSets>,
    sample: Vec<u8>,
}

impl Decoder {
    pub fn new(format: &VideoFormat, slot: Arc<FrameSlot>) -> Self {
        let shared = Arc::new(Shared {
            slot,
            decode_us: AtomicU64::new(0),
            decoded: AtomicU64::new(0),
            has_failed: AtomicBool::new(false),
        });
        Self {
            shared,
            pixel_format: output_pixel_format(format),
            active: None,
            parameter_sets: None,
            sample: Vec::with_capacity(1 << 20),
        }
    }

    pub fn decode(&mut self, frame: &CompleteFrame) -> Result<(), OutputError> {
        if self.shared.has_failed.swap(false, Ordering::AcqRel) && !frame.is_keyframe {
            return Err(OutputError::NeedKeyframe);
        }
        if frame.is_keyframe {
            self.update_session(&frame.data)?;
        }
        let Some(active) = &self.active else {
            return Err(OutputError::NeedKeyframe);
        };
        annexb::to_length_prefixed(&frame.data, &mut self.sample);
        if self.sample.is_empty() {
            return Ok(());
        }
        let sample = sample_buffer(&self.sample, &active.format)?;
        match active.decode(&sample) {
            0 => Ok(()),
            status if status == kVTInvalidSessionErr => {
                log::warn!("VideoToolbox session invalidated by the system, recreating it");
                self.active = None;
                Err(OutputError::NeedKeyframe)
            }
            status if status == kVTVideoDecoderBadDataErr => Err(OutputError::NeedKeyframe),
            status => Err(OutputError::Failed(format!("VideoToolbox: error {status}"))),
        }
    }

    /// Images décodées depuis le dernier appel, et durée moyenne entre l'envoi au décodeur et leur sortie.
    pub fn take_counts(&self) -> (u64, Option<f64>) {
        let count = self.shared.decoded.swap(0, Ordering::AcqRel);
        let total = self.shared.decode_us.swap(0, Ordering::AcqRel);
        (count, (count > 0).then(|| total as f64 / count as f64 / 1000.0))
    }

    fn update_session(&mut self, data: &[u8]) -> Result<(), OutputError> {
        let Some(sets) = ParameterSets::find(data) else {
            return Ok(());
        };
        if self.active.is_some() && self.parameter_sets.as_ref() == Some(&sets) {
            return Ok(());
        }
        self.active = None;
        let format = format_description(&sets)?;
        let active = ActiveSession::new(format.clone(), self.pixel_format, &self.shared)
            .or_else(|status| {
                log::warn!(
                    "Output format {:?} refused ({status}), using the decoder's native format",
                    self.pixel_format
                );
                ActiveSession::new(format, 0, &self.shared)
            })
            .map_err(|status| OutputError::Failed(format!("VideoToolbox refused this stream: error {status}")))?;
        self.active = Some(active);
        self.parameter_sets = Some(sets);
        Ok(())
    }
}

struct ActiveSession {
    session: CFRetained<VTDecompressionSession>,
    format: CFRetained<CMFormatDescription>,
    /// `Arc<Shared>` confié à VideoToolbox, repris après l'invalidation de la session.
    refcon: *const Shared,
}

// SAFETY: une session VideoToolbox et sa description de format s'utilisent depuis n'importe quel
// thread ; `Decoder` n'y accède que par `&mut`, donc depuis un seul thread à la fois.
unsafe impl Send for ActiveSession {}

impl ActiveSession {
    /// `pixel_format` à 0 : le format natif du décodeur.
    fn new(format: CFRetained<CMFormatDescription>, pixel_format: u32, shared: &Arc<Shared>) -> Result<Self, i32> {
        let refcon = Arc::into_raw(shared.clone());
        let record = VTDecompressionOutputCallbackRecord {
            decompressionOutputCallback: Some(on_decoded),
            decompressionOutputRefCon: refcon.cast_mut().cast(),
        };
        let mut session: *mut VTDecompressionSession = ptr::null_mut();
        // SAFETY: les dictionnaires et la description vivent pendant l'appel ; `refcon` reste valide
        // jusqu'à `Drop`, après l'invalidation de la session.
        let status = unsafe {
            VTDecompressionSession::create(
                None,
                &format,
                Some(decoder_specification().as_opaque()),
                Some(image_attributes(pixel_format).as_opaque()),
                &record,
                NonNull::from(&mut session),
            )
        };
        let Some(session) = NonNull::new(session).filter(|_| status == 0) else {
            // SAFETY: la session n'a pas été créée, VideoToolbox ne garde pas `refcon`.
            drop(unsafe { Arc::from_raw(refcon) });
            return Err(status);
        };
        // SAFETY: `create` rend une session à libérer par l'appelant.
        let session = unsafe { CFRetained::from_raw(session) };
        set_real_time(&session);
        Ok(Self { session, format, refcon })
    }

    fn decode(&self, sample: &CMSampleBuffer) -> i32 {
        let mut info = VTDecodeInfoFlags(0);
        let submitted = now_us() as usize as *mut c_void;
        // SAFETY: `sample` est un tampon prêt, retenu par VideoToolbox jusqu'à la sortie de l'image ;
        // le décodage asynchrone rend la main aussitôt, sans retenir la réception des paquets.
        unsafe {
            self.session.decode_frame(
                sample,
                VTDecodeFrameFlags::Frame_EnableAsynchronousDecompression,
                submitted,
                &mut info,
            )
        }
    }
}

impl Drop for ActiveSession {
    fn drop(&mut self) {
        // SAFETY: après l'attente et l'invalidation, VideoToolbox n'appelle plus `on_decoded`,
        // la référence confiée peut être rendue.
        unsafe {
            self.session.wait_for_asynchronous_frames();
            self.session.invalidate();
            drop(Arc::from_raw(self.refcon));
        }
    }
}

/// Appelée par VideoToolbox pour chaque image décodée (ou perdue).
unsafe extern "C-unwind" fn on_decoded(
    refcon: *mut c_void,
    submitted: *mut c_void,
    status: i32,
    flags: VTDecodeInfoFlags,
    image: *mut CVImageBuffer,
    _presentation: CMTime,
    _duration: CMTime,
) {
    // SAFETY: `refcon` est l'`Arc<Shared>` gardé par `ActiveSession` tant que la session vit.
    let shared = unsafe { &*refcon.cast::<Shared>() };
    let elapsed = now_us().saturating_sub(submitted as usize as u64);
    let is_dropped = flags.0 & VTDecodeInfoFlags::FrameDropped.0 != 0;
    match NonNull::new(image) {
        Some(image) if status == 0 && !is_dropped => {
            shared.decode_us.fetch_add(elapsed, Ordering::Relaxed);
            shared.decoded.fetch_add(1, Ordering::Relaxed);
            // SAFETY: l'image n'est prêtée que pendant l'appel ; la retenir la garde pour le rendu.
            let image = unsafe { CFRetained::retain(image) };
            shared.slot.put(DecodedFrame::new(image));
        }
        _ => shared.has_failed.store(true, Ordering::Release),
    }
}

/// Le format de sortie qui évite une conversion : celui que produit le décodeur pour ce flux.
/// NVENC encode en plage limitée (« vidéo »).
fn output_pixel_format(format: &VideoFormat) -> u32 {
    match (format.chroma, format.bit_depth) {
        (ChromaSampling::Yuv444, BitDepth::Ten) => kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange,
        (ChromaSampling::Yuv444, BitDepth::Eight) => kCVPixelFormatType_444YpCbCr8BiPlanarVideoRange,
        (ChromaSampling::Yuv420, BitDepth::Ten) => kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
        (ChromaSampling::Yuv420, BitDepth::Eight) => kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
    }
}

fn format_description(sets: &ParameterSets) -> Result<CFRetained<CMFormatDescription>, OutputError> {
    let slices = sets.as_slices();
    let pointers = slices.map(|set| NonNull::from(set).cast::<u8>());
    let sizes = slices.map(<[u8]>::len);
    let mut description: *const CMFormatDescription = ptr::null();
    // SAFETY: trois pointeurs et trois tailles valides pendant l'appel ; CoreMedia copie les données.
    let status = unsafe {
        CMVideoFormatDescriptionCreateFromHEVCParameterSets(
            None,
            pointers.len(),
            NonNull::from(&pointers).cast(),
            NonNull::from(&sizes).cast(),
            LENGTH_PREFIX as i32,
            None,
            NonNull::from(&mut description),
        )
    };
    match NonNull::new(description.cast_mut()) {
        // SAFETY: la fonction rend une description à libérer par l'appelant.
        Some(description) if status == 0 => Ok(unsafe { CFRetained::from_raw(description) }),
        _ => Err(OutputError::Failed(format!("HEVC parameter sets refused: error {status}"))),
    }
}

/// Copie l'image dans un bloc CoreMedia : VideoToolbox peut le garder après `decode_frame`.
fn sample_buffer(data: &[u8], format: &CMFormatDescription) -> Result<CFRetained<CMSampleBuffer>, OutputError> {
    let failed = |what: &str, status: i32| OutputError::Failed(format!("{what}: error {status}"));
    let mut block: *mut CMBlockBuffer = ptr::null_mut();
    // SAFETY: sans bloc fourni, CoreMedia alloue `data.len()` octets et écrit le pointeur de sortie.
    let status = unsafe {
        CMBlockBuffer::create_with_memory_block(
            None,
            ptr::null_mut(),
            data.len(),
            None,
            ptr::null(),
            0,
            data.len(),
            kCMBlockBufferAssureMemoryNowFlag,
            NonNull::from(&mut block),
        )
    };
    let block = NonNull::new(block).filter(|_| status == 0).ok_or_else(|| failed("CoreMedia block", status))?;
    // SAFETY: bloc créé ci-dessus, à libérer par l'appelant.
    let block = unsafe { CFRetained::from_raw(block) };
    // SAFETY: le bloc fait exactement `data.len()` octets.
    let status = unsafe { CMBlockBuffer::replace_data_bytes(NonNull::from(data).cast(), &block, 0, data.len()) };
    if status != 0 {
        return Err(failed("copy into CoreMedia block", status));
    }
    let sizes = [data.len()];
    let mut sample: *mut CMSampleBuffer = ptr::null_mut();
    // SAFETY: un échantillon sans horodatage, une taille ; le tampon retient le bloc et le format.
    let status = unsafe {
        CMSampleBuffer::create_ready(
            None,
            Some(&block),
            Some(format),
            1,
            0,
            ptr::null(),
            1,
            sizes.as_ptr(),
            NonNull::from(&mut sample),
        )
    };
    let sample = NonNull::new(sample).filter(|_| status == 0).ok_or_else(|| failed("CoreMedia sample", status))?;
    // SAFETY: échantillon créé ci-dessus, à libérer par l'appelant.
    Ok(unsafe { CFRetained::from_raw(sample) })
}

fn decoder_specification() -> CFRetained<CFDictionary<CFString, CFType>> {
    // SAFETY: constante de VideoToolbox, valide pendant toute l'exécution.
    let key = unsafe { kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder };
    CFDictionary::from_slices(&[key], &[CFBoolean::new(true) as &CFType])
}

/// Images compatibles Metal, en IOSurface : le rendu les lit sans copie.
fn image_attributes(pixel_format: u32) -> CFRetained<CFDictionary<CFString, CFType>> {
    let surface = CFDictionary::<CFString, CFType>::empty();
    let pixel_format = CFNumber::new_i32(pixel_format as i32);
    // SAFETY: constantes de CoreVideo, valides pendant toute l'exécution.
    let (format_key, metal_key, surface_key) = unsafe {
        (kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferIOSurfacePropertiesKey)
    };
    let mut keys = vec![metal_key, surface_key];
    let mut values: Vec<&CFType> = vec![CFBoolean::new(true), &surface];
    if pixel_format.as_i32() != Some(0) {
        keys.push(format_key);
        values.push(&pixel_format);
    }
    CFDictionary::from_slices(&keys, &values)
}

fn set_real_time(session: &VTDecompressionSession) {
    // SAFETY: propriété booléenne documentée des sessions de décompression.
    let status =
        unsafe { VTSessionSetProperty(session, kVTDecompressionPropertyKey_RealTime, Some(CFBoolean::new(true))) };
    if status != 0 {
        log::debug!("Decoder real-time priority refused: error {status}");
    }
}
