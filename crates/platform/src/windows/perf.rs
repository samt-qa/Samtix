//! Live system load through the Performance Data Helper (PDH), the same
//! counters Task Manager and `perfmon` read. No administrator rights needed.

use ::windows::Win32::System::Performance::{
    PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
    PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use ::windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use ::windows::core::{HSTRING, PCWSTR};

use crate::perf::Sample;

const CPU: [&str; 2] = [
    // Matches Task Manager (frequency-aware); not on older Windows.
    "\\Processor Information(_Total)\\% Processor Utility",
    "\\Processor(_Total)\\% Processor Time",
];
const NET_RX: &str = "\\Network Interface(*)\\Bytes Received/sec";
const NET_TX: &str = "\\Network Interface(*)\\Bytes Sent/sec";
const GPU: &str = "\\GPU Engine(*)\\Utilization Percentage";
const DISK_IDLE: &str = "\\PhysicalDisk(_Total)\\% Idle Time";

pub struct Sampler {
    query: PDH_HQUERY,
    cpu: Option<PDH_HCOUNTER>,
    net_rx: Option<PDH_HCOUNTER>,
    net_tx: Option<PDH_HCOUNTER>,
    gpu: Option<PDH_HCOUNTER>,
    disk_idle: Option<PDH_HCOUNTER>,
}

// SAFETY: PDH handles are plain process-wide handles; the sampler is used
// from one thread at a time (`&mut self`).
unsafe impl Send for Sampler {}

impl std::fmt::Debug for Sampler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sampler").finish_non_exhaustive()
    }
}

fn add(query: PDH_HQUERY, path: &str) -> Option<PDH_HCOUNTER> {
    let mut counter = PDH_HCOUNTER::default();
    let path = HSTRING::from(path);
    // SAFETY: valid query handle, NUL-terminated path, out pointer to a local.
    let status = unsafe { PdhAddEnglishCounterW(query, &path, 0, &mut counter) };
    (status == 0).then_some(counter)
}

fn value(counter: PDH_HCOUNTER) -> Option<f64> {
    let mut v = PDH_FMT_COUNTERVALUE::default();
    // SAFETY: counter belongs to the open query; `v` is a local out value.
    let status = unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &mut v) };
    if status != 0 || v.CStatus != PDH_CSTATUS_VALID_DATA {
        return None;
    }
    // SAFETY: PDH_FMT_DOUBLE fills the `doubleValue` member.
    Some(unsafe { v.Anonymous.doubleValue })
}

/// (instance name, value) of every instance of a wildcard counter.
fn values(counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
    let mut size = 0u32;
    let mut count = 0u32;
    // SAFETY: size query: no buffer, out pointers to locals.
    let status = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None)
    };
    if status != PDH_MORE_DATA || size == 0 {
        return (status == 0).then(Vec::new);
    }
    // The items are followed by their names in the same buffer; allocate as
    // items so the start is aligned.
    let item = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    let mut buf = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); (size as usize).div_ceil(item)];
    // SAFETY: `buf` holds at least `size` bytes, as PDH asked for.
    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut size,
            &mut count,
            Some(buf.as_mut_ptr()),
        )
    };
    if status != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(count as usize);
    for it in buf.iter().take(count as usize) {
        if it.FmtValue.CStatus != PDH_CSTATUS_VALID_DATA {
            continue;
        }
        // SAFETY: `szName` points into `buf` (NUL-terminated); PDH_FMT_DOUBLE
        // fills `doubleValue`.
        let (name, v) = unsafe {
            (
                PCWSTR(it.szName.0).to_string().unwrap_or_default(),
                it.FmtValue.Anonymous.doubleValue,
            )
        };
        out.push((name, v));
    }
    Some(out)
}

fn memory() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `m` is a local with `dwLength` set, as the API requires.
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() {
        return (0, 0);
    }
    (
        m.ullTotalPhys.saturating_sub(m.ullAvailPhys),
        m.ullTotalPhys,
    )
}

impl Sampler {
    pub fn new() -> crate::Result<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: no data source (live counters); out pointer to a local.
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        if status != 0 {
            return Err(crate::PlatformError::Os(format!(
                "PdhOpenQuery failed ({status:#x})"
            )));
        }
        let s = Self {
            query,
            cpu: CPU.iter().find_map(|p| add(query, p)),
            net_rx: add(query, NET_RX),
            net_tx: add(query, NET_TX),
            gpu: add(query, GPU),
            disk_idle: add(query, DISK_IDLE),
        };
        // Rate counters need two collections; the first one primes them.
        // SAFETY: open query handle.
        unsafe { PdhCollectQueryData(query) };
        Ok(s)
    }

    pub fn sample(&mut self) -> Sample {
        // SAFETY: open query handle.
        unsafe { PdhCollectQueryData(self.query) };
        let (mem_used, mem_total) = memory();
        let sum = |c: Option<PDH_HCOUNTER>| {
            c.and_then(values)
                .map(|v| v.iter().map(|(_, x)| x).sum::<f64>())
        };
        Sample {
            cpu: self.cpu.and_then(value).map(|v| v.clamp(0.0, 100.0)),
            mem_used,
            mem_total,
            net_rx: sum(self.net_rx),
            net_tx: sum(self.net_tx),
            gpu: self.gpu.and_then(values).map(|v| crate::perf::gpu_busy(&v)),
            disk: self
                .disk_idle
                .and_then(value)
                .map(|idle| (100.0 - idle).clamp(0.0, 100.0)),
        }
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        // SAFETY: the query was opened in `new` and is closed once.
        unsafe { PdhCloseQuery(self.query) };
    }
}
