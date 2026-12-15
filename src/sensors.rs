//! Windows counters live entirely on the sampler thread. No UI handles cross threads.
mod averages;
use crate::details::{Details, gpu};
use crate::model::{Drive, Metric, Performance, Power as BatteryReading, Sample, Settings, Style};
use std::{
    collections::HashMap,
    ptr::{null, null_mut},
    sync::atomic::{AtomicU8, Ordering},
    time::{Duration, Instant},
};

use windows_sys::{
    Wdk::System::SystemInformation::{
        NtQuerySystemInformation, SystemProcessorPerformanceInformation,
    },
    Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION,
};
use windows_sys::{
    Win32::{
        Foundation::FILETIME,
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{Performance::*, SystemInformation::*, Threading::GetSystemTimes},
        System::{
            Power::{
                CallNtPowerInformation, GetSystemPowerStatus, PROCESSOR_POWER_INFORMATION,
                ProcessorInformation, SYSTEM_BATTERY_STATE, SYSTEM_POWER_STATUS,
                SystemBatteryState,
            },
            ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION},
        },
    },
    core::w,
};

// Only the sampler owns PDH handles. Publish sampling choices in one atomic update.
const GPU: u8 = 1;
const DISK: u8 = 2;
const BATTERY: u8 = 4;
const STATS: u8 = 8;
const CLOCK: u8 = 16;
const VOLUME: u8 = 32;
const CORES: u8 = 64;
const GPU_DETAILS: u8 = 128;
static ENABLED: AtomicU8 = AtomicU8::new(GPU | DISK | BATTERY | STATS | CLOCK | VOLUME | CORES);
pub fn configure(s: &Settings) {
    let order = &s.order;
    let mut flags = (u8::from(order.contains(&Metric::Gpu)) * GPU)
        | (u8::from(order.contains(&Metric::Disk)) * DISK)
        | (u8::from(order.contains(&Metric::Battery)) * BATTERY);
    if order.contains(&Metric::Cpu) {
        flags |= CORES;
    }
    if s.style == Style::Classic {
        if order.contains(&Metric::Cpu) {
            flags |= STATS | CLOCK;
        }
        if order.contains(&Metric::Memory) {
            flags |= STATS;
        }
        if order.contains(&Metric::Disk) {
            flags |= VOLUME;
        }
    }
    ENABLED.store(flags, Ordering::Relaxed);
}

