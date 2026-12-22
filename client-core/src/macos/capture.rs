//! Capture boxes on macOS, through AVFoundation: the devices and modes the system lists, and one of
//! them shown in the stream window. Its pictures go from the system's memory to the renderer without
//! a copy; its sound, a separate device for the system, goes to the same output as a host's.
//!
//! macOS asks the user before an app reads any video or sound input: `NSCameraUsageDescription` and
//! `NSMicrophoneUsageDescription`, in the app's Info.plist, are required, or the system kills the app.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::CStr;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::{DispatchQoS, DispatchQueue, DispatchQueueAttr, DispatchRetained, GlobalQueueIdentifier};
use miroar_protocol::audio::AudioFormat;
use miroar_protocol::now_us;
use miroar_protocol::video::Resolution;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, Bool, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureAudioDataOutput, AVCaptureAudioDataOutputSampleBufferDelegate, AVCaptureConnection,
    AVCaptureDevice, AVCaptureDeviceDiscoverySession, AVCaptureDeviceFormat, AVCaptureDeviceInput,
    AVCaptureDevicePosition, AVCaptureDeviceType, AVCaptureDeviceWasConnectedNotification,
    AVCaptureDeviceWasDisconnectedNotification, AVCaptureOutput, AVCaptureSession, AVCaptureSessionErrorKey,
    AVCaptureSessionRuntimeErrorNotification, AVCaptureVideoDataOutput, AVCaptureVideoDataOutputSampleBufferDelegate,
    AVFrameRateRange, AVMediaType, AVMediaTypeAudio, AVMediaTypeVideo,
};
use objc2_avf_audio::{
    AVFormatIDKey, AVLinearPCMBitDepthKey, AVLinearPCMIsBigEndianKey, AVLinearPCMIsFloatKey,
    AVLinearPCMIsNonInterleaved, AVNumberOfChannelsKey, AVSampleRateKey,
};
use objc2_core_foundation::CFString;
use objc2_core_media::{CMClock, CMSampleBuffer, CMTime, CMVideoFormatDescriptionGetDimensions};
use objc2_core_video::{
    CVImageBuffer, kCVImageBufferYCbCrMatrix_ITU_R_601_4, kCVImageBufferYCbCrMatrix_ITU_R_709_2,
    kCVImageBufferYCbCrMatrix_ITU_R_2020, kCVImageBufferYCbCrMatrixKey, kCVPixelBufferIOSurfacePropertiesKey,
    kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferPixelFormatTypeKey,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSNotification, NSNotificationCenter, NSNotificationName, NSNumber, NSObject, NSString,
};

use super::audio;
use super::display::Display;
use super::frame::{DecodedFrame, FrameSlot, Matrix};
use super::main_thread::OnMain;
use super::render::{Device, Output};
use super::window::StreamWindow;
use crate::capture::{self, CaptureDevice, NativeFormat, PixelCode, SoundInput};
use crate::capture_session::{CaptureCounts, CaptureError, CaptureOutput, CaptureRequest, CaptureSound};
use crate::platform::{AudioOutput, ConnectStep, FrameTimes};
use crate::stats::{StreamFormat, StreamStats};

const PCM: u32 = u32::from_be_bytes(*b"lpcm");
/// The user may take their time to answer the system's question.
const ACCESS_WAIT: Duration = Duration::from_secs(120);
const ACCESS_POLL: Duration = Duration::from_millis(200);

pub fn devices() -> Vec<CaptureDevice> {
    autoreleasepool(|_| {
        external_devices()
            .iter()
            .map(|device| {
                let formats: Vec<NativeFormat> = formats_of(device).into_iter().map(|format| format.native).collect();
                log_formats(device, &formats);
                CaptureDevice {
                    id: id_of(device),
                    name: name_of(device),
                    model: model_of(device),
                    modes: capture::modes(&formats),
                }
            })
            .filter(|device| !device.modes.is_empty())
            .collect()
    })
}

