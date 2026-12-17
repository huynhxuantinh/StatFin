use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE,
    PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

// From pdh.h. The default format caps percentages at 100, hiding boost clocks.
const PDH_FMT_NOCAP100: u32 = 0x8000;

pub(super) struct Clock {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    base_mhz: u32,
}

impl Clock {
    pub(super) fn new() -> Option<Self> {
        let base_mhz = nominal_mhz()?;
        let mut query = PDH_HQUERY::default();
        // SAFETY: null source selects live counters. The output handle is writable.
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != 0 {
            return None;
        }
        let mut clock = Self {
            query,
            counter: PDH_HCOUNTER::default(),
            base_mhz,
        };
        let path = w!(r"\Processor Information(_Total)\% Processor Performance");
        // SAFETY: the query is live, the path is nul-terminated and the output is writable.
        if unsafe { PdhAddEnglishCounterW(query, path, 0, &mut clock.counter) } != 0 {
            return None;
        }
        clock.collect()?;
        Some(clock)
    }

    fn collect(&mut self) -> Option<()> {
        // SAFETY: the query is owned by this instance and closed only in Drop.
        (unsafe { PdhCollectQueryData(self.query) } == 0).then_some(())
    }

    pub(super) fn ghz(&mut self) -> Option<f64> {
        self.collect()?;
        let mut value = PDH_FMT_COUNTERVALUE::default();
        let format = PDH_FMT(PDH_FMT_DOUBLE.0 | PDH_FMT_NOCAP100);
        // SAFETY: the counter belongs to our live query and value is writable.
        let status = unsafe { PdhGetFormattedCounterValue(self.counter, format, None, &mut value) };
        if status != 0 || !matches!(value.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA) {
            return None;
        }
        // SAFETY: the successful PDH_FMT_DOUBLE request initialized this union field.
        super::estimate_ghz(self.base_mhz, unsafe { value.Anonymous.doubleValue })
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        // SAFETY: closing the owned query once also frees its counters.
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

fn nominal_mhz() -> Option<u32> {
    let mut mhz = 0_u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: only a DWORD is accepted, and the buffer length matches the u32.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("~MHz"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut mhz).cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    (mhz > 0).then_some(mhz)
}
