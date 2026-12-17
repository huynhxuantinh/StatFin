use sysinfo::System;

#[cfg(windows)]
mod temperature;
#[cfg(windows)]
mod windows_clock;

pub(crate) struct CpuMonitor {
    #[cfg(windows)]
    sensors: temperature::CpuSensors,
    #[cfg(windows)]
    clock: Option<windows_clock::Clock>,
}

pub struct CpuSample {
    pub usage_percent: Option<f32>,
    pub ghz: Option<f64>,
    pub temperature_c: Option<f32>,
    pub power_w: Option<f32>,
}

impl CpuMonitor {
    pub fn new(system: &mut System) -> Self {
        // Both usage and performance counters need a baseline before the first sample.
        system.refresh_cpu_usage();
        Self {
            #[cfg(windows)]
            clock: windows_clock::Clock::new(),
            #[cfg(windows)]
            sensors: temperature::CpuSensors::start(),
        }
    }

    pub fn sample(&mut self, system: &mut System) -> (CpuSample, crate::LaptopSample) {
        system.refresh_cpu_usage();
        let usage = system.global_cpu_usage();
        let usage_percent =
            (!system.cpus().is_empty() && usage.is_finite()).then(|| usage.clamp(0.0, 100.0));

        #[cfg(windows)]
        let estimated = self.clock.as_mut().and_then(windows_clock::Clock::ghz);
        #[cfg(not(windows))]
        let estimated = None;

        let ghz = estimated.or_else(|| {
            system.refresh_cpu_frequency();
            average_ghz(system.cpus().iter().map(|cpu| cpu.frequency()))
        });

        #[cfg(windows)]
        let temperature::Readings {
            temperature_c,
            power_w,
            laptop,
        } = self.sensors.read();
        #[cfg(not(windows))]
        let (temperature_c, power_w, laptop) = (None, None, Default::default());
        (
            CpuSample {
                usage_percent,
                ghz,
                temperature_c,
                power_w,
            },
            laptop,
        )
    }
}

#[cfg(any(windows, test))]
fn estimate_ghz(base_mhz: u32, performance: f64) -> Option<f64> {
    let ghz = f64::from(base_mhz) * performance / 100_000.0;
    (ghz.is_finite() && ghz > 0.0).then_some(ghz)
}

fn average_ghz(frequencies: impl Iterator<Item = u64>) -> Option<f64> {
    let mut sum = 0.0;
    let mut count = 0;
    for mhz in frequencies.filter(|&mhz| mhz > 0) {
        sum += mhz as f64;
        count += 1;
    }
    (count > 0).then(|| sum / f64::from(count) / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_boost_above_base_frequency() {
        assert_eq!(estimate_ghz(3200, 125.0), Some(4.0));
        assert_eq!(estimate_ghz(3200, 75.0), Some(2.4));
    }

    #[test]
    fn rejects_invalid_measurements() {
        for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(estimate_ghz(3200, invalid), None);
        }
        assert_eq!(estimate_ghz(0, 100.0), None);
    }

    #[test]
    fn excludes_missing_cores_from_average() {
        assert_eq!(average_ghz([3000, 0, 3400].into_iter()), Some(3.2));
        assert_eq!(average_ghz([0, 0].into_iter()), None);
        assert_eq!(average_ghz([].into_iter()), None);
    }
}