pub fn watch_devices(on_change: Arc<dyn Fn() + Send + Sync>) {
    // SAFETY: AVFoundation constants, valid for the whole run.
    let names = unsafe { [AVCaptureDeviceWasConnectedNotification, AVCaptureDeviceWasDisconnectedNotification] };
    for name in names {
        let on_change = on_change.clone();
        // Never removed: the app watches until it quits.
        observe(name, None, move |_| on_change());
    }
}

type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;

fn observe(
    name: &NSNotificationName,
    object: Option<&AnyObject>,
    handler: impl Fn(&NSNotification) + 'static,
) -> Observer {
    let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
        // SAFETY: the notification center passes a valid notification for the length of the call.
        handler(unsafe { notification.as_ref() });
    });
    // SAFETY: the block is retained by the center; `object` is of the class that posts `name`.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(name),
            object,
            None,
            &block,
        )
    }
}

/// Every format of a box, once per run: which pixels macOS offers for it.
fn log_formats(device: &AVCaptureDevice, formats: &[NativeFormat]) {
    static LOGGED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    let mut logged = LOGGED.lock().unwrap_or_else(|e| e.into_inner());
    if !logged.get_or_insert_default().insert(id_of(device)) {
        return;
    }
    log::info!("Capture device {:?} ({:?}) announces {} formats", name_of(device), model_of(device), formats.len());
    for NativeFormat { pixels, resolution, fps } in formats {
        log::info!("  {} x {} at {fps:.2} fps in {pixels}", resolution.width, resolution.height);
    }
}

fn id_of(device: &AVCaptureDevice) -> String {
    // SAFETY: a constant property of the device.
    unsafe { device.uniqueID() }.to_string()
}

fn name_of(device: &AVCaptureDevice) -> String {
    // SAFETY: a constant property of the device.
    unsafe { device.localizedName() }.to_string()
}

fn model_of(device: &AVCaptureDevice) -> String {
    // SAFETY: a constant property of the device.
    unsafe { device.modelID() }.to_string()
}

fn external_devices() -> Vec<Retained<AVCaptureDevice>> {
    // SAFETY: an AVFoundation constant, valid for the whole run.
    let media = unsafe { AVMediaTypeVideo };
    let external =
        device_type(c"AVCaptureDeviceTypeExternal").or_else(|| device_type(c"AVCaptureDeviceTypeExternalUnknown"));
    let mut devices = discover(external.as_slice(), media);
    // SAFETY: a constant property of the device.
    devices.retain(|device| !unsafe { device.isContinuityCamera() });
    devices
}

fn sound_devices() -> Vec<Retained<AVCaptureDevice>> {
    // SAFETY: an AVFoundation constant, valid for the whole run.
    let media = unsafe { AVMediaTypeAudio };
    if let Some(microphone) = device_type(c"AVCaptureDeviceTypeMicrophone") {
        return discover(&[microphone], media);
    }
    let older = [c"AVCaptureDeviceTypeBuiltInMicrophone", c"AVCaptureDeviceTypeExternalUnknown"];
    discover(&older.into_iter().filter_map(device_type).collect::<Vec<_>>(), media)
}

/// Device types changed with macOS 14, so they are looked up at run time: linked, the new ones would
/// stop the app from starting on macOS 13.
fn device_type(symbol: &CStr) -> Option<&'static AVCaptureDeviceType> {
    // SAFETY: looks a symbol up among the frameworks already loaded.
    let address = unsafe { libc::dlsym(libc::RTLD_DEFAULT, symbol.as_ptr()) };
    // SAFETY: if it exists, the symbol is a constant `NSString *` valid for the whole run.
    unsafe { address.cast::<Option<&'static AVCaptureDeviceType>>().as_ref() }.copied().flatten()
}

