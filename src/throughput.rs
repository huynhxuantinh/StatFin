use crate::Throughput;
use crate::fields::*;
use std::{
    ptr::{null, null_mut},
    time::Instant,
};
use windows::Win32::System::Performance::*;
use windows::core::PCWSTR;
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
    Storage::FileSystem::*,
    System::{IO::DeviceIoControl, Ioctl::*},
};

pub(crate) struct Sampler {
    disk: Option<Disks>,
    network: Option<(Instant, Vec<Link>)>,
    volumes: u32,
    fields: u16,
}

impl Sampler {
    pub fn new(fields: u16) -> Self {
        let mut sampler = Self {
            disk: None,
            network: None,
            volumes: 0,
            fields: 0,
        };
        sampler.sample(fields);
        sampler
    }

    pub fn sample(&mut self, fields: u16) -> Throughput {
        let mut result = Throughput::default();
        let changed = self.fields ^ fields;
        self.fields = fields;
        let disk = fields & (READ | WRITE);
        if disk == 0 {
            self.disk = None;
        } else {
            // SAFETY: no input or pointers.
            let volumes = unsafe { GetLogicalDrives() };
            if volumes != self.volumes || changed & (READ | WRITE) != 0 {
                self.volumes = volumes;
                self.disk = Disks::new(volumes, disk);
            } else if let Some([read, write]) = self.disk.as_mut().and_then(Disks::sample) {
                result.disk_read = (fields & READ != 0).then_some(read);
                result.disk_write = (fields & WRITE != 0).then_some(write);
            }
        }
        let current = if fields & (DOWN | UP) != 0 {
            links(fields)
        } else {
            None
        };
        if let (Some((start, old)), Some((end, new))) = (&self.network, &current)
            && let Some([rx, tx]) = rates(old, new, end.duration_since(*start).as_secs_f64())
        {
            result.download = (fields & DOWN != 0 && changed & DOWN == 0).then_some(rx);
            result.upload = (fields & UP != 0 && changed & UP == 0).then_some(tx);
        }
        self.network = current;
        result
    }
}

struct Link {
    id: u64,
    rx: u64,
    tx: u64,
}

fn rates(old: &[Link], new: &[Link], seconds: f64) -> Option<[f64; 2]> {
    if seconds <= 0.0 {
        return None;
    }
    let mut total = None;
    for link in new {
        let Some(prev) = old.iter().find(|p| p.id == link.id) else {
            continue;
        };
        if let (Some(rx), Some(tx)) = (link.rx.checked_sub(prev.rx), link.tx.checked_sub(prev.tx)) {
            let sum = total.get_or_insert([0., 0.]);
            sum[0] += rx as f64 / seconds;
            sum[1] += tx as f64 / seconds;
        }
    }
    total
}

