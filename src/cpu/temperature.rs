use std::fs::File;
use std::io::{BufRead, BufReader};
use std::os::windows::io::FromRawHandle;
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
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows::core::{GUID, HSTRING, PCWSTR, w};

#[derive(Default)]
pub(super) struct CpuSensors {
    latest: Arc<Mutex<Option<(Instant, Readings)>>>,
}

impl CpuSensors {
    pub(super) fn start() -> Self {
        let sensor = Self::default();
        if std::env::args_os().any(|arg| arg == "--no-cpu-temp") {
            return sensor;
        }
        let latest = Arc::clone(&sensor.latest);
        // A UAC prompt or a stalled sensor must never block the other readings.
        thread::spawn(move || {
            let Some(pipe) = connect() else { return };
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                let value = Some((Instant::now(), parse_readings(&line)));
                if let Ok(mut current) = latest.lock() {
                    *current = value;
                }
            }
            if let Ok(mut current) = latest.lock() {
                *current = None;
            }
        });
        sensor
    }

    pub(super) fn read(&self) -> Readings {
        fresh(
            self.latest.lock().ok().and_then(|slot| *slot),
            Instant::now(),
        )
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
        .args(["--request-v3", id])
        .creation_flags(0x08000000)
        .status()
        .ok()?
        .code()
}

fn launch(exe: &Path, id: &str) -> Option<()> {
    let setup = exe.with_file_name("StatFin-Sensors.exe");
    if setup.is_file() {
        let helper = PathBuf::from(std::env::var_os("ProgramFiles")?)
            .join(r"Hardware Monitor Sensors\CpuTemperature.exe");
        if helper.is_file() {
            match request(&helper, id)? {
                0 => return Some(()),
                1 | 7 => (),      // v2 helper or missing task
                _ => return None, // respect a disabled task
            }
        }
        return (install_sensors(&setup) && request(&helper, id) == Some(0)).then_some(());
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

fn connect() -> Option<File> {
    let exe = std::env::current_exe().ok()?;
    let id = format!("{:032x}", GUID::new().ok()?.to_u128());
    let name = HSTRING::from(format!(r"\\.\pipe\hwmon-{id}"));
    // SAFETY: single local input pipe with a unique name and default security.
    let handle = unsafe {
        CreateNamedPipeW(
            &name,
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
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
    launch(&exe, &id)?;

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
}

fn fan_rpm(value: &str) -> Option<u32> {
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
    Readings {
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