fn discover(types: &[&AVCaptureDeviceType], media: Option<&AVMediaType>) -> Vec<Retained<AVCaptureDevice>> {
    // SAFETY: device types and media type of AVFoundation; no position for external devices.
    let devices = unsafe {
        AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
            &NSArray::from_slice(types),
            media,
            AVCaptureDevicePosition::Unspecified,
        )
        .devices()
    };
    devices.to_vec()
}

/// A format of the device at one rate, with what selects it.
struct DeviceFormat {
    native: NativeFormat,
    format: Retained<AVCaptureDeviceFormat>,
    frame_duration: CMTime,
}

fn formats_of(device: &AVCaptureDevice) -> Vec<DeviceFormat> {
    // SAFETY: a list the device returns as a copy.
    let formats = unsafe { device.formats() };
    formats.iter().flat_map(|format| rates_of(&format)).collect()
}

fn rates_of(format: &Retained<AVCaptureDeviceFormat>) -> Vec<DeviceFormat> {
    // SAFETY: constant properties of the format; a video device's formats are video ones.
    let (description, ranges) = unsafe { (format.formatDescription(), format.videoSupportedFrameRateRanges()) };
    // SAFETY: a valid video format description.
    let (dimensions, pixels) =
        unsafe { (CMVideoFormatDescriptionGetDimensions(&description), description.media_sub_type()) };
    let size = |value: i32| u32::try_from(value).unwrap_or(0);
    let resolution = Resolution { width: size(dimensions.width), height: size(dimensions.height) };
    ranges
        .iter()
        .flat_map(|range| {
            // SAFETY: constant properties of the range.
            let (min, max) = unsafe { (range.minFrameRate(), range.maxFrameRate()) };
            capture::rates(min, max).into_iter().map(move |fps| (fps, frame_duration(&range, fps, max)))
        })
        .map(|(fps, frame_duration)| DeviceFormat {
            native: NativeFormat { pixels: PixelCode(pixels), resolution, fps },
            format: format.clone(),
            frame_duration,
        })
        .collect()
}

/// The range's own duration at its fastest: a computed one could fall just outside, which AVFoundation
/// answers with an exception.
fn frame_duration(range: &AVFrameRateRange, fps: f64, max: f64) -> CMTime {
    if fps >= max {
        // SAFETY: a constant property of the range.
        unsafe { range.minFrameDuration() }
    } else {
        // SAFETY: a plain computation.
        unsafe { CMTime::new(1, fps.round() as i32) }
    }
}

/// Asks the user the first time, and waits for the answer.
fn has_access(media: Option<&'static AVMediaType>, is_closed: &AtomicBool) -> Result<bool, CaptureError> {
    let Some(media) = media else {
        return Ok(false);
    };
    // SAFETY: a system query on a valid media type.
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(media) };
    if status != AVAuthorizationStatus::NotDetermined {
        return Ok(status == AVAuthorizationStatus::Authorized);
    }
    let (sender, answer) = mpsc::channel();
    let block = RcBlock::new(move |is_granted: Bool| {
        let _ = sender.send(is_granted.as_bool());
    });
    // SAFETY: the system retains the block and calls it once.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(media, &block) };
    let start = Instant::now();
    loop {
        match answer.recv_timeout(ACCESS_POLL) {
            Ok(is_granted) => return Ok(is_granted),
            Err(RecvTimeoutError::Timeout) if is_closed.load(Ordering::Acquire) => return Err(CaptureError::Cancelled),
            Err(RecvTimeoutError::Timeout) if start.elapsed() < ACCESS_WAIT => {}
            Err(_) => return Ok(false),
        }
    }
}

/// Filled by the video delegate, read by the statistics.
struct Pictures {
    slot: Arc<FrameSlot>,
    /// The clock that times the pictures, known once the session runs.
    clock: OnceLock<Clock>,
    received: AtomicU64,
    dropped: AtomicU64,
    delivery_us: AtomicU64,
}

struct Clock(Retained<CMClock>);

