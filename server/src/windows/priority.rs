//! CPU scheduling of the host: the sound threads and the process as a whole.
//!
//! The host runs in the background while a game holds the foreground: without these, Windows may
//! slow it down (power throttling, efficiency cores) or let the game's threads run first, and the
//! sound reaches the client in bursts.

use std::sync::Once;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, GetCurrentProcess,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling,
    SetProcessInformation,
};
use windows::core::w;

/// "Pro Audio" priority of the multimedia scheduler (MMCSS) for the calling thread, until dropped;
/// the thread also works without it.
pub struct ProAudioPriority(Option<HANDLE>);

impl ProAudioPriority {
    pub fn enter(thread: &str) -> Self {
        let mut task_index = 0u32;
        // SAFETY: constant, null-terminated task name; `task_index` lives for the call.
        let handle = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task_index) };
        match &handle {
            Ok(_) => log::info!("Audio {thread} thread at Pro Audio priority"),
            Err(error) => {
                log::warn!("Pro Audio priority refused for the audio {thread} thread, sound may stutter: {error}")
            }
        }
        Self(handle.ok())
    }
}

impl Drop for ProAudioPriority {
    fn drop(&mut self) {
        if let Some(handle) = self.0 {
            // SAFETY: `handle` comes from AvSetMmThreadCharacteristicsW on this same thread.
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

/// Opts the host out of power throttling ("efficiency mode"), which Windows may apply to a process
/// with no window in front: slower cores and coarser timers.
pub fn disable_power_throttling() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
            StateMask: 0,
        };
        // SAFETY: pseudo-handle of the current process; `state` lives for the call and its size is given.
        let result = unsafe {
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                (&raw const state).cast(),
                size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            )
        };
        match result {
            Ok(()) => log::info!("Power throttling disabled for the host"),
            Err(error) => {
                log::warn!("Power throttling could not be disabled, the host may slow down in the background: {error}")
            }
        }
    });
}