#[derive(Default)]
pub struct Sensors {
    averages: Option<averages::Averages>,
    system: Option<(Instant, Option<Performance>)>,
    core_ticks: Vec<(u64, u64)>,
    cpu: Option<(u64, u64, u64)>,
    volume: Option<(Instant, Option<Drive>)>,
    net: Option<(Instant, HashMap<u64, [u64; 2]>)>,
    counters: Counters,
    traffic: [f64; 2],
}
// Keep the interface details and traffic totals on the same physical adapters.
pub fn active_link(row: &MIB_IF_ROW2) -> bool {
    const HARDWARE_INTERFACE: u8 = 1;
    const FILTER_INTERFACE: u8 = 2;
    row.InterfaceAndOperStatusFlags._bitfield & (HARDWARE_INTERFACE | FILTER_INTERFACE)
        == HARDWARE_INTERFACE
        && row.OperStatus == IfOperStatusUp
        && matches!(row.Type, IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211)
}
fn link_delta(old: Option<&[u64; 2]>, totals: [u64; 2]) -> [Option<u64>; 2] {
    std::array::from_fn(|k| totals[k].checked_sub(old?[k]))
}
fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}
fn cpu_fraction(old: (u64, u64), new: (u64, u64)) -> Option<f64> {
    let total = new.0.checked_sub(old.0)?;
    let idle = new.1.checked_sub(old.1)?;
    if total == 0 || idle > total {
        return None;
    }
    Some(100.0 * (total - idle) as f64 / total as f64)
}
impl Sensors {
    fn cores(&mut self, s: &mut Sample) {
        let mut rows = [SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION::default(); 256];
        let mut bytes = 0;
        // SAFETY: the native call is bounded by the byte length of this aligned array.
        if unsafe {
            NtQuerySystemInformation(
                SystemProcessorPerformanceInformation,
                rows.as_mut_ptr().cast(),
                size_of_val(&rows) as u32,
                &mut bytes,
            )
        } < 0
        {
            return;
        }
        let count = bytes as usize / size_of::<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION>();
        if count == 0 || count > rows.len() {
            return;
        }
        let ticks = |i: usize| {
            let r = &rows[i];
            ((r.KernelTime + r.UserTime) as u64, r.IdleTime as u64)
        };
        if self.core_ticks.len() == count {
            s.core_count = count.min(s.cores.len());
            for j in 0..s.core_count {
                let from = j * count / s.core_count;
                let to = (j + 1) * count / s.core_count;
                let busy = (from..to)
                    .filter_map(|i| {
                        let current = ticks(i);
                        let previous = std::mem::replace(&mut self.core_ticks[i], current);
                        cpu_fraction(previous, current)
                    })
                    .sum::<f64>();
                s.cores[j] = (busy / (to - from) as f64).round() as u8;
            }
        } else {
            self.core_ticks.clear();
            self.core_ticks.extend((0..count).map(ticks));
        }
    }
    fn processor(&mut self, s: &mut Sample) {
        let mut times = [FILETIME::default(); 3];
        let [idle, kernel, user] = &mut times;
        // SAFETY: all three outputs are distinct, writable FILETIME values.
        if unsafe { GetSystemTimes(idle, kernel, user) } == 0 {
            return;
        }
        let new = (ticks(*kernel) + ticks(*user), ticks(*idle), ticks(*user));
        if let Some(old) = self.cpu.replace(new) {
            s.cpu = cpu_fraction((old.0, old.1), (new.0, new.1));
            if let (Some(cpu), Some(user)) = (s.cpu, new.2.checked_sub(old.2)) {
                s.kernel = Some((cpu - 100. * user as f64 / (new.0 - old.0) as f64).clamp(0., cpu));
            }
        }
    }
    fn network(&mut self, s: &mut Sample, panel: &mut Details) {
        let details = panel.showing(Metric::Network);
        let mut table = null_mut();
        // SAFETY: the OS owns a variable-length array until FreeMibTable.
        unsafe {
            if GetIfTable2(&mut table) != 0 || table.is_null() {
                return;
            }
            let rows = std::slice::from_raw_parts(
                std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(),
                (*table).NumEntries as usize,
            );
            let now = Instant::now();
            let mut current = HashMap::new();
            let mut rates = HashMap::new();
            let interval = self
                .net
                .as_ref()
                .map(|(t, _)| now.duration_since(*t).as_secs_f64())
                .filter(|dt| *dt > 0.);
            let mut bytes = [0.0; 2];
            for row in rows {
                // Only count physical interfaces. Filter and virtual adapters can
                // report the same traffic again on machines with Hyper-V or VPNs.
                if !active_link(row) {
                    continue;
                }
                let id = row.InterfaceLuid.Value;
                s.wifi |= row.Type == IF_TYPE_IEEE80211;
                s.wired |= row.Type == IF_TYPE_ETHERNET_CSMACD;
                let totals = [row.InOctets, row.OutOctets];
                current.insert(id, totals);
                let old = self.net.as_ref().and_then(|(_, m)| m.get(&id));
                let delta = link_delta(old, totals);
                for k in 0..2 {
                    bytes[k] += delta[k].unwrap_or(0) as f64;
                }
                if details {
                    let per_link = delta.map(|n| Some(n? as f64 / interval?));
                    rates.insert(row.InterfaceIndex, per_link);
                }
            }
            if details {
                panel.extra = crate::details::interfaces(rows, &rates);
            }
            FreeMibTable(table.cast());
            s.link_count = current.len();
            s.network_ok = true;
            self.net = Some((now, current));
            if let Some(dt) = interval {
                s.net = bytes.map(|b| Some(b / dt));
                for (sum, n) in self.traffic.iter_mut().zip(bytes) {
                    *sum += n;
                }
            }
            s.traffic = self.traffic;
        }
    }
    pub fn sample(&mut self, panel: &mut Details) -> Sample {
        let now_ms = unsafe { GetTickCount64() };
        let mut now = windows_sys::Win32::Foundation::SYSTEMTIME::default();
        unsafe {
            GetLocalTime(&mut now);
        }
        let mut s = Sample {
            clock: [now.wHour, now.wMinute, now.wSecond],
            uptime: now_ms / 1000,
            #[cfg(feature = "store")]
            temp: None,
            #[cfg(not(feature = "store"))]
            temp: decode_temp(crate::thermal::word(), unsafe { GetTickCount64() }),
            ..Default::default()
        };
        let mut mem = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: dwLength matches the supplied writable structure.
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 && mem.ullTotalPhys > 0 {
            s.memory_gib = [mem.ullAvailPhys, mem.ullTotalPhys].map(|b| b as f64 / 1073741824.);
            s.ram = Some(100. * (1. - s.memory_gib[0] / s.memory_gib[1]));
        }
        self.processor(&mut s);
        let enabled = ENABLED.load(Ordering::Relaxed);
        if enabled & CORES != 0 {
            self.cores(&mut s);
        } else {
            self.core_ticks.clear();
        }
        self.network(&mut s, panel);
        if enabled & VOLUME != 0 {
            if self
                .volume
                .is_none_or(|(time, _)| time.elapsed() >= Duration::from_secs(10))
            {
                self.volume = Some((Instant::now(), system_drive()));
            }
            s.system_drive = self.volume.and_then(|(_, volume)| volume);
        }
        if enabled & BATTERY != 0 {
            s.battery = battery();
        }
        if enabled & STATS != 0 {
            let active = panel.showing(Metric::Cpu) || panel.showing(Metric::Memory);
            let now = Instant::now();
            s.performance = self.system_snapshot(now, active, || performance(s.clock));
        } else {
            self.system = None;
        }
        if enabled & CLOCK != 0 {
            s.mhz = frequency(&mut s.core_mhz);
            (s.cpu_means, s.cpu_span_sec) =
                self.averages.get_or_insert_default().record(now_ms, s.cpu);
        } else {
            self.averages = None;
        }
        let mut counters = enabled & (GPU | DISK);
        if counters & GPU != 0 && panel.showing(Metric::Gpu) {
            counters |= GPU_DETAILS;
        }
        self.counters.configure(counters);
        self.counters.collect(&mut s, panel);
        s
    }

