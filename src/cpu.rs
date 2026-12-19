use crate::fields::*;
use sysinfo::System;

#[cfg(windows)]
mod temperature;
#[cfg(windows)]
mod windows_clock;

pub(crate) struct CpuMonitor {
    fields: u16,
    #[cfg(windows)]
    sensors: Option<temperature::CpuSensors>,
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
    pub fn new(system: &mut System, fields: u16) -> Self {
        if fields & CPU_USAGE != 0 {
            system.refresh_cpu_usage();
        }
        Self {
            fields,
            #[cfg(windows)]
            clock: (fields & CLOCK != 0)
                .then(windows_clock::Clock::new)
                .flatten(),
            #[cfg(windows)]
            sensors: None,
        }
    }

    #[cfg(windows)]
    pub fn probe_sensors(&mut self) -> std::sync::mpsc::Receiver<(u16, crate::GpuView)> {
        let (tx, rx) = std::sync::mpsc::channel();
        let probe = FANS | GPU | 0xf000;
        let needed = self.fields & (CPU_TEMP | CPU_POWER | FANS | GPU) != 0;
        let helper = temperature::CpuSensors::open(Some((tx, probe)), needed);
        self.sensors = needed.then_some(helper);
        rx
    }

    pub fn sample(
        &mut self,
        system: &mut System,
        fields: u16,
        battery: Option<f32>,
        graphics: u16,
    ) -> (
        CpuSample,
        crate::LaptopSample,
        crate::GpuSample,
        crate::GpuSample,
    ) {
        let usage_percent = if fields & CPU_USAGE != 0 {
            system.refresh_cpu_usage();
            let usage = system.global_cpu_usage();
            (self.fields & CPU_USAGE != 0 && !system.cpus().is_empty() && usage.is_finite())
                .then(|| usage.clamp(0., 100.))
        } else {
            None
        };
        #[cfg(windows)]
        if (self.fields ^ fields) & CLOCK != 0 {
            self.clock = (fields & CLOCK != 0)
                .then(windows_clock::Clock::new)
                .flatten();
        }
        self.fields = fields;
        let ghz = if fields & CLOCK == 0 {
            None
        } else {
            #[cfg(windows)]
            let estimated = self.clock.as_mut().and_then(windows_clock::Clock::ghz);
            #[cfg(not(windows))]
            let estimated = None;
            estimated.or_else(|| {
                system.refresh_cpu_frequency();
                average_ghz(system.cpus().iter().map(|cpu| cpu.frequency()))
            })
        };
        #[cfg(windows)]
        let temperature::Readings {
            temperature_c,
            power_w,
            mut laptop,
            gpu,
            second,
        } = {
            let wanted = (fields & HELPER | graphics)
                & if battery.is_some() {
                    !BATTERY
                } else {
                    u16::MAX
                };
            if wanted == 0 {
                self.sensors = None;
                Default::default()
            } else {
                self.sensors
                    .get_or_insert_with(temperature::CpuSensors::start)
                    .read(wanted)
            }
        };
        #[cfg(not(windows))]
        let (temperature_c, power_w, mut laptop, gpu, second) = (
            None,
            None,
            crate::LaptopSample::default(),
            crate::GpuSample::default(),
            crate::GpuSample::default(),
        );
        laptop.battery_w = battery.or(laptop.battery_w);
        (
            CpuSample {
                usage_percent,
                ghz,
                temperature_c,
                power_w,
            },
            laptop,
            gpu,
            second,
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
    #[cfg(windows)]
    fn disabled_clock_and_helper_do_not_start() {
        let mut system = System::new().unwrap();
        let mut monitor = CpuMonitor::new(&mut system, 0);
        let (_, laptop, _, _) = monitor.sample(&mut system, BATTERY, Some(12.), 0);
        assert_eq!(laptop.battery_w, Some(12.));
        assert!(monitor.sensors.is_none() && monitor.clock.is_none());
        monitor.sample(&mut system, CLOCK, None, 0);
        monitor.sample(&mut system, 0, None, 0);
        assert!(monitor.sensors.is_none() && monitor.clock.is_none());
    }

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
