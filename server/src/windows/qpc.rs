//! Windows timestamps (QueryPerformanceCounter) converted to the server clock ([`now_us`]).

use miroar_protocol::now_us;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

pub struct QpcClock {
    ticks_per_second: i64,
}

impl QpcClock {
    pub fn new() -> windows::core::Result<Self> {
        let mut ticks_per_second = 0;
        // SAFETY: valid output pointer.
        unsafe { QueryPerformanceFrequency(&mut ticks_per_second)? };
        Ok(Self { ticks_per_second })
    }

    /// A QPC position in 100 ns units, as WASAPI gives it.
    pub fn hns_to_server_time(&self, qpc_position_hns: u64) -> u64 {
        self.to_server_time(|now_ticks, ticks_per_second| {
            let now_hns = (i128::from(now_ticks) * 10_000_000 / ticks_per_second) as u64;
            now_hns.saturating_sub(qpc_position_hns) / 10
        })
    }

    /// A raw QPC value, as DXGI gives it.
    pub fn ticks_to_server_time(&self, qpc_ticks: i64) -> u64 {
        self.to_server_time(|now_ticks, ticks_per_second| {
            (i128::from(now_ticks.saturating_sub(qpc_ticks).max(0)) * 1_000_000 / ticks_per_second) as u64
        })
    }

    fn to_server_time(&self, age_us: impl FnOnce(i64, i128) -> u64) -> u64 {
        let mut ticks = 0;
        // SAFETY: valid output pointer.
        if unsafe { QueryPerformanceCounter(&mut ticks) }.is_err() || self.ticks_per_second <= 0 {
            return now_us();
        }
        now_us().saturating_sub(age_us(ticks, i128::from(self.ticks_per_second)))
    }
}
