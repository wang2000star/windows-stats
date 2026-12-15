//! Only sample process counters or local volumes while their panel is open.
//! Names remain in the active view, never in the history or settings file.
use crate::i18n::{Language, tr};
use crate::model::Metric;
use std::{
    collections::HashMap,
    ptr::{null, null_mut},
    sync::atomic::{AtomicU8, Ordering},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        Storage::FileSystem::*,
        System::{Diagnostics::ToolHelp::*, Performance::*},
    },
    core::w,
};

// Privacy checks use stable keys, never a translated label.
pub const IP_KEY: &str = "IPv4";
pub const MAC_KEY: &str = "MAC";
static PANEL: AtomicU8 = AtomicU8::new(CLOSED);
// Snapshot language, metric and layout together for the sampling thread.
const CHINESE: u8 = 0x40;
const METRIC_MASK: u8 = 0x3f;
const CLOSED: u8 = METRIC_MASK;
const EXTENDED: u8 = 0x80;
pub fn select(m: Option<Metric>, extended: bool) {
    let flag = if extended { EXTENDED } else { 0 };
    let language = if Language::current() == Language::Chinese {
        CHINESE
    } else {
        0
    };
    PANEL.store(
        m.map_or(CLOSED, |m| m as u8 | flag) | language,
        Ordering::Relaxed,
    );
}

pub(crate) fn process_names<T>(counts: &HashMap<u32, T>) -> HashMap<u32, String> {
    let mut result = HashMap::new();
    if counts.is_empty() {
        return result;
    }
    // A process snapshot supplies just the display name. Do not open other processes.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return result;
        }
        let mut p = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut p);
        while ok != 0 {
            if counts.contains_key(&p.th32ProcessID) {
                let name = String::from_utf16_lossy(
                    p.szExeFile.split(|&c| c == 0).next().unwrap_or_default(),
                );
                result.insert(
                    p.th32ProcessID,
                    name.strip_suffix(".exe").unwrap_or(&name).to_owned(),
                );
            }
            ok = Process32NextW(snap, &mut p);
        }
        CloseHandle(snap);
    }
    result
}

