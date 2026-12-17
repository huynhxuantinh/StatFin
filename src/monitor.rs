use crate::cpu::{CpuMonitor, CpuSample};
use crate::gpu::{GpuMonitor, GpuSample};
use crate::memory::{MemoryMonitor, MemorySample};
use std::time::{Duration, Instant};
use sysinfo::System;

pub struct Monitor {
    system: System,
    cpu: CpuMonitor,
    gpu: GpuMonitor,
    memory: MemoryMonitor,
    last_tick: Instant,
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct LaptopSample {
    pub battery_w: Option<f32>,
    pub cpu_rpm: Option<u32>,
    pub gpu_rpm: Option<u32>,
}

#[cfg(windows)]
fn battery_watts() -> Option<f32> {
    use windows_sys::Win32::System::Power::{
        CallNtPowerInformation, SYSTEM_BATTERY_STATE, SystemBatteryState,
    };
    let mut state = SYSTEM_BATTERY_STATE::default();
    // SAFETY: this information level has no input and fills one SYSTEM_BATTERY_STATE.
    let status = unsafe {
        CallNtPowerInformation(
            SystemBatteryState,
            std::ptr::null(),
            0,
            std::ptr::from_mut(&mut state).cast(),
            size_of::<SYSTEM_BATTERY_STATE>() as u32,
        )
    };
    if status != 0 || !state.BatteryPresent {
        return None;
    }
    signed_rate(state.Rate, state.Charging, state.Discharging)
}

#[cfg(any(windows, test))]
fn signed_rate(rate: u32, charging: bool, discharging: bool) -> Option<f32> {
    if !charging && !discharging {
        return Some(0.0);
    }
    let mw = (rate as i32).unsigned_abs();
    if charging == discharging || rate == u32::MAX || mw > 1_000_000 {
        return None;
    }
    Some(mw as f32 / if discharging { -1000.0 } else { 1000.0 })
}

/// All readings for one display update. VRAM belongs to the same GPU sample.
pub struct Snapshot {
    pub cpu: CpuSample,
    pub laptop: LaptopSample,
    pub gpu: GpuSample,
    pub ram: Option<MemorySample>,
}

impl Monitor {
    pub fn new() -> Result<Self, sysinfo::Error> {
        let mut system = System::new()?;
        let cpu = CpuMonitor::new(&mut system);
        Ok(Self {
            system,
            cpu,
            gpu: GpuMonitor::new(),
            memory: MemoryMonitor::new(),
            last_tick: Instant::now(),
        })
    }

    pub fn next_snapshot(&mut self) -> Snapshot {
        self.last_tick = next_tick(self.last_tick, Instant::now());
        std::thread::sleep(self.last_tick.saturating_duration_since(Instant::now()));

        let (cpu, laptop) = self.cpu.sample(&mut self.system);
        #[cfg(windows)]
        let laptop = LaptopSample {
            battery_w: battery_watts().or(laptop.battery_w),
            ..laptop
        };
        Snapshot {
            cpu,
            laptop,
            gpu: self.gpu.sample(),
            ram: self.memory.sample(&mut self.system),
        }
    }
}

// Stay on whole-second boundaries. Skip missed ticks instead of replaying them.
fn next_tick(previous: Instant, now: Instant) -> Instant {
    let missed = now.saturating_duration_since(previous).as_secs();
    previous + Duration::from_secs(missed + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_sign_and_unknown_rates() {
        assert_eq!(signed_rate(45000, true, false), Some(45.0));
        assert_eq!(signed_rate((-18000i32) as u32, false, true), Some(-18.0));
        assert_eq!(signed_rate(18000, false, true), Some(-18.0));
        assert_eq!(signed_rate(0, false, false), Some(0.0));
        assert_eq!(signed_rate(i32::MIN as u32, false, true), None);
    }

    #[test]
    fn first_tick_allows_one_second_for_cpu_baseline() {
        let start = Instant::now();
        assert_eq!(next_tick(start, start), start + Duration::from_secs(1));
    }

    #[test]
    fn sampling_and_drawing_time_do_not_accumulate() {
        let start = Instant::now();
        let mut previous = start;
        for second in 1..=3600 {
            let now = previous + Duration::from_millis(17);
            previous = next_tick(previous, now);
            assert_eq!(previous, start + Duration::from_secs(second));
        }
    }

    #[test]
    fn skips_missed_ticks_after_a_long_pause() {
        let start = Instant::now();
        let resumed = start + Duration::from_millis(65_200);
        assert_eq!(next_tick(start, resumed), start + Duration::from_secs(66));
    }
}
