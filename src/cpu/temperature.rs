use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::Win32::Foundation::ERROR_PIPE_CONNECTED;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows::core::{GUID, HSTRING, PCWSTR, w};

pub(super) struct CpuSensors {
    requests: SyncSender<u16>,
    latest: Arc<Mutex<Option<(Instant, Readings)>>>,
}

impl CpuSensors {
    pub(super) fn start() -> Self {
        Self::open(None, true)
    }

    pub(super) fn open(
        probe: Option<(std::sync::mpsc::Sender<(u16, crate::GpuView)>, u16)>,
        allow_install: bool,
    ) -> Self {
        let (requests, receiver) = sync_channel::<u16>(1);
        let sensor = Self {
            requests,
            latest: Default::default(),
        };
        if std::env::args_os().any(|arg| arg == "--no-cpu-temp") {
            return sensor;
        }
        let latest = Arc::clone(&sensor.latest);
        // Keep permission prompts and sensor IO off the sampling thread.
        thread::spawn(move || {
            let Some(pipe) = connect(allow_install) else {
                return;
            };
            let mut reader = BufReader::new(pipe);
            let mut line = String::new();
            // Probe both channels once, even if the saved selection hides one.
            // The same connection then serves only the user's selected sensors.
            let first = probe.as_ref().map(|(_, fields)| *fields);
            let mut probe = probe;
            for mask in first.into_iter().chain(receiver) {
                line.clear();
                if reader.get_mut().write_all(&mask.to_le_bytes()).is_err()
                    || !matches!(reader.read_line(&mut line), Ok(1..))
                {
                    break;
                }
                let readings = parse_readings(&line);
                if let Some((tx, mask)) = probe.take() {
                    let mut names = line.trim_end_matches(['\r', '\n']).split('\t').skip(15);
                    let view = crate::GpuView {
                        names: std::array::from_fn(|_| names.next().unwrap_or_default().to_owned()),
                        masks: [gpu_mask(readings.gpu), gpu_mask(readings.second)],
                        ..Default::default()
                    };
                    let _ = tx.send((fan_mask(readings.laptop) & mask, view));
                    continue;
                }
                if let Ok(mut current) = latest.lock() {
                    *current = Some((Instant::now(), readings));
                }
            }
            if let Ok(mut current) = latest.lock() {
                *current = None;
            }
        });
        sensor
    }

    pub(super) fn read(&self, fields: u16) -> Readings {
        use crate::fields::*;
        let _ = self.requests.try_send(fields);
        let mut values = fresh(
            self.latest.lock().ok().and_then(|slot| *slot),
            Instant::now(),
        );
        if fields & CPU_TEMP == 0 {
            values.temperature_c = None;
        }
        if fields & CPU_POWER == 0 {
            values.power_w = None;
        }
        if fields & BATTERY == 0 {
            values.laptop.battery_w = None;
        }
        if fields & CPU_FAN == 0 {
            values.laptop.cpu_rpm = None;
        }
        if fields & GPU_FAN == 0 {
            values.laptop.gpu_rpm = None;
        }
        use crate::GpuSample;
        let gpu = values.gpu;
        values.gpu = GpuSample {
            usage_percent: gpu.usage_percent.filter(|_| fields & GPU_USAGE != 0),
            temperature_c: gpu.temperature_c.filter(|_| fields & GPU_TEMP != 0),
            power_w: gpu.power_w.filter(|_| fields & GPU_POWER != 0),
            vram: gpu.vram.filter(|_| fields & VRAM != 0),
        };
        let other = values.second;
        values.second = GpuSample {
            usage_percent: other.usage_percent.filter(|_| fields & (1 << 12) != 0),
            temperature_c: other.temperature_c.filter(|_| fields & (1 << 13) != 0),
            power_w: other.power_w.filter(|_| fields & (1 << 14) != 0),
            vram: other.vram.filter(|_| fields & (1 << 15) != 0),
        };
        values
    }
}

fn install_sensors(setup: &Path) -> bool {
    let path = HSTRING::from(setup.as_os_str());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(path.as_ptr()),
        lpParameters: w!("/SILENT /NORESTART"),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: strings live through ShellExecuteExW. We own the returned process handle.
    unsafe {
        if ShellExecuteExW(&mut info).is_err() || info.hProcess.is_invalid() {
            return false;
        }
        let mut code = 1;
        let ok = WaitForSingleObject(info.hProcess, INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code).is_ok()
            && code == 0;
        let _ = CloseHandle(info.hProcess);
        ok
    }
}

fn request(helper: &Path, id: &str) -> Option<i32> {
    Command::new(helper)
        .args(["--request-v6", id])
        .creation_flags(0x08000000)
        .status()
        .ok()?
        .code()
}