    // GetPerformanceInfo walks the process list. Keep the actual sampling time
    // when reusing this snapshot. CPU, physical RAM and all chart rates stay live.
    fn system_snapshot(
        &mut self,
        now: Instant,
        active: bool,
        read: impl FnOnce() -> Option<Performance>,
    ) -> Option<Performance> {
        if !active {
            if let Some((last, snapshot)) = self.system {
                if now.duration_since(last) < Duration::from_secs(10) {
                    return snapshot;
                }
            }
        }
        let snapshot = read();
        self.system = Some((now, snapshot));
        snapshot
    }
}

fn system_drive() -> Option<Drive> {
    let mut path = [0u16; 260];
    let mut total = 0;
    let mut free = 0;
    // Query only the root of the volume containing Windows, never a network share.
    unsafe {
        let n = GetSystemWindowsDirectoryW(path.as_mut_ptr(), path.len() as u32) as usize;
        if !(3..path.len()).contains(&n) || path[1] != b':' as u16 {
            return None;
        }
        path[3] = 0;
        if GetDiskFreeSpaceExW(path.as_ptr(), null_mut(), &mut total, &mut free) == 0
            || total == 0
            || free > total
        {
            return None;
        }
    }
    Some(Drive {
        letter: char::from_u32(path[0] as u32)?,
        free,
        total,
    })
}

fn performance(clock: [u16; 3]) -> Option<Performance> {
    let mut p = PERFORMANCE_INFORMATION::default();
    if unsafe { GetPerformanceInfo(&mut p, size_of::<PERFORMANCE_INFORMATION>() as u32) } == 0 {
        return None;
    }
    let bytes = |pages: usize| pages as f64 * p.PageSize as f64;
    Some(Performance {
        clock,
        commit: bytes(p.CommitTotal),
        limit: bytes(p.CommitLimit),
        cache: bytes(p.SystemCache),
        kernel: bytes(p.KernelTotal),
        nonpaged: bytes(p.KernelNonpaged),
        processes: p.ProcessCount,
        threads: p.ThreadCount,
    })
}

