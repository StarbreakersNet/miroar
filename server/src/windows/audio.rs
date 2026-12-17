//! Son du PC par WASAPI en boucle (loopback) : ce que joue la sortie par défaut, sans pilote virtuel.
//!
//! Les objets COM restent sur un thread de capture dédié ; [`WasapiStream`] reçoit
//! ses paquets par un canal, et lui rend les tampons vides pour qu'aucun paquet
//! n'alloue. WASAPI convertit lui-même la fréquence et le nombre de voies
//! (`AUTOCONVERTPCM`) vers du flottant 48 kHz stéréo. Une sortie silencieuse ne
//! produit aucun paquet : un flux de silence joué sur la même sortie garde donc le
//! moteur audio de Windows éveillé, et le son arrive sans trou ni redémarrage, que
//! le client prendrait pour un retard. Quand la sortie par défaut change (casque
//! branché…), le thread se rouvre sur la nouvelle.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use miroar_protocol::audio::{AudioFormat, f32_to_i16};
use miroar_protocol::now_us;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_FAILED};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient, IAudioRenderClient, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, WaitForSingleObject,
};
use windows::core::w;

use crate::audio_packets::PacketSplitter;
use crate::media::{AudioStream, MediaError};

const FORMAT: AudioFormat = AudioFormat::STEREO_48K;
/// Tampon partagé demandé à WASAPI, en unités de 100 ns : 20 ms.
const BUFFER_DURATION_HNS: i64 = 200_000;
/// Silence d'avance du flux qui garde la sortie éveillée : 100 ms, rempli à chaque tour.
const SILENCE_DURATION_HNS: i64 = 1_000_000;
/// Si l'événement ne vient pas (pilote capricieux), on relit quand même le tampon.
const WAIT_MS: u32 = 10;
/// Paquets en attente côté serveur (160 ms) : au-delà, les plus récents sont jetés.
const QUEUE_PACKETS: usize = 32;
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

/// Ouvre la capture de la sortie par défaut ; échoue tout de suite si aucune n'est utilisable.
pub fn open_loopback() -> Result<Box<dyn AudioStream>, MediaError> {
    let (packets_tx, packets) = mpsc::sync_channel(QUEUE_PACKETS);
    let (recycled, recycled_rx) = mpsc::sync_channel(QUEUE_PACKETS + 2);
    let (ready_tx, ready) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = thread::Builder::new()
        .name("miroar-wasapi".to_owned())
        .spawn(move || {
            let mut queue = PacketQueue { packets: packets_tx, recycled: recycled_rx };
            run_capture_thread(&flag, &mut queue, ready_tx);
        })
        .map_err(|error| MediaError::Audio(format!("thread de capture : {error}")))?;
    let stream = WasapiStream { packets, recycled, stop, thread: Some(thread) };
    match ready.recv() {
        Ok(Ok(())) => Ok(Box::new(stream)),
        Ok(Err(error)) => Err(error),
        Err(_) => Err(MediaError::Audio("le thread de capture s'est arrêté".to_owned())),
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
            Err(RecvTimeoutError::Disconnected) => Err(MediaError::Audio("capture arrêtée".to_owned())),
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

/// Côté thread de capture : envoie les paquets, réutilise les tampons rendus.
struct PacketQueue {
    packets: SyncSender<Message>,
    recycled: Receiver<Vec<i16>>,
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
            log::debug!("son : file pleine, paquet jeté");
        }
    }

    fn fail(&mut self, error: MediaError) {
        let _ = self.packets.send(Message::Failed(error));
    }
}

fn run_capture_thread(stop: &AtomicBool, queue: &mut PacketQueue, ready: mpsc::Sender<Result<(), MediaError>>) {
    // SAFETY: appelé une fois en tête d'un thread à nous, apparié au CoUninitialize de `ComGuard`.
    let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if let Err(error) = initialized.ok() {
        let _ = ready.send(Err(audio_error("COM", &error)));
        return;
    }
    let _com = ComGuard;
    let _priority = ProAudioPriority::enter();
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
                log::info!("son : la sortie par défaut a changé, réouverture");
                thread::sleep(REOPEN_DELAY);
            }
            Err(error) => return queue.fail(audio_error("capture", &error)),
        }
    }
}

/// À l'ouverture, l'erreur va à `open` ; après une réouverture, elle arrête le flux.
fn report_open_failure(
    error: windows::core::Error,
    ready: Option<mpsc::Sender<Result<(), MediaError>>>,
    queue: &mut PacketQueue,
) {
    let error = audio_error("sortie par défaut", &error);
    match ready {
        Some(ready) => {
            let _ = ready.send(Err(error));
        }
        None => queue.fail(error),
    }
}

fn audio_error(step: &str, error: &windows::core::Error) -> MediaError {
    MediaError::Audio(format!("{step} : {error}"))
}

struct ComGuard;

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: apparié au CoInitializeEx réussi de ce thread ; les objets COM sont libérés avant.
        unsafe { CoUninitialize() };
    }
}

/// Priorité "Pro Audio" du planificateur multimédia (MMCSS) ; sans elle, la capture marche aussi.
struct ProAudioPriority(Option<HANDLE>);

impl ProAudioPriority {
    fn enter() -> Self {
        let mut task_index = 0u32;
        // SAFETY: nom de tâche constant terminé par un zéro, `task_index` vit le temps de l'appel.
        let handle = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task_index) };
        if let Err(error) = &handle {
            log::debug!("son : priorité MMCSS refusée : {error}");
        }
        Self(handle.ok())
    }
}