fn launch(exe: &Path, id: &str, allow_install: bool) -> Option<()> {
    let setup = exe.with_file_name("StatFin-Sensors.exe");
    if setup.is_file() {
        let helper = PathBuf::from(std::env::var_os("ProgramFiles")?)
            .join(r"Hardware Monitor Sensors\CpuTemperature.exe");
        if helper.is_file() {
            match request(&helper, id)? {
                0 => return Some(()),
                1 | 7 => (),      // older helper or missing task
                _ => return None, // respect a disabled task
            }
        }
        return (allow_install && install_sensors(&setup) && request(&helper, id) == Some(0))
            .then_some(());
    }
    if !allow_install {
        return None;
    }
    // Local cargo builds have no installer.
    let folder = exe.parent()?.join("sensors");
    let helper = folder.join("CpuTemperature.exe");
    if !helper.is_file() {
        return None;
    }
    let path = HSTRING::from(helper.as_os_str());
    let directory = HSTRING::from(folder.as_os_str());
    let params = HSTRING::from(format!("--read {id}"));
    // SAFETY: all strings remain live through the call.
    let result = unsafe { ShellExecuteW(None, w!("runas"), &path, &params, &directory, SW_HIDE) };
    (result.0 as isize > 32).then_some(())
}

fn connect(allow_install: bool) -> Option<File> {
    let exe = std::env::current_exe().ok()?;
    let id = format!("{:032x}", GUID::new().ok()?.to_u128());
    let name = HSTRING::from(format!(r"\\.\pipe\hwmon-{id}"));
    // SAFETY: single local duplex pipe with a unique name and default security.
    let handle = unsafe {
        CreateNamedPipeW(
            &name,
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            None,
        )
    };
    if handle.is_invalid() {
        return None;
    }
    // SAFETY: the new handle is valid and ownership transfers to File exactly once.
    let pipe = unsafe { File::from_raw_handle(handle.0) };
    launch(&exe, &id, allow_install)?;

    // SAFETY: pipe keeps the synchronous handle live during connection.
    // The helper may have connected while ShellExecuteW was still returning.
    match unsafe { ConnectNamedPipe(handle, None) } {
        Ok(()) => Some(pipe),
        Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => Some(pipe),
        Err(_) => None,
    }
}

fn parse_temperature(raw: &str) -> Option<f32> {
    let temp = raw.trim().parse::<f32>().ok()?;
    (temp > 0.0 && temp <= 125.0).then_some(temp)
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Readings {
    pub temperature_c: Option<f32>,
    pub power_w: Option<f32>,
    pub laptop: crate::LaptopSample,
    pub gpu: crate::GpuSample,
    pub second: crate::GpuSample,
}

fn fan_mask(sample: crate::LaptopSample) -> u16 {
    use crate::fields::*;
    (u16::from(sample.cpu_rpm.is_some()) * CPU_FAN)
        | (u16::from(sample.gpu_rpm.is_some()) * GPU_FAN)
}

fn gpu_mask(gpu: crate::GpuSample) -> u16 {
    use crate::fields::*;
    let mut mask = 0;
    if gpu.usage_percent.is_some() {
        mask |= GPU_USAGE;
    }
    if gpu.temperature_c.is_some() {
        mask |= GPU_TEMP;
    }
    if gpu.power_w.is_some() {
        mask |= GPU_POWER;
    }
    if gpu.vram.is_some() {
        mask |= VRAM;
    }
    mask
}

fn fan_rpm(value: &str) -> Option<u32> {
    if let Some(raw) = value.strip_prefix("rpm:") {
        return raw.parse().ok().filter(|n: &u32| *n <= 30000);
    }
    let status = value.trim().parse::<u32>().ok()?;
    let speed = status & 0xffff;
    (status & 0x10000 != 0 && speed <= 200).then_some(speed * 100)
}

fn parse_readings(raw: &str) -> Readings {
    let mut fields = raw
        .trim_end_matches(['\r', '\n'])
        .split('\t')
        .chain(std::iter::repeat(""));
    let [temp, watts, battery, cpu, gpu] = std::array::from_fn(|_| fields.next().unwrap());
    let mut adapter = || {
        let [usage, heat, power, used, total] = std::array::from_fn(|_| fields.next().unwrap());
        let number = |s: &str| s.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.);
        let vram = number(used)
            .zip(number(total))
            .filter(|(u, t)| *t >= 1. && *t <= 1_048_576. && u <= t)
            .map(|(u, t)| crate::MemorySample {
                used: (u * 1048576.).round() as u64,
                total: (t * 1048576.).round() as u64,
            });
        crate::GpuSample {
            usage_percent: number(usage)
                .filter(|n| *n <= 100.)
                .map(|n| n.round() as u32),
            temperature_c: parse_temperature(heat).map(|n| n.round() as u32),
            power_w: number(power),
            vram,
        }
    };
    Readings {
        gpu: adapter(),
        second: adapter(),
        laptop: crate::LaptopSample {
            battery_w: battery
                .parse::<i32>()
                .ok()
                .filter(|w| w.unsigned_abs() <= 1000000)
                .map(|w| w as f32 / 1000.0),
            cpu_rpm: fan_rpm(cpu),
            gpu_rpm: fan_rpm(gpu),
        },
        temperature_c: parse_temperature(temp),
        power_w: watts
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|w| w.is_finite() && *w >= 0.0),
    }
}

