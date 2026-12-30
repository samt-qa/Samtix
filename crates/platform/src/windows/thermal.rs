//! Graphics card and disk temperatures without a kernel driver.
//!
//! - Cards: `D3DKMTQueryAdapterInfo(ADAPTERPERFDATA)`, where Task Manager
//!   gets its GPU temperature. It works for any vendor whose driver fills it
//!   in and loads no vendor library.
//! - Disks: `IOCTL_STORAGE_QUERY_PROPERTY` on a handle opened with no access
//!   rights, which needs no administrator. NVMe disks also give their health
//!   log (life used).

use std::ffi::c_void;
use std::mem::offset_of;

use ::windows::Wdk::Graphics::Direct3D::{
    D3DKMT_ADAPTER_PERFDATA, D3DKMT_ADAPTERINFO, D3DKMT_ADAPTERREGISTRYINFO, D3DKMT_CLOSEADAPTER,
    D3DKMT_ENUMADAPTERS2, D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter, D3DKMTEnumAdapters2,
    D3DKMTQueryAdapterInfo, KMTQAITYPE_ADAPTERPERFDATA, KMTQAITYPE_ADAPTERREGISTRYINFO,
    KMTQUERYADAPTERINFOTYPE,
};
use ::windows::Win32::Foundation::{CloseHandle, HANDLE};
use ::windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use ::windows::Win32::System::IO::DeviceIoControl;
use ::windows::Win32::System::Ioctl::{
    DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, NVMeDataTypeLogPage,
    PropertyStandardQuery, ProtocolTypeNvme, STORAGE_PROPERTY_ID, STORAGE_PROPERTY_QUERY,
    STORAGE_PROTOCOL_SPECIFIC_DATA, STORAGE_TEMPERATURE_DATA_DESCRIPTOR, STORAGE_TEMPERATURE_INFO,
    StorageDeviceProtocolSpecificProperty, StorageDeviceSeekPenaltyProperty,
    StorageDeviceTemperatureProperty,
};
use ::windows::core::HSTRING;

use crate::thermal::{DiskReading, GpuReading, plausible};

/// Windows numbers disks from 0 and may leave gaps when one is unplugged.
const MAX_DISKS: u32 = 32;
/// More adapters than any PC has (each remote or virtual display adds one).
const MAX_ADAPTERS: usize = 64;

// ---------------------------------------------------------------------------
// Graphics cards
// ---------------------------------------------------------------------------

struct Adapter(u32);

impl Drop for Adapter {
    fn drop(&mut self) {
        let close = D3DKMT_CLOSEADAPTER { hAdapter: self.0 };
        // SAFETY: a handle opened by D3DKMTEnumAdapters2, closed once.
        let _ = unsafe { D3DKMTCloseAdapter(&close) };
    }
}

impl Adapter {
    /// Fill `data` with the `kind` structure; `T` must be the plain C
    /// structure documented for `kind`.
    fn query<T>(&self, kind: KMTQUERYADAPTERINFOTYPE, data: &mut T) -> bool {
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.0,
            Type: kind,
            pPrivateDriverData: std::ptr::from_mut(data).cast::<c_void>(),
            PrivateDriverDataSize: size_of::<T>() as u32,
        };
        // SAFETY: open adapter; the buffer is `data`, with its exact size.
        unsafe { D3DKMTQueryAdapterInfo(&mut q) }.is_ok()
    }
}