pub mod gateway;
pub(crate) mod gpu;
pub(crate) use system::interfaces;
mod network;
mod system;
#[cfg(not(feature = "store"))]
mod traffic;
#[derive(Clone, Default)]
pub struct TrafficReport {
    #[cfg(not(feature = "store"))]
    tick: u64,
    pub rows: Vec<(String, [f64; 2])>,
    pub partial: bool,
}
use crate::{
    hardware::{self, Rows},
    model::Sample,
};
#[cfg(test)]
pub(crate) use network::Network as NetworkDetails;
#[derive(Default, Clone)]
pub struct Details {
    pub language: Language,
    pub gpu: gpu::Summary,
    pub network: Option<network::Network>,
    pub extended: bool,
    pub metric: Option<Metric>,
    pub rows: Rows,
    pub extra: Rows,
    pub io: Rows,
}
impl Details {
    // Both sensors and the panel reader use the same selection for a tick.
    pub fn current() -> Self {
        let id = PANEL.load(Ordering::Relaxed);
        Self {
            metric: crate::model::ALL.get((id & METRIC_MASK) as usize).copied(),
            language: if id & CHINESE != 0 {
                Language::Chinese
            } else {
                Language::English
            },
            extended: id & EXTENDED != 0,
            ..Default::default()
        }
    }
    pub fn showing(&self, m: Metric) -> bool {
        self.extended && self.metric == Some(m)
    }
}
#[derive(Default)]
pub struct Reader {
    #[cfg(not(feature = "store"))]
    traffic: Option<traffic::Reader>,
    processes: Option<ProcessCounter>,
    drives: Option<(Instant, Rows)>,
    health: Option<(Instant, Rows)>,
    battery: Option<(Instant, Rows)>,
    groups: Option<system::CpuGroups>,
}
fn cached(slot: &mut Option<(Instant, Rows)>, seconds: u64, read: impl FnOnce() -> Rows) -> Rows {
    if let Some((t, rows)) = slot {
        if t.elapsed() < Duration::from_secs(seconds) {
            return rows.clone();
        }
    }
    let rows = read();
    *slot = Some((Instant::now(), rows.clone()));
    rows
}
impl Reader {
    pub fn read(&mut self, sample: &Sample, mut info: Details) -> Details {
        let metric = info.metric;
        let extended = info.extended;
        #[cfg(not(feature = "store"))]
        if !info.showing(Metric::Network) || !crate::thermal::enabled() {
            self.traffic = None;
        }
        if matches!(metric, Some(Metric::Cpu | Metric::Memory))
            || (extended && metric == Some(Metric::Disk))
        {
            if self.processes.as_ref().map(|p| p.metric) != metric {
                self.processes = metric.and_then(ProcessCounter::open);
            }
            if let Some(p) = &mut self.processes {
                if metric == Some(Metric::Disk) {
                    info.io = p.collect();
                } else {
                    info.rows = p.collect();
                }
            }
        } else {
            self.processes = None;
        }
        if metric == Some(Metric::Disk) {
            info.rows = cached(&mut self.drives, 10, volumes);
        }
        if !extended {
            return info;
        }
        info.extra = match metric {
            Some(Metric::Cpu) => self
                .groups
                .get_or_insert_with(system::CpuGroups::load)
                .rows(sample),
            Some(Metric::Memory) => {
                let mut memory = system::page_files();
                let compression = self.processes.as_ref().and_then(|p| p.compression);
                memory.push((
                    tr("Compression", "压缩进程驻留").into(),
                    compression.map_or_else(|| "—".into(), size),
                ));
                memory.push((
                    tr("Low memory", "低内存警报").into(),
                    system::low_memory().into(),
                ));
                memory
            }
            Some(Metric::Battery) => cached(&mut self.battery, 3, hardware::battery),
            Some(Metric::Network) => {
                #[cfg(feature = "store")]
                let rates = None;
                #[cfg(not(feature = "store"))]
                let rates = if crate::thermal::enabled() {
                    self.traffic.get_or_insert_default().poll()
                } else {
                    None
                };
                let mut n = network::read(rates);
                info.rows = std::mem::take(&mut n.processes);
                info.network = Some(n);
                return info;
            }
            Some(Metric::Gpu) => return info,
            Some(Metric::Disk) => cached(&mut self.health, 30, hardware::disks),
            _ => vec![],
        };
        info
    }
}
pub fn size(bytes: f64) -> String {
    let mut n = bytes;
    let mut i = 0;
    while n >= 1024. && i < 4 {
        n /= 1024.;
        i += 1;
    }
    format!("{n:.1} {}", ["B", "KiB", "MiB", "GiB", "TiB"][i])
}
fn volumes() -> Vec<(String, String)> {
    let mut rows = Vec::new();
    // SAFETY: each root is a NUL-terminated drive path. Only query fixed volumes.
    unsafe {
        let drives = GetLogicalDrives();
        for i in 0..26 {
            if drives & (1 << i) == 0 {
                continue;
            }
            let letter = b'A' + i;
            let path = [letter as u16, 58, 92, 0];
            let mut available = 0;
            let mut total = 0;
            if GetDriveTypeW(path.as_ptr()) == 3
                && GetDiskFreeSpaceExW(path.as_ptr(), &mut available, &mut total, null_mut()) != 0
            {
                rows.push((
                    format!("{}:", letter as char),
                    format!("{}  /  {}", size(available as f64), size(total as f64)),
                ));
            }
        }
    }
    rows
}