// SAFETY: a CoreMedia clock can be read from any thread.
unsafe impl Send for Clock {}
// SAFETY: same reason.
unsafe impl Sync for Clock {}

impl Clock {
    /// Time elapsed since `time`, given by this clock.
    fn age_us(&self, time: CMTime) -> u64 {
        // SAFETY: plain computations on the clock's current time.
        let seconds = unsafe { self.0.time().subtract(time).seconds() };
        // An invalid time gives NaN, which becomes 0.
        (seconds * 1_000_000.0) as u64
    }
}

impl Pictures {
    fn receive(&self, sample: &CMSampleBuffer) {
        // SAFETY: a valid sample buffer, lent for the length of the call.
        let (image, time) = unsafe { (sample.image_buffer(), sample.presentation_time_stamp()) };
        let Some(image) = image else {
            return;
        };
        let received_us = now_us();
        let age_us = self.clock.get().map(|clock| clock.age_us(time));
        self.received.fetch_add(1, Ordering::Relaxed);
        self.delivery_us.fetch_add(age_us.unwrap_or(0), Ordering::Relaxed);
        let times = FrameTimes { host_shown_us: age_us.map(|age| received_us.saturating_sub(age)), received_us };
        let matrix = matrix_of(&image);
        self.slot.put(DecodedFrame::new(image, times, received_us).with_matrix(matrix));
    }
}

fn matrix_of(image: &CVImageBuffer) -> Option<Matrix> {
    // SAFETY: a CoreVideo key on a valid buffer; the mode is not asked for.
    let matrix = unsafe { image.attachment(kCVImageBufferYCbCrMatrixKey, ptr::null_mut()) }?;
    let matrix = matrix.downcast_ref::<CFString>()?;
    // SAFETY: CoreVideo constants, valid for the whole run.
    let known = unsafe {
        [
            (kCVImageBufferYCbCrMatrix_ITU_R_709_2, Matrix::Bt709),
            (kCVImageBufferYCbCrMatrix_ITU_R_601_4, Matrix::Bt601),
            (kCVImageBufferYCbCrMatrix_ITU_R_2020, Matrix::Bt2020),
        ]
    };
    known.into_iter().find(|(name, _)| *name == matrix).map(|(_, matrix)| matrix)
}

