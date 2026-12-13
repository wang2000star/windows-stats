//! Per-panel Windows metrics. Interface names and addresses never enter history.
use crate::i18n::tr;
use crate::{hardware::Rows, model::Sample};
use std::{collections::BTreeMap, ffi::c_void, mem::size_of, net::Ipv4Addr, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    NetworkManagement::IpHelper::*,
    Networking::WinSock::AF_INET,
    System::{Memory::*, ProcessStatus::*, SystemInformation::*},
};

pub(super) fn low_memory() -> &'static str {
    // Use the Windows low memory notification, independent of the RAM percentage.
    unsafe {
        let event = CreateMemoryResourceNotification(LowMemoryResourceNotification);
        if event.is_null() {
            return "—";
        }
        let mut low = 0;
        let ok = QueryMemoryResourceNotification(event, &mut low);
        CloseHandle(event);
        if ok == 0 {
            "—"
        } else if low != 0 {
            tr("Active", "已触发")
        } else {
            tr("Inactive", "未触发")
        }
    }
}

pub(super) fn page_files() -> Rows {
    unsafe extern "system" fn visit(
        ctx: *mut c_void,
        info: *mut ENUM_PAGE_FILE_INFORMATION,
        _: *const u16,
    ) -> i32 {
        // EnumPageFilesW calls synchronously with our live accumulator.
        unsafe {
            let pages = &mut *ctx.cast::<[usize; 2]>();
            pages[0] += (*info).TotalInUse;
            pages[1] += (*info).TotalSize;
        }
        1
    }
    let mut pages = [0usize; 2];
    let mut sys = SYSTEM_INFO::default();
    unsafe {
        GetSystemInfo(&mut sys);
        if EnumPageFilesW(Some(visit), pages.as_mut_ptr().cast()) == 0 {
            return vec![];
        }
    }
    let [used, total] = pages.map(|n| super::size(n as f64 * sys.dwPageSize as f64));
    vec![(
        tr("Page file", "分页文件").into(),
        format!("{used} / {total}"),
    )]
}

#[derive(Default)]
pub(super) struct CpuGroups(BTreeMap<u8, Vec<(u8, u8)>>);
impl CpuGroups {
    pub fn load() -> Self {
        let mut groups = Self::default();
        let mut data = [0u64; 1024];
        let mut bytes = 0;
        // Records are variable-sized. Check each record before reading its union.
        unsafe {
            if GetSystemCpuSetInformation(
                data.as_mut_ptr().cast(),
                size_of_val(&data) as u32,
                &mut bytes,
                null_mut(),
                0,
            ) == 0
                || bytes as usize > size_of_val(&data)
            {
                return groups;
            }
            let mut pos = 0usize;
            while pos + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= bytes as usize {
                let record = data
                    .as_ptr()
                    .cast::<u8>()
                    .add(pos)
                    .cast::<SYSTEM_CPU_SET_INFORMATION>()
                    .read_unaligned();
                if (record.Size as usize) < size_of::<SYSTEM_CPU_SET_INFORMATION>()
                    || pos + record.Size as usize > bytes as usize
                {
                    return Self::default();
                }
                if record.Type == CpuSetInformation {
                    let c = record.Anonymous.CpuSet;
                    if c.Group != 0 || c.LogicalProcessorIndex >= 32 {
                        return Self::default();
                    }
                    groups
                        .0
                        .entry(c.EfficiencyClass)
                        .or_default()
                        .push((c.CoreIndex, c.LogicalProcessorIndex));
                }
                pos += record.Size as usize;
            }
        }
        groups
    }
    pub fn rows(&self, s: &Sample) -> Rows {
        if s.core_count == 0 || self.0.values().map(Vec::len).sum::<usize>() != s.core_count {
            return vec![];
        }
        self.0
            .iter()
            .enumerate()
            .map(|(i, (&class, indices))| {
                let name = match (self.0.len(), i) {
                    (1, _) => tr("All cores", "全部核心").into(),
                    (2, 0) => tr("E-cores", "能效核").into(),
                    (2, 1) => tr("P-cores", "性能核").into(),
                    _ => tr_format!("Class {class}", "等级 {class}"),
                };
                let mut cores = [false; 256];
                let mut load = 0u32;
                let mut mhz = 0u64;
                let mut count = 0u64;
                for &(core, id) in indices {
                    cores[core as usize] = true;
                    load += s.cores[id as usize] as u32;
                    let hz = s.core_mhz[id as usize];
                    if hz > 0 {
                        mhz += hz as u64;
                        count += 1;
                    }
                }
                let freq = mhz
                    .checked_div(count)
                    .map_or_else(|| "—".into(), |n| format!("{n} MHz"));
                let n = cores.iter().filter(|&&c| c).count();
                (
                    format!("{name} × {n}"),
                    format!("{:.1}%   ·   {freq}", load as f64 / indices.len() as f64),
                )
            })
            .collect()
    }
}