/// Every graphics card that reports at least one reading.
pub fn gpus() -> Vec<GpuReading> {
    let mut infos = vec![D3DKMT_ADAPTERINFO::default(); MAX_ADAPTERS];
    let mut list = D3DKMT_ENUMADAPTERS2 {
        NumAdapters: MAX_ADAPTERS as u32,
        pAdapters: infos.as_mut_ptr(),
    };
    // SAFETY: `infos` has room for `NumAdapters` entries and outlives the call.
    if unsafe { D3DKMTEnumAdapters2(&mut list) }.is_err() {
        return Vec::new();
    }
    infos.truncate(list.NumAdapters as usize);
    let adapters: Vec<Adapter> = infos.iter().map(|i| Adapter(i.hAdapter)).collect();
    let mut out: Vec<GpuReading> = Vec::new();
    for a in &adapters {
        let mut perf = D3DKMT_ADAPTER_PERFDATA::default();
        if !a.query(KMTQAITYPE_ADAPTERPERFDATA, &mut perf) {
            continue;
        }
        let mut r = GpuReading {
            name: String::new(),
            // Tenths of a degree.
            celsius: plausible(f64::from(perf.Temperature) / 10.0),
            fan_rpm: (perf.FanRPM > 0).then_some(perf.FanRPM),
            // Tenths of a percent.
            power_percent: (perf.Power > 0).then(|| f64::from(perf.Power) / 10.0),
        };
        if r == GpuReading::default() {
            continue;
        }
        let mut reg = D3DKMT_ADAPTERREGISTRYINFO::default();
        if a.query(KMTQAITYPE_ADAPTERREGISTRYINFO, &mut reg) {
            let s = &reg.AdapterString;
            let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
            r.name = String::from_utf16_lossy(&s[..end]).trim().to_owned();
        }
        out.push(r);
    }
    out
}

// ---------------------------------------------------------------------------
// Disks
// ---------------------------------------------------------------------------

struct Disk(HANDLE);

impl Drop for Disk {
    fn drop(&mut self) {
        // SAFETY: opened by `Disk::open`, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Disk {
    /// Open for questions only: no read or write access is asked for, so no
    /// administrator rights are needed and nothing on the disk is reachable.
    fn open(index: u32) -> Option<Self> {
        let path = HSTRING::from(format!(r"\\.\PhysicalDrive{index}"));
        // SAFETY: NUL-terminated path; no security attributes or template.
        unsafe {
            CreateFileW(
                &path,
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .ok()
        .map(Self)
    }

    /// The answer to a property question, `None` if the disk has none.
    fn ask(&self, property: STORAGE_PROPERTY_ID, extra: &[u8], room: usize) -> Option<Vec<u8>> {
        let at = offset_of!(STORAGE_PROPERTY_QUERY, AdditionalParameters);
        let mut input = vec![0u8; (at + extra.len()).max(size_of::<STORAGE_PROPERTY_QUERY>())];
        input[..4].copy_from_slice(&property.0.to_le_bytes());
        input[4..8].copy_from_slice(&PropertyStandardQuery.0.to_le_bytes());
        input[at..at + extra.len()].copy_from_slice(extra);
        let mut out = vec![0u8; room];
        let mut got = 0u32;
        // SAFETY: both buffers are live for the call and passed with their
        // sizes; `got` is a local out value; the handle is synchronous.
        unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_STORAGE_QUERY_PROPERTY,
                Some(input.as_ptr().cast()),
                input.len() as u32,
                Some(out.as_mut_ptr().cast()),
                out.len() as u32,
                Some(&mut got),
                None,
            )
        }
        .ok()?;
        out.truncate(got as usize);
        Some(out)
    }

    fn spinning(&self) -> bool {
        let at = offset_of!(DEVICE_SEEK_PENALTY_DESCRIPTOR, IncursSeekPenalty);
        self.ask(StorageDeviceSeekPenaltyProperty, &[], 64)
            .and_then(|d| d.get(at).copied())
            // Unknown: treat it as a hard disk and leave it alone.
            .is_none_or(|v| v != 0)
    }

    fn celsius(&self) -> Option<f64> {
        parse_temperature(&self.ask(StorageDeviceTemperatureProperty, &[], 512)?)
    }

    /// The NVMe SMART / health log (page 2).
    fn nvme_health(&self) -> Option<Vec<u8>> {
        let head = size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>();
        let mut q = Vec::with_capacity(head);
        for v in [
            ProtocolTypeNvme.0 as u32,
            NVMeDataTypeLogPage.0 as u32,
            NVME_HEALTH_LOG,
            0,
            head as u32,
            NVME_HEALTH_LEN as u32,
            0,
            0,
            0,
            0,
        ] {
            q.extend_from_slice(&v.to_le_bytes());
        }
        // The answer: version and size, the same header, then the log.
        let d = self.ask(
            StorageDeviceProtocolSpecificProperty,
            &q,
            8 + head + NVME_HEALTH_LEN,
        )?;
        let field = |i: usize| -> Option<usize> {
            let b = d.get(8 + i * 4..12 + i * 4)?;
            Some(u32::from_le_bytes(b.try_into().ok()?) as usize)
        };
        let (start, len) = (8usize.checked_add(field(4)?)?, field(5)?);
        if len < NVME_HEALTH_LEN {
            return None;
        }
        d.get(start..start.checked_add(NVME_HEALTH_LEN)?)
            .map(<[u8]>::to_vec)
    }
}

const NVME_HEALTH_LOG: u32 = 2;
const NVME_HEALTH_LEN: usize = 512;

/// The hottest sensor in a `STORAGE_TEMPERATURE_DATA_DESCRIPTOR`.
fn parse_temperature(d: &[u8]) -> Option<f64> {
    let short = |at: usize| -> Option<i16> {
        Some(i16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
    };
    let count = short(offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, InfoCount))?;
    let first = offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, TemperatureInfo)
        + offset_of!(STORAGE_TEMPERATURE_INFO, Temperature);
    crate::thermal::hottest(
        (0..usize::try_from(count).ok()?)
            .map_while(|i| short(first + i * size_of::<STORAGE_TEMPERATURE_INFO>()))
            .map(|v| plausible(f64::from(v))),
    )
}

