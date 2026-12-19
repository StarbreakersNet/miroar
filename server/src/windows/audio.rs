//! Host audio through WASAPI loopback: what the default output plays, without a virtual driver.
//!
//! COM objects stay on a dedicated capture thread; [`WasapiStream`] receives
//! its packets through a channel, and hands the empty buffers back so that no packet
//! allocates. WASAPI converts the sample rate and channel count itself
//! (`AUTOCONVERTPCM`) to 48 kHz stereo float. A silent output
//! produces no packet: a silence stream played on the same output therefore keeps the
//! Windows audio engine awake, and audio arrives without gaps or restarts, which
//! the client would take for a delay. When the default output changes (headset
//! plugged in…), the thread reopens on the new one.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use miroar_protocol::audio::{AudioFormat, f32_to_i16};
use miroar_protocol::now_us;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_FAILED};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_INVALIDATED,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient,
    IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

use super::priority::ProAudioPriority;
use crate::audio_packets::PacketSplitter;
use crate::media::{AudioStream, MediaError};

const FORMAT: AudioFormat = AudioFormat::STEREO_48K;
/// Shared buffer requested from WASAPI, in 100 ns units: 100 ms. Data is read as soon as it
/// arrives, so the size costs no latency; a small buffer loses audio whenever this thread wakes
/// late (timer granularity, a busy CPU while gaming).
const BUFFER_DURATION_HNS: i64 = 1_000_000;
/// Silence written ahead by the stream that keeps the output awake: 100 ms, refilled every round.
const SILENCE_DURATION_HNS: i64 = 1_000_000;
/// If the event does not come (quirky driver), the buffer is read anyway.
const WAIT_MS: u32 = 10;
/// Packets waiting on the server (160 ms): beyond that, the newest are dropped.
const QUEUE_PACKETS: usize = 32;
const REPORT_INTERVAL: Duration = Duration::from_secs(10);
/// WASAPI hands over a block about 10 ms after it was played: beyond this, the thread woke late.
const LATE_READ: Duration = Duration::from_millis(30);
const REOPEN_DELAY: Duration = Duration::from_millis(500);

enum Message {
    Packet(Vec<i16>, u64),
    Failed(MediaError),
}

pub struct WasapiStream {
    packets: Receiver<Message>,
    recycled: SyncSender<Vec<i16>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// Opens capture of the default output; fails right away if none is usable.
pub fn open_loopback() -> Result<Box<dyn AudioStream>, MediaError> {
    let (packets_tx, packets) = mpsc::sync_channel(QUEUE_PACKETS);
    let (recycled, recycled_rx) = mpsc::sync_channel(QUEUE_PACKETS + 2);
    let (ready_tx, ready) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = thread::Builder::new()
        .name("miroar-wasapi".to_owned())
        .spawn(move || {
            let mut queue = PacketQueue { packets: packets_tx, recycled: recycled_rx, dropped: 0 };
            run_capture_thread(&flag, &mut queue, ready_tx);
        })
        .map_err(|error| MediaError::Audio(format!("capture thread: {error}")))?;
    let stream = WasapiStream { packets, recycled, stop, thread: Some(thread) };
    match ready.recv() {
        Ok(Ok(())) => Ok(Box::new(stream)),
        Ok(Err(error)) => Err(error),
        Err(_) => Err(MediaError::Audio("capture thread stopped".to_owned())),
    }
}

impl AudioStream for WasapiStream {
    fn format(&self) -> AudioFormat {
        FORMAT
    }

