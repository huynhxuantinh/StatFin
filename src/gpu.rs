use crate::fields::*;
use crate::memory::MemorySample;
use nvml_wrapper::{Nvml, enum_wrappers::device::TemperatureSensor};

#[derive(Clone, Default, Debug)]
pub struct GpuView {
    pub names: [String; 2],
    pub masks: [u16; 2],
    pub mode: GpuMode,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum GpuMode {
    #[default]
    Auto,
    First,
    Second,
    Both,
}
impl From<u8> for GpuMode {
    fn from(n: u8) -> Self {
        match n {
            1 => Self::First,
            2 => Self::Second,
            3 => Self::Both,
            _ => Self::Auto,
        }
    }
}

impl GpuView {
    pub fn dual(&self) -> bool {
        self.masks.iter().all(|m| *m != 0)
    }
    pub fn select(&mut self, mode: GpuMode) {
        self.mode = if self.dual() { mode } else { GpuMode::Auto };
    }
    pub fn active(&self) -> u16 {
        match self.mode {
            GpuMode::Second => self.masks[1],
            GpuMode::Both => self.masks[0] | self.masks[1],
            _ => self.masks[0],
        }
    }
    pub fn both(&self) -> bool {
        self.mode == GpuMode::Both
    }
}

pub(crate) struct GpuMonitor {
    nvml: Option<Nvml>,
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct GpuSample {
    pub usage_percent: Option<u32>,
    pub temperature_c: Option<u32>,
    pub power_w: Option<f64>,
    pub vram: Option<MemorySample>,
}

impl GpuMonitor {
    pub fn new() -> Self {
        Self { nvml: init_nvml() }
    }

    pub fn available(&self) -> bool {
        self.nvml
            .as_ref()
            .is_some_and(|n| n.device_by_index(0).is_ok())
    }

    pub fn sample(&self, fields: u16) -> GpuSample {
        let Some(device) = self
            .nvml
            .as_ref()
            .and_then(|nvml| nvml.device_by_index(0).ok())
        else {
            return GpuSample::default();
        };

        // Read each sensor independently: some laptop drivers omit power readings.
        from_readings(
            (fields & GPU_USAGE != 0)
                .then(|| device.utilization_rates().ok().map(|rates| rates.gpu))
                .flatten(),
            (fields & GPU_TEMP != 0)
                .then(|| device.temperature(TemperatureSensor::Gpu).ok())
                .flatten(),
            (fields & GPU_POWER != 0)
                .then(|| device.power_usage().ok())
                .flatten(),
            (fields & VRAM != 0)
                .then(|| {
                    device
                        .memory_info()
                        .ok()
                        .map(|info| (info.used, info.total))
                })
                .flatten(),
        )
    }
}

#[cfg(windows)]
fn init_nvml() -> Option<Nvml> {
    let root = std::path::PathBuf::from(std::env::var_os("SystemRoot")?);
    let dll = root.join(r"System32\nvml.dll");
    Nvml::builder().lib_path(dll.as_os_str()).init().ok()
}

#[cfg(not(windows))]
fn init_nvml() -> Option<Nvml> {
    Nvml::init().ok()
}

fn from_readings(
    usage: Option<u32>,
    temperature_c: Option<u32>,
    milliwatts: Option<u32>,
    memory: Option<(u64, u64)>,
) -> GpuSample {
    GpuSample {
        usage_percent: usage.filter(|&percent| percent <= 100),
        temperature_c,
        power_w: milliwatts.map(|mw| f64::from(mw) / 1000.0),
        vram: memory.and_then(|(used, total)| {
            (total != 0 && used <= total).then_some(MemorySample { used, total })
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_power_and_keeps_dedicated_memory_in_bytes() {
        let mib = 1 << 20;
        let sample = from_readings(Some(7), Some(53), Some(4490), Some((629 * mib, 4096 * mib)));
        assert_eq!(sample.usage_percent, Some(7));
        assert_eq!(sample.temperature_c, Some(53));
        assert_eq!(sample.power_w, Some(4.49));
        assert_eq!(
            sample.vram,
            Some(MemorySample {
                used: 629 * mib,
                total: 4096 * mib
            })
        );
    }

    #[test]
    fn handles_partial_readings_and_valid_zeroes() {
        let sample = from_readings(Some(0), None, Some(0), Some((0, 1024)));
        assert_eq!(sample.usage_percent, Some(0));
        assert_eq!(sample.temperature_c, None);
        assert_eq!(sample.power_w, Some(0.0));
        assert_eq!(
            sample.vram,
            Some(MemorySample {
                used: 0,
                total: 1024
            })
        );
    }

    #[test]
    fn rejects_bad_usage_and_memory_without_losing_temperature() {
        for memory in [(0, 0), (200, 100)] {
            let sample = from_readings(Some(101), Some(50), None, Some(memory));
            assert_eq!(sample.usage_percent, None);
            assert_eq!(sample.temperature_c, Some(50));
            assert_eq!(sample.power_w, None);
            assert_eq!(sample.vram, None);
        }
    }

    #[test]
    fn missing_driver_leaves_all_metrics_unavailable() {
        let sample = GpuMonitor { nvml: None }.sample(GPU);
        assert_eq!(sample.usage_percent, None);
        assert_eq!(sample.temperature_c, None);
        assert_eq!(sample.power_w, None);
        assert_eq!(sample.vram, None);
    }
}
