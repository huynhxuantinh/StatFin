use crate::cpu::{CpuMonitor, CpuSample};
use crate::fields::*;
use crate::gpu::{GpuMonitor, GpuSample};
use crate::memory::{MemoryMonitor, MemorySample};
use std::time::{Duration, Instant};
use sysinfo::System;

pub struct Monitor {
    system: System,
    cpu: CpuMonitor,
    gpu: Option<GpuMonitor>,
    fallback_gpu: bool,
    memory: Option<MemoryMonitor>,
    #[cfg(windows)]
    throughput: crate::throughput::Sampler,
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

/// Bytes per second over the last sample interval.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Throughput {
    pub disk_read: Option<f64>,
    pub disk_write: Option<f64>,
    pub download: Option<f64>,
    pub upload: Option<f64>,
}

/// All readings for one display update. VRAM belongs to the same GPU sample.
pub struct Snapshot {
    pub throughput: Throughput,
    pub cpu: CpuSample,
    pub laptop: LaptopSample,
    pub gpu: GpuSample,
    pub second: GpuSample,
    pub view: crate::GpuView,
    pub ram: Option<MemorySample>,
}

impl Monitor {
    pub fn new() -> Result<Self, sysinfo::Error> {
        Self::with_fields(u16::MAX)
    }

    pub fn with_fields(fields: u16) -> Result<Self, sysinfo::Error> {
        let mut system = System::new()?;
        let cpu = CpuMonitor::new(&mut system, fields);
        Ok(Self {
            system,
            cpu,
            gpu: None,
            fallback_gpu: false,
            memory: None,
            #[cfg(windows)]
            throughput: crate::throughput::Sampler::new(fields),
            last_tick: Instant::now(),
        })
    }

    /// Probe capabilities once per desktop session, independently of the saved selection.
    #[cfg(windows)]
    pub fn detect_hardware(&mut self) -> (u16, std::sync::mpsc::Receiver<(u16, crate::GpuView)>) {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

        let mut available = !FANS;
        let mut power = SYSTEM_POWER_STATUS::default();
        // SAFETY: the output buffer is a complete SYSTEM_POWER_STATUS. 255 means unknown.
        if unsafe { GetSystemPowerStatus(&mut power) } != 0
            && power.BatteryFlag != 255
            && power.BatteryFlag & 128 != 0
        {
            available &= !BATTERY;
        }
        self.fallback_gpu = !self.gpu.get_or_insert_with(GpuMonitor::new).available();
        if self.fallback_gpu {
            available &= !GPU;
        }
        if !crate::throughput::has_ssd() {
            available &= !(READ | WRITE);
        }
        (available, self.cpu.probe_sensors())
    }

    pub fn next_snapshot(&mut self) -> Snapshot {
        self.next_selected(|| (u16::MAX, Default::default()))
    }

    // Read the selection after sleeping so a disabled field skips the very next poll.
    pub fn next_selected(&mut self, selection: impl FnOnce() -> (u16, crate::GpuView)) -> Snapshot {
        self.last_tick = next_tick(self.last_tick, Instant::now());
        std::thread::sleep(self.last_tick.saturating_duration_since(Instant::now()));

        let (fields, view) = selection();
        self.sample_view(fields, view)
    }

    #[cfg(test)]
    fn sample(&mut self, fields: u16) -> Snapshot {
        self.sample_view(fields, Default::default())
    }

    fn sample_view(&mut self, fields: u16, view: crate::GpuView) -> Snapshot {
        let primary = if view.mode == crate::GpuMode::Second {
            0
        } else {
            fields & GPU
        };
        let secondary = if matches!(view.mode, crate::GpuMode::Second | crate::GpuMode::Both) {
            fields & view.masks[1]
        } else {
            0
        };
        // The helper does not read disk/network, so its high four bits select GPU 2.
        let secondary_request =
            ((secondary & (GPU_USAGE | GPU_TEMP | GPU_POWER)) << 8) | ((secondary & VRAM) << 7);
        #[cfg(windows)]
        let battery = (fields & BATTERY != 0).then(battery_watts).flatten();
        #[cfg(not(windows))]
        let battery = None;
        if primary != 0 && !self.fallback_gpu {
            if self.gpu.is_none() {
                self.fallback_gpu = !self.gpu.get_or_insert_with(GpuMonitor::new).available();
            }
        } else {
            self.gpu = None;
        }
        let (cpu, laptop, fallback, second) = self.cpu.sample(
            &mut self.system,
            fields,
            battery,
            secondary_request | if self.fallback_gpu { primary } else { 0 },
        );
        let gpu = if self.fallback_gpu {
            fallback
        } else {
            self.gpu
                .as_ref()
                .map(|gpu| gpu.sample(fields))
                .unwrap_or_default()
        };
        let ram = if fields & RAM != 0 {
            self.memory
                .get_or_insert_with(MemoryMonitor::new)
                .sample(&mut self.system)
        } else {
            None
        };
        Snapshot {
            #[cfg(windows)]
            throughput: self.throughput.sample(fields),
            #[cfg(not(windows))]
            throughput: Throughput::default(),
            cpu,
            laptop,
            gpu: if view.mode == crate::GpuMode::Second {
                second
            } else {
                gpu
            },
            second,
            view,
            ram,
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
    fn disabled_groups_stay_idle() {
        let mut monitor = Monitor::with_fields(RAM).unwrap();
        let sample = monitor.sample(RAM);
        assert!(monitor.gpu.is_none());
        assert!(sample.cpu.usage_percent.is_none() && sample.cpu.ghz.is_none());
        assert_eq!(sample.throughput, Throughput::default());
        assert_eq!(sample.laptop, LaptopSample::default());
        assert!(monitor.sample(CPU_USAGE).ram.is_none());
        assert!(monitor.sample(0).cpu.usage_percent.is_none());
    }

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