fn speed(bps: u64) -> String {
    match bps {
        0 | u64::MAX => "—".into(),
        _ => format!("{:.0} Mbps", bps as f64 / 1e6),
    }
}

pub(crate) fn interfaces(
    links: &[MIB_IF_ROW2],
    rates: &std::collections::HashMap<u32, [Option<f64>; 2]>,
) -> Rows {
    let mut result = Rows::new();
    let mut addresses = null_mut();
    // Use the same interface snapshot as the overall rate, while the table is live.
    unsafe {
        let ips = if GetUnicastIpAddressTable(AF_INET, &mut addresses) == 0 && !addresses.is_null()
        {
            std::slice::from_raw_parts(
                std::ptr::addr_of!((*addresses).Table).cast::<MIB_UNICASTIPADDRESS_ROW>(),
                (*addresses).NumEntries as usize,
            )
        } else {
            &[]
        };
        for row in links {
            let Some(rates) = rates.get(&row.InterfaceIndex) else {
                continue;
            };
            let alias =
                String::from_utf16_lossy(row.Alias.split(|v| *v == 0).next().unwrap_or_default());
            result.push((tr("Adapter", "接口").into(), alias));
            let [down, up] =
                rates.map(|rate| crate::model::value(crate::model::Metric::Network, rate, false));
            result.push((
                tr("Live ↓ / ↑", "实时 ↓ / ↑").into(),
                format!("{down} / {up}"),
            ));
            result.push((
                tr("Link ↓ / ↑", "链路 ↓ / ↑").into(),
                format!(
                    "{} / {}",
                    speed(row.ReceiveLinkSpeed),
                    speed(row.TransmitLinkSpeed)
                ),
            ));
            let ip = ips
                .iter()
                .find(|a| a.InterfaceIndex == row.InterfaceIndex && !a.SkipAsSource)
                .map(|a| {
                    Ipv4Addr::from(a.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes()).to_string()
                });
            result.push((
                crate::details::IP_KEY.into(),
                ip.unwrap_or_else(|| "—".into()),
            ));
            if let Some(mac) = row
                .PhysicalAddress
                .get(..row.PhysicalAddressLength as usize)
                .filter(|m| !m.is_empty())
            {
                result.push((
                    crate::details::MAC_KEY.into(),
                    mac.iter()
                        .map(|b| format!("{b:02X}"))
                        .collect::<Vec<_>>()
                        .join(":"),
                ));
            }
        }
        if !addresses.is_null() {
            FreeMibTable(addresses.cast());
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_load_counts_threads_but_labels_physical_cores() {
        let g = CpuGroups(BTreeMap::from([
            (0, vec![(0, 0)]),
            (1, vec![(1, 1), (1, 2)]),
        ]));
        let mut s = Sample {
            core_count: 3,
            ..Default::default()
        };
        s.cores[..3].copy_from_slice(&[25, 60, 40]);
        s.core_mhz[..3].copy_from_slice(&[1600, 2100, 2300]);
        let rows = g.rows(&s);
        assert_eq!(
            rows[1],
            ("P-cores × 1".into(), "50.0%   ·   2200 MHz".into())
        );
        assert_eq!(speed(u64::MAX), "—");
    }
}