struct PictureIvars {
    pictures: Arc<Pictures>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "MiroarCapturePictures"]
    #[ivars = PictureIvars]
    struct PictureDelegate;

    unsafe impl NSObjectProtocol for PictureDelegate {}

    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for PictureDelegate {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn received(&self, _output: &AVCaptureOutput, sample: &CMSampleBuffer, _connection: &AVCaptureConnection) {
            self.ivars().pictures.receive(sample);
        }

        #[unsafe(method(captureOutput:didDropSampleBuffer:fromConnection:))]
        fn dropped(&self, _output: &AVCaptureOutput, _sample: &CMSampleBuffer, _connection: &AVCaptureConnection) {
            self.ivars().pictures.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
);

impl PictureDelegate {
    fn new(pictures: Arc<Pictures>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(PictureIvars { pictures });
        // SAFETY: NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }
}

/// The box's sound on its way to the client's output.
struct Sound {
    output: Mutex<Box<dyn AudioOutput>>,
    has_started: AtomicBool,
}

struct SoundIvars {
    sound: Arc<Sound>,
    /// Reused from one block to the next; only read on the delegate's serial queue.
    samples: RefCell<Vec<i16>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "MiroarCaptureSound"]
    #[ivars = SoundIvars]
    struct SoundDelegate;

    unsafe impl NSObjectProtocol for SoundDelegate {}

    unsafe impl AVCaptureAudioDataOutputSampleBufferDelegate for SoundDelegate {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn received(&self, _output: &AVCaptureOutput, sample: &CMSampleBuffer, _connection: &AVCaptureConnection) {
            let ivars = self.ivars();
            let mut samples = ivars.samples.borrow_mut();
            if read_samples(sample, &mut samples) {
                ivars.sound.output.lock().unwrap_or_else(|e| e.into_inner()).push(&samples, 0, 0);
                ivars.sound.has_started.store(true, Ordering::Release);
            }
        }
    }
);

impl SoundDelegate {
    fn new(sound: Arc<Sound>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(SoundIvars { sound, samples: RefCell::default() });
        // SAFETY: NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }
}

/// `false`: the buffer holds no sound.
fn read_samples(sample: &CMSampleBuffer, samples: &mut Vec<i16>) -> bool {
    // SAFETY: a valid sample buffer, lent for the length of the call.
    let Some(block) = (unsafe { sample.data_buffer() }) else {
        return false;
    };
    // SAFETY: a valid block buffer.
    let bytes = unsafe { block.data_length() };
    samples.resize(bytes / size_of::<i16>(), 0);
    let Some(destination) = NonNull::new(samples.as_mut_ptr()).filter(|_| !samples.is_empty()) else {
        return false;
    };
    // SAFETY: `samples` holds the bytes asked for, and any bytes make valid `i16`.
    unsafe { block.copy_data_bytes(0, samples.len() * size_of::<i16>(), destination.cast()) == 0 }
}

pub struct MacCapture {
    running: Running,
    display: Display,
    pictures: Arc<Pictures>,
    sound: Result<Arc<Sound>, CaptureSound>,
}

/// The AVFoundation session, stopped once dropped.
struct Running {
    session: Retained<AVCaptureSession>,
    device: Retained<AVCaptureDevice>,
    has_failed: Arc<AtomicBool>,
    error_observer: Observer,
    /// The outputs only hold them weakly.
    _pictures: Retained<PictureDelegate>,
    _sound: Option<Retained<SoundDelegate>>,
}

// SAFETY: AVCaptureSession and AVCaptureDevice are made to be used off the main thread; the object
// has one owner at a time, and the delegates are only called by their queue.
unsafe impl Send for Running {}

impl Drop for Running {
    fn drop(&mut self) {
        // SAFETY: the observer comes from this same center; `stopRunning` waits for the session to stop.
        unsafe {
            NSNotificationCenter::defaultCenter().removeObserver(self.error_observer.as_ref());
            self.session.stopRunning();
        }
    }
}

impl MacCapture {
    /// Shows the box in `window`, opened by [`MacView`](super::view::MacView). Blocks while the
    /// system asks for access and opens the box: never on the main thread.
    pub fn open(
        window: Arc<OnMain<StreamWindow>>,
        device: &Device,
        request: &CaptureRequest,
        is_closed: Arc<AtomicBool>,
        on_step: &dyn Fn(ConnectStep),
    ) -> Result<Self, CaptureError> {
        let source = external_devices()
            .into_iter()
            .find(|source| id_of(source) == request.device)
            .ok_or(CaptureError::Missing)?;
        on_step(ConnectStep::Pairing);
        // SAFETY: AVFoundation constants, valid for the whole run.
        let (video, audio) = unsafe { (AVMediaTypeVideo, AVMediaTypeAudio) };
        if !has_access(video, &is_closed)? {
            return Err(CaptureError::Denied);
        }
        let input = if !request.audio {
            Err(CaptureSound::Off)
        } else if !has_access(audio, &is_closed)? {
            Err(CaptureSound::Denied)
        } else {
            sound_input_of(&source).ok_or(CaptureSound::Missing)
        };
        on_step(ConnectStep::Video);
        let format = select_format(&source, request)?;
        let Resolution { width, height } = request.mode.resolution;
        let output = Output { width, height, is_hdr: false, is_ten_bit: false, peak_nits: 0.0 };
        let stream = StreamFormat::Capture { mode: request.mode, pixels: format.native.pixels };
        let mut display = Display::open(window, device, output, stream, is_closed)?;
        let pictures = Arc::new(Pictures {
            slot: display.slot(),
            clock: OnceLock::new(),
            received: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            delivery_us: AtomicU64::new(0),
        });
        let (running, sound) = start(source, &format, &pictures, input)?;
        if sound.is_err() {
            display.audio_started();
        }
        Ok(Self { running, display, pictures, sound })
    }
}

fn select_format(source: &AVCaptureDevice, request: &CaptureRequest) -> Result<DeviceFormat, CaptureError> {
    let mut formats = formats_of(source);
    let natives: Vec<NativeFormat> = formats.iter().map(|format| format.native).collect();
    let index = capture::format_for(&natives, &request.mode)
        .ok_or_else(|| CaptureError::Refused(format!("no format for {:?}", request.mode)))?;
    Ok(formats.swap_remove(index))
}

/// The sound device that goes with the box.
fn sound_input_of(source: &AVCaptureDevice) -> Option<Retained<AVCaptureDevice>> {
    let inputs = sound_devices();
    // SAFETY: a list the device returns as a copy.
    let linked: Vec<String> = unsafe { source.linkedDevices() }.iter().map(|device| id_of(&device)).collect();
    let known: Vec<SoundInput> =
        inputs.iter().map(|input| SoundInput { name: name_of(input), model: model_of(input) }).collect();
    let index = inputs
        .iter()
        .position(|input| linked.contains(&id_of(input)))
        .or_else(|| capture::sound_of(&name_of(source), &model_of(source), &known));
    match index {
        Some(index) => log::info!("Sound of the capture box: {:?}", known[index]),
        None => log::warn!("No sound input matches the capture box {:?} among {known:?}", model_of(source)),
    }
    index.map(|index| inputs[index].clone())
}

type OpenedSound = Result<Arc<Sound>, CaptureSound>;

fn start(
    source: Retained<AVCaptureDevice>,
    format: &DeviceFormat,
    pictures: &Arc<Pictures>,
    sound_input: Result<Retained<AVCaptureDevice>, CaptureSound>,
) -> Result<(Running, OpenedSound), CaptureError> {
    // SAFETY: a new session, only used from this thread until it is returned.
    let session = unsafe { AVCaptureSession::new() };
    // SAFETY: closed by `commitConfiguration` below, whatever the inputs and outputs did.
    unsafe { session.beginConfiguration() };
    let added = add_pictures(&session, &source, format.native.pixels, pictures);
    let sound = sound_input.and_then(|input| add_sound(&session, &input));
    // SAFETY: follows `beginConfiguration`.
    unsafe { session.commitConfiguration() };
    let picture_delegate = added?;
    let has_failed = Arc::new(AtomicBool::new(false));
    let error_observer = observe_errors(&session, has_failed.clone());
    let (sound, sound_delegate) = match sound {
        Ok((sound, delegate)) => (Ok(sound), Some(delegate)),
        Err(reason) => (Err(reason), None),
    };
    let running = Running {
        session,
        device: source,
        has_failed,
        error_observer,
        _pictures: picture_delegate,
        _sound: sound_delegate,
    };
    run_in_format(&running, format)?;
    // SAFETY: the session's clock, which times its samples.
    if let Some(clock) = unsafe { running.session.synchronizationClock() } {
        let _ = pictures.clock.set(Clock(clock));
    }
    Ok((running, sound))
}

/// `startRunning` would put its own format back unless the device stays locked meanwhile.
fn run_in_format(running: &Running, format: &DeviceFormat) -> Result<(), CaptureError> {
    let device = &running.device;
    // SAFETY: unlocked below; the format and the duration are among those the device announces.
    unsafe {
        device
            .lockForConfiguration()
            .map_err(|error| CaptureError::Refused(error.localizedDescription().to_string()))?;
        device.setActiveFormat(&format.format);
        device.setActiveVideoMinFrameDuration(format.frame_duration);
        device.setActiveVideoMaxFrameDuration(format.frame_duration);
        running.session.startRunning();
        log::info!("Capture box opened in {:?}, active format {:?}", format.native, device.activeFormat());
        device.unlockForConfiguration();
    }
    Ok(())
}

fn observe_errors(session: &AVCaptureSession, has_failed: Arc<AtomicBool>) -> Observer {
    // SAFETY: AVFoundation constants, valid for the whole run.
    let (name, key) = unsafe { (AVCaptureSessionRuntimeErrorNotification, AVCaptureSessionErrorKey) };
    observe(name, Some(session), move |notification| {
        let error = notification.userInfo().and_then(|info| info.objectForKey(key));
        log::error!("The system stopped the capture box: {error:?}");
        has_failed.store(true, Ordering::Release);
    })
}

fn add_input(session: &AVCaptureSession, device: &AVCaptureDevice) -> Result<(), String> {
    // SAFETY: a valid device, whose access was granted; the input is added only if the session takes it.
    unsafe {
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(device)
            .map_err(|error| error.localizedDescription().to_string())?;
        if !session.canAddInput(&input) {
            return Err("input refused".to_owned());
        }
        session.addInput(&input);
    }
    Ok(())
}

fn add_output(session: &AVCaptureSession, output: &AVCaptureOutput) -> Result<(), String> {
    // SAFETY: the output is added only if the session takes it.
    unsafe {
        if !session.canAddOutput(output) {
            return Err("output refused".to_owned());
        }
        session.addOutput(output);
    }
    Ok(())
}

/// Callbacks run ahead of background work, one at a time.
fn delegate_queue(label: &str) -> DispatchRetained<DispatchQueue> {
    let target = DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(DispatchQoS::UserInteractive));
    DispatchQueue::new_with_target(label, DispatchQueueAttr::SERIAL, Some(&target))
}

fn add_pictures(
    session: &AVCaptureSession,
    source: &AVCaptureDevice,
    pixels: PixelCode,
    pictures: &Arc<Pictures>,
) -> Result<Retained<PictureDelegate>, CaptureError> {
    add_input(session, source).map_err(CaptureError::Refused)?;
    let delegate = PictureDelegate::new(pictures.clone());
    // SAFETY: a new output; the settings are valid and the delegate outlives the session (`Running`).
    let output = unsafe {
        let output = AVCaptureVideoDataOutput::new();
        output.setAlwaysDiscardsLateVideoFrames(true);
        output.setVideoSettings(Some(&picture_settings(pixels)));
        output.setSampleBufferDelegate_queue(
            Some(ProtocolObject::from_ref(&*delegate)),
            Some(&delegate_queue("net.starbreakers.miroar.capture-picture")),
        );
        output
    };
    add_output(session, &output).map_err(CaptureError::Refused)?;
    Ok(delegate)
}

/// Metal-compatible pictures the renderer reads as they are; the system converts the box's pixels if
/// they are not.
fn picture_settings(pixels: PixelCode) -> Retained<NSDictionary<NSString, AnyObject>> {
    let asked = if pixels == PixelCode::NV12_FULL { pixels } else { PixelCode::NV12_VIDEO };
    let pixels = NSNumber::new_u32(asked.0);
    let is_metal = NSNumber::new_bool(true);
    let surface = NSDictionary::<NSString, AnyObject>::new();
    // SAFETY: CoreVideo constants, valid for the whole run.
    let keys: [&CFString; 3] = unsafe {
        [kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferIOSurfacePropertiesKey]
    };
    let keys: [&NSString; 3] = keys.map(AsRef::as_ref);
    let values: [&AnyObject; 3] = [&pixels, &is_metal, &surface];
    NSDictionary::from_slices(&keys, &values)
}

fn add_sound(
    session: &AVCaptureSession,
    input: &AVCaptureDevice,
) -> Result<(Arc<Sound>, Retained<SoundDelegate>), CaptureSound> {
    let failed = |detail: String| {
        log::warn!("The capture box plays without sound: {detail}");
        CaptureSound::Failed
    };
    let output = audio::create_output(&AudioFormat::STEREO_48K).map_err(|error| failed(error.to_string()))?;
    let sound = Arc::new(Sound { output: Mutex::new(output), has_started: AtomicBool::new(false) });
    let delegate = SoundDelegate::new(sound.clone());
    add_input(session, input).map_err(failed)?;
    // SAFETY: a new output; the settings are valid and the delegate outlives the session (`Running`).
    let output = unsafe {
        let output = AVCaptureAudioDataOutput::new();
        output.setAudioSettings(Some(&sound_settings(&AudioFormat::STEREO_48K)));
        output.setSampleBufferDelegate_queue(
            Some(ProtocolObject::from_ref(&*delegate)),
            Some(&delegate_queue("net.starbreakers.miroar.capture-sound")),
        );
        output
    };
    add_output(session, &output).map_err(failed)?;
    Ok((sound, delegate))
}

/// What [`AudioOutput`] takes: the system converts the box's own format.
fn sound_settings(format: &AudioFormat) -> Retained<NSDictionary<NSString, AnyObject>> {
    let (pcm, rate) = (NSNumber::new_u32(PCM), NSNumber::new_f64(f64::from(format.sample_rate)));
    let (channels, bits) = (NSNumber::new_u32(u32::from(format.channels)), NSNumber::new_u32(i16::BITS));
    let no = NSNumber::new_bool(false);
    // SAFETY: AVFAudio constants, valid for the whole run.
    let entries: [(Option<&NSString>, &AnyObject); 7] = unsafe {
        [
            (AVFormatIDKey, &pcm),
            (AVSampleRateKey, &rate),
            (AVNumberOfChannelsKey, &channels),
            (AVLinearPCMBitDepthKey, &bits),
            (AVLinearPCMIsFloatKey, &no),
            (AVLinearPCMIsBigEndianKey, &no),
            (AVLinearPCMIsNonInterleaved, &no),
        ]
    };
    let (keys, values): (Vec<&NSString>, Vec<&AnyObject>) =
        entries.into_iter().filter_map(|(key, value)| Some((key?, value))).unzip();
    NSDictionary::from_slices(&keys, &values)
}

impl CaptureOutput for MacCapture {
    fn sound(&self) -> CaptureSound {
        self.sound.as_ref().err().copied().unwrap_or(CaptureSound::Playing)
    }

    fn take_counts(&mut self) -> CaptureCounts {
        let received = self.pictures.received.swap(0, Ordering::AcqRel);
        let delivery_us = self.pictures.delivery_us.swap(0, Ordering::AcqRel);
        if received > 0 {
            self.display.frame_received();
        }
        let is_timed = received > 0 && self.pictures.clock.get().is_some();
        let sound = self.sound.as_ref().ok();
        CaptureCounts {
            received,
            delivery_ms: is_timed.then(|| delivery_us as f64 / received as f64 / 1000.0),
            dropped: self.pictures.dropped.load(Ordering::Relaxed),
            screen: self.display.take_counts(),
            audio: sound.and_then(|sound| sound.output.lock().unwrap_or_else(|e| e.into_inner()).stats()),
        }
    }

    fn show_stats(&mut self, stats: &StreamStats) {
        self.display.show_stats(stats);
    }

    fn follow_progress(&mut self) {
        if self.sound.as_ref().is_ok_and(|sound| sound.has_started.load(Ordering::Acquire)) {
            self.display.audio_started();
        } else {
            self.display.frame_received();
        }
    }

    fn is_closed(&self) -> bool {
        self.display.is_closed()
    }

    fn is_running(&self) -> bool {
        // SAFETY: a property any thread can read.
        !self.running.has_failed.load(Ordering::Acquire) && unsafe { self.running.device.isConnected() }
    }
}