    fn next_packet(&mut self, out: &mut Vec<i16>, timeout: Duration) -> Result<Option<u64>, MediaError> {
        match self.packets.recv_timeout(timeout) {
            Ok(Message::Packet(mut samples, capture_time_us)) => {
                std::mem::swap(out, &mut samples);
                let _ = self.recycled.try_send(samples);
                Ok(Some(capture_time_us))
            }
            Ok(Message::Failed(error)) => Err(error),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(MediaError::Audio("capture stopped".to_owned())),
        }
    }
}

impl Drop for WasapiStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Capture thread side: sends the packets, reuses the returned buffers.
struct PacketQueue {
    packets: SyncSender<Message>,
    recycled: Receiver<Vec<i16>>,
    dropped: u64,
}

impl PacketQueue {
    fn send(&mut self, samples: &[i16], capture_time_us: u64) {
        let mut buffer = match self.recycled.try_recv() {
            Ok(buffer) => buffer,
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => Vec::with_capacity(samples.len()),
        };
        buffer.clear();
        buffer.extend_from_slice(samples);
        if self.packets.try_send(Message::Packet(buffer, capture_time_us)).is_err() {
            self.dropped += 1;
        }
    }

    fn fail(&mut self, error: MediaError) {
        let _ = self.packets.send(Message::Failed(error));
    }
}

fn run_capture_thread(stop: &AtomicBool, queue: &mut PacketQueue, ready: mpsc::Sender<Result<(), MediaError>>) {
    // SAFETY: called once at the start of a thread of ours, paired with `ComGuard`'s CoUninitialize.
    let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if let Err(error) = initialized.ok() {
        let _ = ready.send(Err(audio_error("COM", &error)));
        return;
    }
    let _com = ComGuard;
    let _priority = ProAudioPriority::enter("capture");
    let mut ready = Some(ready);
    while !stop.load(Ordering::Relaxed) {
        let capture = match Capture::open_default() {
            Ok(capture) => capture,
            Err(error) => return report_open_failure(error, ready.take(), queue),
        };
        if let Some(ready) = ready.take() {
            let _ = ready.send(Ok(()));
        }
        match capture.run(stop, queue) {
            Ok(()) => return,
            Err(error) if error.code() == AUDCLNT_E_DEVICE_INVALIDATED => {
                log::info!("Default audio output changed, reopening capture");
                thread::sleep(REOPEN_DELAY);
            }
            Err(error) => return queue.fail(audio_error("capture", &error)),
        }
    }
}

/// When opening, the error goes to `open`; after a reopen, it stops the stream.
fn report_open_failure(
    error: windows::core::Error,
    ready: Option<mpsc::Sender<Result<(), MediaError>>>,
    queue: &mut PacketQueue,
) {
    let error = audio_error("default output", &error);
    match ready {
        Some(ready) => {
            let _ = ready.send(Err(error));
        }
        None => queue.fail(error),
    }
}

fn audio_error(step: &str, error: &windows::core::Error) -> MediaError {
    MediaError::Audio(format!("{step}: {error}"))
}

struct ComGuard;

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: paired with this thread's successful CoInitializeEx; COM objects are released before.
        unsafe { CoUninitialize() };
    }
}

struct Event(HANDLE);

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: `self.0` comes from CreateEventW and is only closed here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Capture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: Event,
    clock: QpcClock,
    keep_awake: Option<SilencePlayer>,
    /// Audio that WASAPI had to drop because it was not read in time. The first packet after
    /// `Start` always carries the flag: it is not counted.
    discontinuities: Cell<u64>,
    has_read: Cell<bool>,
    /// Longest wait between a block's capture and its reading, since the last report.
    longest_read_delay_us: Cell<u64>,
}