impl Drop for ProAudioPriority {
    fn drop(&mut self) {
        if let Some(handle) = self.0 {
            // SAFETY: `handle` vient d'AvSetMmThreadCharacteristicsW sur ce même thread.
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

struct Event(HANDLE);

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: `self.0` vient de CreateEventW et n'est fermé qu'ici.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Capture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: Event,
    clock: QpcClock,
    keep_awake: Option<SilencePlayer>,
}

impl Capture {
    fn open_default() -> windows::core::Result<Self> {
        // SAFETY: COM est initialisé sur ce thread (MTA) ; chaque appel reçoit des arguments valides
        // et les interfaces rendues sont comptées par `windows`.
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
                .inspect_err(|error| log::warn!("son : silence de maintien refusé, trous possibles : {error}"))
                .ok();
            Ok(Self { client, capture, event, clock: QpcClock::new()?, keep_awake })
        }
    }

    fn run(&self, stop: &AtomicBool, queue: &mut PacketQueue) -> windows::core::Result<()> {
        let mut splitter = PacketSplitter::new(FORMAT);
        // SAFETY: client initialisé dans `open_default`.
        unsafe { self.client.Start()? };
        let result = self.drain_until_stopped(stop, &mut splitter, queue);
        // SAFETY: client démarré ci-dessus ; un échec à l'arrêt ne change rien à la suite.
        let _ = unsafe { self.client.Stop() };
        result
    }

    fn drain_until_stopped(
        &self,
        stop: &AtomicBool,
        splitter: &mut PacketSplitter,
        queue: &mut PacketQueue,
    ) -> windows::core::Result<()> {
        while !stop.load(Ordering::Relaxed) {
            // SAFETY: `self.event` reste ouvert tant que `self` vit.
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
        // SAFETY: client de capture valide, démarré.
        while unsafe { self.capture.GetNextPacketSize()? } > 0 {
            self.read_packet(splitter, queue)?;
        }
        Ok(())
    }

    fn read_packet(&self, splitter: &mut PacketSplitter, queue: &mut PacketQueue) -> windows::core::Result<()> {
        let mut data = std::ptr::null_mut();
        let (mut frames, mut flags, mut qpc_position) = (0u32, 0u32, 0u64);
        // SAFETY: tous les pointeurs de sortie sont valides ; le tampon rendu reste lisible
        // jusqu'à ReleaseBuffer, appelé avant de redemander un paquet.
        unsafe { self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc_position))? };
        let capture_time_us = self.clock.to_server_time(qpc_position);
        let sample_count = frames as usize * usize::from(FORMAT.channels);
        let mut emit = |packet: &[i16], time: u64| queue.send(packet, time);
        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
            splitter.push(std::iter::repeat_n(0, sample_count), capture_time_us, &mut emit);
        } else {
            // SAFETY: format demandé = flottant 32 bits entrelacé ; WASAPI garantit `frames` trames
            // alignées à cette adresse jusqu'à ReleaseBuffer.
            let samples = unsafe { std::slice::from_raw_parts(data.cast::<f32>(), sample_count) };
            splitter.push(samples.iter().map(|&sample| f32_to_i16(sample)), capture_time_us, &mut emit);
        }
        // SAFETY: rend exactement les trames obtenues par GetBuffer.
        unsafe { self.capture.ReleaseBuffer(frames) }
    }
}

/// Joue du silence sur la sortie capturée tant qu'il existe.
struct SilencePlayer {
    client: IAudioClient,
    render: IAudioRenderClient,
    buffer_frames: u32,
}

impl SilencePlayer {
    fn start(device: &IMMDevice) -> windows::core::Result<Self> {
        // SAFETY: COM est initialisé sur ce thread ; `format` vit le temps de l'appel.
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
        // SAFETY: client initialisé ci-dessus, son tampon déjà rempli.
        unsafe { player.client.Start()? };
        Ok(player)
    }

    /// Complète le tampon avec du silence ; une erreur ici se retrouve aussi côté capture.
    fn refill(&self) {
        // SAFETY: client initialisé ; GetBuffer et ReleaseBuffer portent sur le même nombre de
        // trames, et le drapeau SILENT dispense d'écrire dans le tampon rendu.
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
        // SAFETY: client démarré dans `start` ; un échec à l'arrêt ne change rien à la suite.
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

/// Convertit la date QPC d'un paquet WASAPI (unités de 100 ns) en horloge du serveur (`now_us`).
struct QpcClock {
    ticks_per_second: i64,
}

impl QpcClock {
    fn new() -> windows::core::Result<Self> {
        let mut ticks_per_second = 0;
        // SAFETY: pointeur de sortie valide.
        unsafe { QueryPerformanceFrequency(&mut ticks_per_second)? };
        Ok(Self { ticks_per_second })
    }

    fn to_server_time(&self, qpc_position_hns: u64) -> u64 {
        let mut ticks = 0;
        // SAFETY: pointeur de sortie valide.
        if unsafe { QueryPerformanceCounter(&mut ticks) }.is_err() || self.ticks_per_second <= 0 {
            return now_us();
        }
        let now_hns = (ticks as i128 * 10_000_000 / i128::from(self.ticks_per_second)) as u64;
        now_us().saturating_sub(now_hns.saturating_sub(qpc_position_hns) / 10)
    }
}
