use crate::memory::MemorySample;
use nvml_wrapper::{Nvml, enum_wrappers::device::TemperatureSensor};

pub(crate) struct GpuMonitor {
    nvml: Option<Nvml>,
}

#[derive(Default)]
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

    pub fn sample(&self) -> GpuSample {
        let Some(device) = self
            .nvml
            .as_ref()
            .and_then(|nvml| nvml.device_by_index(0).ok())
        else {
            return GpuSample::default();
        };

        // Read each sensor independently: some laptop drivers omit power readings.
        from_readings(
            device.utilization_rates().ok().map(|rates| rates.gpu),
            device.temperature(TemperatureSensor::Gpu).ok(),
            device.power_usage().ok(),
            device
                .memory_info()
                .ok()
                .map(|info| (info.used, info.total)),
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
        let sample = GpuMonitor { nvml: None }.sample();
        assert_eq!(sample.usage_percent, None);
        assert_eq!(sample.temperature_c, None);
        assert_eq!(sample.power_w, None);
        assert_eq!(sample.vram, None);
    }
}