impl Capture {
    fn open_default() -> windows::core::Result<Self> {
        // SAFETY: COM is initialized on this thread (MTA); every call gets valid arguments
        // and the returned interfaces are reference-counted by `windows`.
        unsafe {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = wave_format();
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                BUFFER_DURATION_HNS,
                0,
                &format,
                None,
            )?;
            let event = Event(CreateEventW(None, false, false, None)?);
            client.SetEventHandle(event.0)?;
            let capture: IAudioCaptureClient = client.GetService()?;
            let keep_awake = SilencePlayer::start(&device)
                .inspect_err(|error| log::warn!("Audio keep-alive silence refused, gaps possible: {error}"))
                .ok();
            Ok(Self {
                client,
                capture,
                event,
                clock: QpcClock::new()?,
                keep_awake,
                discontinuities: Cell::new(0),
                has_read: Cell::new(false),
                longest_read_delay_us: Cell::new(0),
            })
        }
    }

    fn run(&self, stop: &AtomicBool, queue: &mut PacketQueue) -> windows::core::Result<()> {
        let mut splitter = PacketSplitter::new(FORMAT);
        // SAFETY: client initialized in `open_default`.
        unsafe { self.client.Start()? };
        let result = self.drain_until_stopped(stop, &mut splitter, queue);
        // SAFETY: client started above; a failure to stop changes nothing afterwards.
        let _ = unsafe { self.client.Stop() };
        result
    }

    fn drain_until_stopped(
        &self,
        stop: &AtomicBool,
        splitter: &mut PacketSplitter,
        queue: &mut PacketQueue,
    ) -> windows::core::Result<()> {
        let mut report = LossReport::new(self.discontinuities.get(), queue.dropped);
        while !stop.load(Ordering::Relaxed) {
            if report.is_due() {
                report.log(self.discontinuities.get(), queue.dropped, self.longest_read_delay_us.take());
            }
            // SAFETY: `self.event` stays open while `self` lives.
            if unsafe { WaitForSingleObject(self.event.0, WAIT_MS) } == WAIT_FAILED {
                return Err(windows::core::Error::from_thread());
            }
            self.read_available(splitter, queue)?;
            if let Some(player) = &self.keep_awake {
                player.refill();
            }
        }
        Ok(())
    }

    fn read_available(&self, splitter: &mut PacketSplitter, queue: &mut PacketQueue) -> windows::core::Result<()> {
        // SAFETY: valid capture client, started.
        while unsafe { self.capture.GetNextPacketSize()? } > 0 {
            self.read_packet(splitter, queue)?;
        }
        Ok(())
    }

    fn read_packet(&self, splitter: &mut PacketSplitter, queue: &mut PacketQueue) -> windows::core::Result<()> {
        let mut data = std::ptr::null_mut();
        let (mut frames, mut flags, mut qpc_position) = (0u32, 0u32, 0u64);
        // SAFETY: all output pointers are valid; the returned buffer stays readable
        // until ReleaseBuffer, called before asking for another packet.
        unsafe { self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc_position))? };
        let capture_time_us = self.clock.to_server_time(qpc_position);
        if self.has_read.replace(true) {
            self.record_read(flags, capture_time_us);
        }
        let sample_count = frames as usize * usize::from(FORMAT.channels);
        let mut emit = |packet: &[i16], time: u64| queue.send(packet, time);
        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
            splitter.push(std::iter::repeat_n(0, sample_count), capture_time_us, &mut emit);
        } else {
            // SAFETY: requested format = interleaved 32-bit float; WASAPI guarantees `frames` aligned
            // frames at this address until ReleaseBuffer.
            let samples = unsafe { std::slice::from_raw_parts(data.cast::<f32>(), sample_count) };
            splitter.push(samples.iter().map(|&sample| f32_to_i16(sample)), capture_time_us, &mut emit);
        }
        // SAFETY: releases exactly the frames obtained by GetBuffer.
        unsafe { self.capture.ReleaseBuffer(frames) }
    }

    fn record_read(&self, flags: u32, capture_time_us: u64) {
        if flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 {
            self.discontinuities.set(self.discontinuities.get() + 1);
        }
        let delay_us = now_us().saturating_sub(capture_time_us);
        self.longest_read_delay_us.set(self.longest_read_delay_us.get().max(delay_us));
    }
}

/// Logs the audio lost or read late on the host, at most once per [`REPORT_INTERVAL`], only when
/// it happened.
struct LossReport {
    last: Instant,
    discontinuities: u64,
    dropped: u64,
}

impl LossReport {
    fn new(discontinuities: u64, dropped: u64) -> Self {
        Self { last: Instant::now(), discontinuities, dropped }
    }