fn frequency(mhz: &mut [u32; 32]) -> Option<u32> {
    let mut rows = [PROCESSOR_POWER_INFORMATION::default(); 256];
    // The kernel returns one record per processor. Ignore unused, zeroed entries.
    if unsafe {
        CallNtPowerInformation(
            ProcessorInformation,
            null(),
            0,
            rows.as_mut_ptr().cast(),
            size_of_val(&rows) as u32,
        )
    } < 0
    {
        return None;
    }
    let mut n = 0;
    let mut sum = 0u64;
    for r in rows.iter().filter(|r| r.CurrentMhz > 0) {
        if let Some(slot) = mhz.get_mut(r.Number as usize) {
            *slot = r.CurrentMhz;
        }
        sum += u64::from(r.CurrentMhz);
        n += 1;
    }
    sum.checked_div(n).map(|mhz| mhz as u32)
}

fn power_status() -> Option<SYSTEM_POWER_STATUS> {
    let mut p = SYSTEM_POWER_STATUS::default();
    (unsafe { GetSystemPowerStatus(&mut p) } != 0
        && p.BatteryFlag != 255
        && p.BatteryFlag & 128 == 0)
        .then_some(p)
}
pub fn has_battery() -> bool {
    power_status().is_some()
}

fn battery() -> BatteryReading {
    let Some(p) = power_status() else {
        return BatteryReading::default();
    };
    let mut reading = BatteryReading {
        percent: (p.BatteryLifePercent <= 100).then_some(p.BatteryLifePercent as f64),
        ac: (p.ACLineStatus <= 1).then_some(p.ACLineStatus == 1),
        charging: Some(p.BatteryFlag & 8 != 0),
        saver: (p.SystemStatusFlag <= 1).then_some(p.SystemStatusFlag == 1),
        remaining_min: (p.ACLineStatus == 0 && p.BatteryLifeTime != u32::MAX)
            .then_some(p.BatteryLifeTime / 60),
        ..Default::default()
    };
    let mut b = SYSTEM_BATTERY_STATE::default();
    // Native battery state is aggregate and may omit capacity or rate.
    if unsafe {
        CallNtPowerInformation(
            SystemBatteryState,
            null(),
            0,
            std::ptr::addr_of_mut!(b).cast(),
            size_of_val(&b) as u32,
        )
    } >= 0
        && b.BatteryPresent
    {
        if b.MaxCapacity > 0 && b.MaxCapacity != u32::MAX && b.RemainingCapacity <= b.MaxCapacity {
            reading.capacity = Some([b.RemainingCapacity, b.MaxCapacity]);
        }
        let rate = (b.Rate as i32).unsigned_abs();
        if rate < 1_000_000 && b.Rate != u32::MAX {
            reading.watts = Some(rate as f64 / 1000.);
        }
    }
    reading
}