/// (temperature, life used) from the NVMe health log.
fn parse_nvme_health(log: &[u8]) -> (Option<f64>, Option<u8>) {
    let kelvin = log
        .get(1..3)
        .map(|b| f64::from(u16::from_le_bytes([b[0], b[1]])));
    (
        kelvin.and_then(|k| plausible(k - 273.0)),
        log.get(5).copied(),
    )
}

/// Every disk that reports at least one reading. Hard disks only when
/// `spinning` is set.
pub fn disks(spinning: bool) -> Vec<DiskReading> {
    (0..MAX_DISKS)
        .filter_map(|index| Some((index, Disk::open(index)?)))
        .filter(|(_, d)| spinning || !d.spinning())
        .filter_map(|(index, d)| {
            let (log_celsius, life_used) = d
                .nvme_health()
                .map_or((None, None), |log| parse_nvme_health(&log));
            let celsius = log_celsius.or_else(|| d.celsius());
            (celsius.is_some() || life_used.is_some()).then_some(DiskReading {
                index,
                celsius,
                life_used,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hottest_disk_sensor_wins_and_short_answers_are_safe() {
        let step = size_of::<STORAGE_TEMPERATURE_INFO>();
        let first = offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, TemperatureInfo);
        let mut d = vec![0u8; first + 2 * step];
        d[12..14].copy_from_slice(&2i16.to_le_bytes());
        for (i, v) in [41i16, 55].into_iter().enumerate() {
            let at = first + i * step + 2;
            d[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
        assert_eq!(parse_temperature(&d), Some(55.0));
        // Claims more sensors than it sent.
        d[12..14].copy_from_slice(&500i16.to_le_bytes());
        assert_eq!(parse_temperature(&d), Some(55.0));
        d[12..14].copy_from_slice(&(-1i16).to_le_bytes());
        assert_eq!(parse_temperature(&d), None);
        assert_eq!(parse_temperature(&d[..5]), None);
    }

    #[test]
    fn nvme_log_gives_celsius_and_life_used() {
        let mut log = vec![0u8; NVME_HEALTH_LEN];
        log[1..3].copy_from_slice(&315u16.to_le_bytes());
        log[5] = 7;
        assert_eq!(parse_nvme_health(&log), (Some(42.0), Some(7)));
        assert_eq!(parse_nvme_health(&[]), (None, None));
    }
}