struct ProcessCounter {
    compression: Option<f64>,
    metric: Metric,
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    buf: Vec<u64>,
}
impl Drop for ProcessCounter {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
fn base_name(name: &str) -> &str {
    if let Some((base, index)) = name.rsplit_once('#') {
        if index.parse::<u32>().is_ok() {
            return base;
        }
    }
    name
}
impl ProcessCounter {
    fn open(metric: Metric) -> Option<Self> {
        let mut query = null_mut();
        // SAFETY: query exclusively owns the counter, also on error via Drop.
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut query) != 0 {
                return None;
            }
            let mut p = Self {
                compression: None,
                metric,
                query,
                counter: null_mut(),
                buf: vec![],
            };
            let path = if metric == Metric::Cpu {
                w!("\\Process(*)\\% Processor Time")
            } else if metric == Metric::Disk {
                w!("\\Process(*)\\IO Data Bytes/sec")
            } else {
                w!("\\Process(*)\\Working Set - Private")
            };
            if PdhAddEnglishCounterW(query, path, 0, &mut p.counter) != 0 {
                return None;
            }
            Some(p)
        }
    }
    fn collect(&mut self) -> Vec<(String, String)> {
        self.compression = None;
        let mut bytes = (self.buf.len() * 8) as u32;
        let mut count = 0;
        let mut sums = HashMap::new();
        // SAFETY: PDH writes its records and all name strings into this aligned
        // allocation. Bound every read by the allocation before decoding.
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return vec![];
            }
            let fmt = PDH_FMT_DOUBLE | 0x8000; // PDH_FMT_NOCAP100, CPU may use multiple cores.
            let mut status = PdhGetFormattedCounterArrayW(
                self.counter,
                fmt,
                &mut bytes,
                &mut count,
                if self.buf.is_empty() {
                    null_mut()
                } else {
                    self.buf.as_mut_ptr().cast()
                },
            );
            if status == PDH_MORE_DATA && bytes < 8 * 1024 * 1024 {
                self.buf.resize(bytes.div_ceil(8) as usize + 512, 0);
                bytes = (self.buf.len() * 8) as u32;
                status = PdhGetFormattedCounterArrayW(
                    self.counter,
                    fmt,
                    &mut bytes,
                    &mut count,
                    self.buf.as_mut_ptr().cast(),
                );
            }
            if status != 0
                || count == 0
                || count as usize > self.buf.len() * 8 / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()
            {
                return vec![];
            }
            let data = std::slice::from_raw_parts(
                self.buf.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
                count as usize,
            );
            let start = self.buf.as_ptr() as usize;
            let end = start + self.buf.len() * 8;
            for item in data {
                let p = item.szName as usize;
                if p < start || p >= end || p % 2 != 0 || item.FmtValue.CStatus > 1 {
                    continue;
                }
                let val = item.FmtValue.Anonymous.doubleValue;
                if !val.is_finite() || val <= 0. {
                    continue;
                }
                let tail = std::slice::from_raw_parts(item.szName, ((end - p) / 2).min(512));
                let Some(n) = tail.iter().position(|v| *v == 0) else {
                    continue;
                };
                let name = String::from_utf16_lossy(&tail[..n]);
                let base = base_name(&name);
                if base.is_empty() || matches!(base, "Idle" | "_Total") {
                    continue;
                }
                if let Some(sum) = sums.get_mut(base) {
                    *sum += val;
                } else {
                    sums.insert(base.to_owned(), val);
                }
            }
        }
        if self.metric == Metric::Memory {
            // This process's private working set is not the uncompressed data size.
            self.compression = sums.get("Memory Compression").copied();
        }
        let cores = std::thread::available_parallelism().map_or(1, usize::from) as f64;
        let mut rows: Vec<_> = sums.into_iter().collect();
        let ranking =
            |a: &(String, f64), b: &(String, f64)| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0));
        if rows.len() > 5 {
            rows.select_nth_unstable_by(5, ranking);
            rows.truncate(5);
        }
        rows.sort_unstable_by(ranking);
        rows.into_iter()
            .map(|(name, v)| {
                (
                    name,
                    if self.metric == Metric::Cpu {
                        format!("{:.1}%", (v / cores).min(100.))
                    } else if self.metric == Metric::Disk {
                        crate::model::value(Metric::Disk, Some(v), false)
                    } else {
                        size(v)
                    },
                )
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn process_instance_suffix() {
        assert_eq!(base_name("Editor#17"), "Editor");
        assert_eq!(base_name("C#"), "C#");
    }
    #[test]
    fn binary_units() {
        assert_eq!(size(2. * 1024. * 1024. * 1024.), "2.0 GiB");
    }
}

#[cfg(test)]
#[test]
fn sampler_inherits_panel_language_and_layout() {
    for language in [Language::Chinese, Language::English] {
        language.activate();
        for metric in crate::model::ALL {
            for extended in [false, true] {
                select(Some(metric), extended);
                let panel = Details::current();
                assert_eq!(panel.language, language);
                assert_eq!(panel.metric, Some(metric));
                assert_eq!(panel.extended, extended);
            }
        }
        select(None, false);
        assert_eq!(Details::current().metric, None);
    }
}