#[derive(Default)]
struct Counters {
    enabled: u8,
    query: PDH_HQUERY,
    read: PDH_HCOUNTER,
    write: PDH_HCOUNTER,
    gpu: PDH_HCOUNTER,
    dedicated: PDH_HCOUNTER,
    shared: PDH_HCOUNTER,
    buffer: Vec<u64>,
}
impl Counters {
    fn configure(&mut self, enabled: u8) {
        if enabled == self.enabled {
            return;
        }
        if enabled == 0 {
            *self = Self::default();
            return;
        }
        self.enabled = enabled;
        // SAFETY: each handle belongs to this query. Keep unchanged counters alive
        // so toggling one metric does not interrupt another metric's rate history.
        unsafe {
            if self.query.is_null() && PdhOpenQueryW(null(), 0, &mut self.query) != 0 {
                return;
            }
            let update = |flag, counter: &mut PDH_HCOUNTER, path| {
                if enabled & flag == 0 {
                    if !counter.is_null() {
                        PdhRemoveCounter(*counter);
                        *counter = null_mut();
                    }
                } else if counter.is_null()
                    && PdhAddEnglishCounterW(self.query, path, 0, counter) != 0
                {
                    *counter = null_mut();
                }
            };
            update(
                DISK,
                &mut self.read,
                w!("\\PhysicalDisk(_Total)\\Disk Read Bytes/sec"),
            );
            update(
                DISK,
                &mut self.write,
                w!("\\PhysicalDisk(_Total)\\Disk Write Bytes/sec"),
            );
            update(
                GPU,
                &mut self.gpu,
                w!("\\GPU Engine(*)\\Utilization Percentage"),
            );
            update(
                GPU_DETAILS,
                &mut self.dedicated,
                w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
            );
            update(
                GPU_DETAILS,
                &mut self.shared,
                w!("\\GPU Adapter Memory(*)\\Shared Usage"),
            );
            if enabled & GPU == 0 {
                self.buffer = Vec::new();
            }
        }
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        if !self.query.is_null() {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}
impl Counters {
    fn collect(&mut self, s: &mut Sample, panel: &mut Details) {
        if self.query.is_null() || unsafe { PdhCollectQueryData(self.query) } != 0 {
            return;
        }
        s.disk = [self.read, self.write].map(|counter| {
            let mut out = PDH_FMT_COUNTERVALUE::default();
            // SAFETY: select the union member matching PDH_FMT_DOUBLE only after success.
            unsafe {
                if counter.is_null()
                    || PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, null_mut(), &mut out)
                        != 0
                    || out.CStatus > 1
                {
                    None
                } else {
                    Some(out.Anonymous.doubleValue)
                }
            }
        });
        let detail = self.enabled & GPU_DETAILS != 0;
        s.gpu = gpu::collect(
            self.gpu,
            &mut self.buffer,
            detail.then_some((&mut panel.gpu, &mut panel.rows)),
        );
        if detail {
            panel.gpu.shared = gpu::memory(self.shared, &mut self.buffer);
            panel.gpu.dedicated = gpu::memory(self.dedicated, &mut self.buffer);
        }
    }
}

// Reject stale service readings, including data from before suspend.
#[cfg(any(test, not(feature = "store")))]
pub(crate) fn decode_temp(raw: u64, now: u64) -> Option<f64> {
    let age = now.checked_sub(raw >> 16)?;
    let tenths = raw & 0xffff;
    (age < 3500 && (1..1300).contains(&tenths)).then_some(tenths as f64 / 10.)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "local Windows handle and memory profile; run alone"]
    fn profile_resources() {
        use windows_sys::Win32::System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
            Threading::{GetCurrentProcess, GetProcessHandleCount},
        };
        fn report(stage: &str) {
            let mut count = 0;
            let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
            let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            unsafe {
                let process = GetCurrentProcess();
                assert_ne!(GetProcessHandleCount(process, &mut count), 0);
                assert_ne!(
                    GetProcessMemoryInfo(process, (&raw mut mem).cast(), size),
                    0
                );
            }
            println!(
                "{stage}: {count} handles, {} KiB private",
                mem.PrivateUsage / 1024
            );
        }
        report("start");
        for (label, flags) in [
            ("disk", DISK),
            ("gpu", GPU),
            ("both", DISK | GPU),
            ("gpu panel", DISK | GPU | GPU_DETAILS),
        ] {
            let mut counters = Counters::default();
            counters.configure(flags);
            for _ in 0..3 {
                counters.collect(&mut Sample::default(), &mut Details::default());
            }
            report(label);
            drop(counters);
            report("closed");
        }
        let mut sampler = Sensors::default();
        for _ in 0..10 {
            sampler.sample(&mut Details::default());
        }
        report("bar");
        drop(sampler);
        report("end");
    }
    #[test]
    #[ignore = "local sampler timings"]
    fn profile_calls() {
        let mut reader = Sensors::default();
        let mut s = Sample::default();
        reader.counters.configure(DISK);
        for name in [
            "processor",
            "cores",
            "frequency",
            "network",
            "battery",
            "performance",
            "disk",
        ] {
            let mut times = vec![];
            for _ in 0..40 {
                let before = Instant::now();
                match name {
                    "processor" => reader.processor(&mut s),
                    "cores" => reader.cores(&mut s),
                    "frequency" => s.mhz = frequency(&mut s.core_mhz),
                    "network" => reader.network(&mut s, &mut Details::default()),
                    "battery" => s.battery = battery(),
                    "performance" => s.performance = performance(s.clock),
                    _ => reader.counters.collect(&mut s, &mut Details::default()),
                }
                times.push(before.elapsed());
                std::hint::black_box(&s);
            }
            times.sort_unstable();
            println!("{name}: median {:?}, p90 {:?}", times[20], times[35]);
        }
    }
    #[test]
    fn detail_sampling_preserves_time_and_refreshes_immediately_on_open() {
        let mut r = Sensors::default();
        let start = Instant::now();
        let sample = |sec| {
            Some(Performance {
                clock: [8, 0, sec],
                ..Default::default()
            })
        };
        assert_eq!(
            r.system_snapshot(start, false, || sample(0)).unwrap().clock,
            [8, 0, 0]
        );
        let at = |n| start + Duration::from_secs(n);
        assert_eq!(
            r.system_snapshot(at(9), false, || panic!()).unwrap().clock,
            [8, 0, 0]
        );
        assert_eq!(
            r.system_snapshot(at(10), false, || sample(10))
                .unwrap()
                .clock,
            [8, 0, 10]
        );
        assert_eq!(
            r.system_snapshot(at(11), true, || sample(11))
                .unwrap()
                .clock,
            [8, 0, 11]
        );
        assert!(r.system_snapshot(at(12), true, || None).is_none());
    }
    #[test]
    #[ignore = "requires local WDDM GPU performance counters"]
    fn live_gpu_panel() {
        let mut counters = Counters::default();
        counters.configure(GPU | GPU_DETAILS);
        let mut sample = Sample::default();
        counters.collect(&mut sample, &mut Details::default());
        std::thread::sleep(Duration::from_secs(1));
        let mut panel = Details::default();
        counters.collect(&mut sample, &mut panel);
        println!(
            "GPU {:?}, engines {:?}, dedicated {:?}, shared {:?}, processes {}",
            sample.gpu,
            panel.gpu.engines,
            panel.gpu.dedicated,
            panel.gpu.shared,
            panel.rows.len()
        );
        assert_eq!(sample.gpu, panel.gpu.engines.first().map(|e| e.1));
        assert!(sample.gpu.is_some() && panel.gpu.shared.is_some());
        counters.configure(GPU);
        let mut closed = Details::default();
        counters.collect(&mut sample, &mut closed);
        assert!(closed.gpu.engines.is_empty() && closed.rows.is_empty());
        assert!(counters.dedicated.is_null() && counters.shared.is_null());
    }
    #[test]
    fn hidden_counters_release_resources() {
        let mut c = Counters::default();
        c.configure(0);
        assert!(c.query.is_null());
        c.configure(GPU | DISK | GPU_DETAILS);
        c.configure(GPU | DISK);
        assert!(c.dedicated.is_null() && c.shared.is_null());
        let read = c.read;
        c.buffer.resize(2048, 0);
        c.configure(DISK);
        assert!(c.gpu.is_null());
        assert_eq!(c.buffer.capacity(), 0);
        assert_eq!(read, c.read);
        c.configure(GPU);
        assert!(c.read.is_null() && c.write.is_null());
        c.configure(0);
        assert!(c.query.is_null() && c.gpu.is_null());
    }
    #[test]
    fn link_reset_never_generates_a_rate_spike() {
        assert_eq!(link_delta(None, [30000, 1200]), [None, None]);
        assert_eq!(
            link_delta(Some(&[234, 90]), [234, 190]),
            [Some(0), Some(100)]
        );
        assert_eq!(link_delta(Some(&[u64::MAX, 90]), [23, 94]), [None, Some(4)]);
    }
    #[test]
    fn counter_deltas() {
        assert_eq!(cpu_fraction((100, 10), (200, 90)), Some(20.));
        assert_eq!(cpu_fraction((100, 10), (100, 10)), None);
        assert_eq!(cpu_fraction((100, 10), (99, 11)), None);
    }
    #[test]
    fn stale_or_invalid_temp() {
        let word = (1000 << 16) | 527;
        assert_eq!(decode_temp(word, 1500), Some(52.7));
        assert_eq!(decode_temp(word, 4500), None);
        assert_eq!(decode_temp(word, 999), None);
        assert_eq!(decode_temp(1600, 1), None);
    }
}