fn fresh(reading: Option<(Instant, Readings)>, now: Instant) -> Readings {
    reading
        .filter(|(at, _)| now.duration_since(*at) < Duration::from_secs(3))
        .map(|(_, values)| values)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_detection_keeps_zero_rpm_and_preserves_channel() {
        use crate::fields::*;
        for (raw, expected) in [
            ("0\t0", 0),
            ("65536\t0", CPU_FAN),
            ("0\t65577", GPU_FAN),
            ("65536\t65536", FANS),
        ] {
            assert_eq!(
                fan_mask(parse_readings(&format!("--\t--\t--\t{raw}")).laptop),
                expected
            );
        }
    }

    #[test]
    fn independent_adapters_keep_their_own_memory() {
        let r = parse_readings(
            "--\t--\t\trpm:0\trpm:0\t82\t76\t70\t2048\t4096\t0\t\t\t32\t512\tRTX\tRadeon",
        );
        assert_eq!(r.gpu.usage_percent, Some(82));
        assert_eq!(r.second.usage_percent, Some(0));
        assert_eq!(r.second.power_w, None);
        assert_eq!(r.gpu.vram.unwrap().total, 4096 << 20);
        assert_eq!(r.second.vram.unwrap().total, 512 << 20);
    }
    #[test]
    fn gpu_fallback_only_advertises_valid_values() {
        use crate::fields::*;
        let amd = parse_readings("--\t--\t\trpm:1397\trpm:0\t42.3\t\t\t128.5\t512");
        assert_eq!(amd.laptop.cpu_rpm, Some(1397));
        assert_eq!(amd.laptop.gpu_rpm, Some(0));
        assert_eq!(gpu_mask(amd.gpu), GPU_USAGE | VRAM);
        assert_eq!(amd.gpu.vram.unwrap().used, 134742016);
        let intel = parse_readings("--\t--\t\t\t\t0\t51.6\t7.4\t\t");
        assert_eq!(gpu_mask(intel.gpu), GPU_USAGE | GPU_TEMP | GPU_POWER);
        assert_eq!(intel.gpu.temperature_c, Some(52));
        assert_eq!(
            gpu_mask(parse_readings("\t\t\t\t\t110\t-1\tNaN\t100\t50").gpu),
            0
        );
    }

    #[test]
    fn laptop_readings_are_independent() {
        let s = parse_readings("--\t--\t-18000\t65588\t65565").laptop;
        assert_eq!(s.battery_w, Some(-18.0));
        assert_eq!((s.cpu_rpm, s.gpu_rpm), (Some(5200), Some(2900)));
        assert_eq!(fan_rpm("65536"), Some(0));
        assert_eq!(fan_rpm("0"), None);
        assert_eq!(fan_rpm("4294967295"), None);
    }

    #[test]
    fn reads_temperature_and_package_watts_together() {
        let s = parse_readings("74.6\t24.1\r\n");
        assert_eq!(s.temperature_c, Some(74.6));
        assert_eq!(s.power_w, Some(24.1));
    }

    #[test]
    fn missing_power_does_not_remove_temperature() {
        for line in ["74.6", "74.6\t--", "74.6\t-1", "74.6\tNaN", "74.6\tinf"] {
            assert_eq!(
                parse_readings(line),
                Readings {
                    temperature_c: Some(74.6),
                    power_w: None,
                    ..Default::default()
                }
            );
        }
    }

    #[test]
    fn rejects_missing_invalid_and_unprivileged_temperatures() {
        for value in ["--", "", "0", "-1", "NaN", "inf", "300", "CPU 40"] {
            let s = parse_readings(&format!("{value}\t18.2"));
            assert_eq!(s.temperature_c, None);
            assert_eq!(s.power_w, Some(18.2));
        }
    }

    #[test]
    fn hides_stale_temperature_and_watts_together() {
        let now = Instant::now();
        let reading = Readings {
            temperature_c: Some(61.0),
            power_w: Some(13.1),
            ..Default::default()
        };
        assert_eq!(fresh(None, now), Readings::default());
        assert_eq!(
            fresh(Some((now, reading)), now + Duration::from_secs(1)),
            reading
        );
        assert_eq!(
            fresh(Some((now, reading)), now + Duration::from_secs(3)),
            Readings::default()
        );
    }
}