    fn is_due(&self) -> bool {
        self.last.elapsed() >= REPORT_INTERVAL
    }

    fn log(&mut self, discontinuities: u64, dropped: u64, longest_read_delay_us: u64) {
        let (new_gaps, new_drops) = (discontinuities - self.discontinuities, dropped - self.dropped);
        if new_gaps + new_drops > 0 {
            log::warn!(
                "Audio capture lost sound over the last {}s: {new_gaps} WASAPI discontinuities, {new_drops} packets dropped (send queue full); total {discontinuities} / {dropped}",
                REPORT_INTERVAL.as_secs()
            );
        }
        if Duration::from_micros(longest_read_delay_us) >= LATE_READ {
            log::warn!(
                "Audio capture read sound up to {:.1} ms after it was played over the last {}s: the capture thread woke late",
                longest_read_delay_us as f64 / 1000.0,
                REPORT_INTERVAL.as_secs()
            );
        }
        *self = Self::new(discontinuities, dropped);
    }
}

/// Plays silence on the captured output while it exists.
struct SilencePlayer {
    client: IAudioClient,
    render: IAudioRenderClient,
    buffer_frames: u32,
}

impl SilencePlayer {
    fn start(device: &IMMDevice) -> windows::core::Result<Self> {
        // SAFETY: COM is initialized on this thread; `format` lives for the call.
        let player = unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = wave_format();
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                SILENCE_DURATION_HNS,
                0,
                &format,
                None,
            )?;
            let render: IAudioRenderClient = client.GetService()?;
            let buffer_frames = client.GetBufferSize()?;
            Self { client, render, buffer_frames }
        };
        player.refill();
        // SAFETY: client initialized above, its buffer already filled.
        unsafe { player.client.Start()? };
        Ok(player)
    }

    /// Tops the buffer up with silence; an error here also shows up on the capture side.
    fn refill(&self) {
        // SAFETY: client initialized; GetBuffer and ReleaseBuffer cover the same number of
        // frames, and the SILENT flag means nothing has to be written to the returned buffer.
        let _ = unsafe {
            self.client.GetCurrentPadding().and_then(|padding| {
                let free = self.buffer_frames.saturating_sub(padding);
                if free == 0 {
                    return Ok(());
                }
                self.render.GetBuffer(free)?;
                self.render.ReleaseBuffer(free, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)
            })
        };
    }
}

impl Drop for SilencePlayer {
    fn drop(&mut self) {
        // SAFETY: client started in `start`; a failure to stop changes nothing afterwards.
        let _ = unsafe { self.client.Stop() };
    }
}

fn wave_format() -> WAVEFORMATEX {
    let channels = FORMAT.channels;
    let block_align = channels * size_of::<f32>() as u16;
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: channels,
        nSamplesPerSec: FORMAT.sample_rate,
        nAvgBytesPerSec: FORMAT.sample_rate * u32::from(block_align),
        nBlockAlign: block_align,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

/// Converts a WASAPI packet's QPC timestamp (100 ns units) to the server clock (`now_us`).
struct QpcClock {
    ticks_per_second: i64,
}

impl QpcClock {
    fn new() -> windows::core::Result<Self> {
        let mut ticks_per_second = 0;
        // SAFETY: valid output pointer.
        unsafe { QueryPerformanceFrequency(&mut ticks_per_second)? };
        Ok(Self { ticks_per_second })
    }

    fn to_server_time(&self, qpc_position_hns: u64) -> u64 {
        let mut ticks = 0;
        // SAFETY: valid output pointer.
        if unsafe { QueryPerformanceCounter(&mut ticks) }.is_err() || self.ticks_per_second <= 0 {
            return now_us();
        }
        let now_hns = (ticks as i128 * 10_000_000 / i128::from(self.ticks_per_second)) as u64;
        now_us().saturating_sub(now_hns.saturating_sub(qpc_position_hns) / 10)
    }
}
