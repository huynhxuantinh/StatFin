use sysinfo::{MemoryRefreshKind, System};

pub(crate) struct MemoryMonitor {
    installed: Option<u64>,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct MemorySample {
    pub used: u64,
    pub total: u64,
}

impl MemorySample {
    pub fn gib_strings(&self) -> (String, String) {
        const GIB: u64 = 1 << 30;
        let used = self.used as f64 / GIB as f64;
        let total = self.total as f64 / GIB as f64;
        let precision = usize::from(!self.total.is_multiple_of(GIB));
        (format!("{used:.1}"), format!("{total:.precision$}"))
    }
}

impl MemoryMonitor {
    pub fn new() -> Self {
        Self {
            installed: installed_bytes(),
        }
    }

    pub fn sample(&self, system: &mut System) -> Option<MemorySample> {
        system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        from_bytes(
            system.total_memory(),
            system.available_memory(),
            self.installed,
        )
    }
}

fn from_bytes(usable: u64, available: u64, installed: Option<u64>) -> Option<MemorySample> {
    if usable == 0 {
        return None;
    }
    // Hardware-reserved RAM counts towards capacity but is unavailable to the OS.
    let used = usable.checked_sub(available)?;
    let total = installed.filter(|&size| size >= usable).unwrap_or(usable);
    Some(MemorySample { used, total })
}

#[cfg(windows)]
fn installed_bytes() -> Option<u64> {
    use windows::Win32::System::SystemInformation::GetPhysicallyInstalledSystemMemory;
    let mut kib = 0;
    // SAFETY: the API writes one u64 to this valid, writable output parameter.
    unsafe { GetPhysicallyInstalledSystemMemory(&mut kib) }.ok()?;
    kib.checked_mul(1024)
}

#[cfg(not(windows))]
fn installed_bytes() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    #[test]
    fn excludes_hardware_reservations_from_usage() {
        let sample = from_bytes(15 * GIB, 6 * GIB, Some(16 * GIB));
        assert_eq!(
            sample,
            Some(MemorySample {
                used: 9 * GIB,
                total: 16 * GIB
            })
        );
    }

    #[test]
    fn falls_back_to_usable_capacity_for_missing_or_invalid_install_data() {
        for installed in [None, Some(0), Some(8 * GIB)] {
            assert_eq!(
                from_bytes(15 * GIB, 0, installed),
                Some(MemorySample {
                    used: 15 * GIB,
                    total: 15 * GIB
                })
            );
        }
    }

    #[test]
    fn distinguishes_no_usage_from_invalid_counters() {
        assert_eq!(
            from_bytes(GIB, GIB, None),
            Some(MemorySample {
                used: 0,
                total: GIB
            })
        );
        assert_eq!(from_bytes(0, 0, Some(GIB)), None);
        assert_eq!(from_bytes(GIB, GIB + 1, None), None);
    }
}