fn links(fields: u16) -> Option<(Instant, Vec<Link>)> {
    let mut table = null_mut();
    // SAFETY: GetIfTable2 allocates NumEntries contiguous rows. Copy the counters
    // before releasing the table, including when no adapters are connected.
    unsafe {
        if GetIfTable2(&mut table) != 0 {
            return None;
        }
        let rows = std::slice::from_raw_parts(
            std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(),
            (*table).NumEntries as usize,
        );
        let links = rows
            .iter()
            // HardwareInterface is the first bit. Exclude tunnels and virtual copies.
            .filter(|row| {
                row.OperStatus == IfOperStatusUp
                    && row.InterfaceAndOperStatusFlags._bitfield & 1 != 0
            })
            .map(|row| Link {
                id: row.InterfaceLuid.Value,
                rx: if fields & DOWN != 0 { row.InOctets } else { 0 },
                tx: if fields & UP != 0 { row.OutOctets } else { 0 },
            })
            .collect();
        FreeMibTable(table.cast());
        Some((Instant::now(), links))
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(crate) fn has_ssd() -> bool {
    // SAFETY: returns the drive bitmask without dereferencing any pointers.
    let drives = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .any(|(i, c)| drives & (1 << i) != 0 && is_ssd(c))
}

fn is_ssd(letter: char) -> bool {
    let root = wide(&format!(r"{letter}:\"));
    let path = wide(&format!(r"\\.\{letter}:"));
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        ..Default::default()
    };
    let mut result = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let mut size = 0;
    // SAFETY: both paths are terminated. The volume handle has no data access,
    // and the buffers match the storage property request.
    unsafe {
        if GetDriveTypeW(root.as_ptr()) != 3 {
            return false;
        } // DRIVE_FIXED
        let handle = CreateFileW(
            path.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return false;
        }
        let ok = DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            (&raw mut result).cast(),
            size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
            &mut size,
            null_mut(),
        );
        CloseHandle(handle);
        ok != 0
            && size as usize >= size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>()
            && !result.IncursSeekPenalty
    }
}

struct Disks {
    query: PDH_HQUERY,
    counters: Vec<(usize, PDH_HCOUNTER)>,
}
impl Disks {
    fn new(volumes: u32, fields: u16) -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: create a live query and retain ownership until Drop.
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != 0 {
            return None;
        }
        let mut disks = Self {
            query,
            counters: Vec::new(),
        };
        for (i, letter) in ('A'..='Z').enumerate() {
            if volumes & (1 << i) == 0 || !is_ssd(letter) {
                continue;
            }
            for (i, (flag, action)) in [(READ, "Read"), (WRITE, "Write")].into_iter().enumerate() {
                if fields & flag == 0 {
                    continue;
                }
                let mut counter = PDH_HCOUNTER::default();
                let path = wide(&format!(r"\LogicalDisk({letter}:)\Disk {action} Bytes/sec"));
                // SAFETY: path is terminated and the output handle is writable.
                if unsafe { PdhAddEnglishCounterW(query, PCWSTR(path.as_ptr()), 0, &mut counter) }
                    != 0
                {
                    return None;
                }
                disks.counters.push((i, counter));
            }
        }
        // SAFETY: prime rate counters before the first one-second interval.
        if disks.counters.is_empty() || unsafe { PdhCollectQueryData(query) } != 0 {
            return None;
        }
        Some(disks)
    }
    fn sample(&mut self) -> Option<[f64; 2]> {
        // SAFETY: the query owns all counter handles and the format selects doubleValue.
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let mut total = [0., 0.];
            for (index, counter) in &self.counters {
                let mut value = PDH_FMT_COUNTERVALUE::default();
                if PdhGetFormattedCounterValue(*counter, PDH_FMT_DOUBLE, None, &mut value) != 0
                    || !matches!(value.CStatus, PDH_CSTATUS_NEW_DATA | PDH_CSTATUS_VALID_DATA)
                {
                    return None;
                }
                total[*index] += value.Anonymous.doubleValue;
            }
            Some(total)
        }
    }
}
impl Drop for Disks {
    fn drop(&mut self) {
        // SAFETY: this instance uniquely owns the query.
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_and_reactivated_counters_have_no_stale_rates() {
        let mut sampler = Sampler::new(0);
        assert!(sampler.disk.is_none() && sampler.network.is_none());
        assert_eq!(sampler.sample(DOWN), Throughput::default());
        assert!(sampler.sample(DOWN).upload.is_none());
        assert_eq!(sampler.sample(UP), Throughput::default());
        assert_eq!(sampler.sample(0), Throughput::default());
        assert!(sampler.disk.is_none() && sampler.network.is_none());
    }

    #[test]
    fn network_resets_and_new_links_do_not_spike() {
        let old = [
            Link {
                id: 1,
                rx: 50,
                tx: 20,
            },
            Link {
                id: 2,
                rx: 100,
                tx: 120,
            },
        ];
        let new = [
            Link {
                id: 2,
                rx: 5,
                tx: 4,
            },
            Link {
                id: 3,
                rx: 9000,
                tx: 700,
            },
            Link {
                id: 1,
                rx: 250,
                tx: 120,
            },
        ];
        assert_eq!(rates(&old, &new, 2.), Some([100., 50.]));
        assert_eq!(rates(&old, &new[..2], 1.), None);
        assert_eq!(rates(&old, &old, 1.), Some([0., 0.]));
    }
}
