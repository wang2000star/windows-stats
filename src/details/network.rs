//! Passive network details, queried only while the network panel is visible.
//! Keep counts by process, never retain remote endpoints or packet contents.
use crate::hardware::Rows;
use crate::i18n::tr;
use std::{
    collections::HashMap,
    mem::{offset_of, size_of},
    net::{Ipv4Addr, Ipv6Addr},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::ERROR_INSUFFICIENT_BUFFER, NetworkManagement::IpHelper::*, Networking::WinSock::*,
};

#[derive(Clone, Default)]
pub struct Network {
    pub status: &'static str,
    pub connections: String,
    pub processes: Rows,
    pub partial: bool,
    pub speeds: Option<super::traffic::Report>,
}

fn connectivity() -> &'static str {
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    if unsafe { GetNetworkConnectivityHint(&mut hint) } != 0 {
        return tr("Unknown", "未知");
    }
    let level = hint.ConnectivityLevel;
    if level == NetworkConnectivityLevelHintInternetAccess {
        tr("Online", "在线")
    } else if level == NetworkConnectivityLevelHintConstrainedInternetAccess {
        tr("Limited", "访问受限")
    } else if level == NetworkConnectivityLevelHintLocalAccess {
        tr("Local only", "仅本地")
    } else if level == NetworkConnectivityLevelHintNone {
        tr("Offline", "离线")
    } else {
        tr("Unknown", "未知")
    }
}

fn read_table(family: ADDRESS_FAMILY, counts: &mut HashMap<u32, usize>) -> bool {
    let mut size = 0;
    let call = |buf, n: &mut u32| unsafe {
        GetExtendedTcpTable(buf, n, 0, family as u32, TCP_TABLE_OWNER_PID_CONNECTIONS, 0)
    };
    if call(null_mut(), &mut size) != ERROR_INSUFFICIENT_BUFFER {
        return false;
    }
    // Connections can appear between the size and data calls.
    for _ in 0..3 {
        if !(4..=8 * 1024 * 1024).contains(&size) {
            return false;
        }
        let mut buf = vec![0u32; size.div_ceil(4) as usize];
        let code = call(buf.as_mut_ptr().cast(), &mut size);
        if code == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if code != 0 || size as usize > buf.len() * 4 || size < 4 {
            return false;
        }
        let count = buf[0] as usize;
        // Both table layouts have integer-only rows and a count followed by
        // a DWORD-aligned array. Check the entire range before borrowing rows.
        macro_rules! rows {
            ($table:ty,$row:ty) => {{
                let start = offset_of!($table, table);
                if count > (size as usize).saturating_sub(start) / size_of::<$row>() {
                    return false;
                }
                unsafe {
                    std::slice::from_raw_parts(
                        buf.as_ptr().cast::<u8>().add(start).cast::<$row>(),
                        count,
                    )
                }
            }};
        }
        if family == AF_INET {
            for r in rows!(MIB_TCPTABLE_OWNER_PID, MIB_TCPROW_OWNER_PID) {
                let remote = Ipv4Addr::from(r.dwRemoteAddr.to_ne_bytes());
                if r.dwState == MIB_TCP_STATE_ESTAB as u32
                    && !remote.is_loopback()
                    && !remote.is_unspecified()
                {
                    *counts.entry(r.dwOwningPid).or_default() += 1;
                }
            }
        } else {
            for r in rows!(MIB_TCP6TABLE_OWNER_PID, MIB_TCP6ROW_OWNER_PID) {
                let remote = Ipv6Addr::from(r.ucRemoteAddr);
                if r.dwState == MIB_TCP_STATE_ESTAB as u32
                    && !remote.is_loopback()
                    && !remote.is_unspecified()
                    && !remote.to_ipv4_mapped().is_some_and(|v| v.is_loopback())
                {
                    *counts.entry(r.dwOwningPid).or_default() += 1;
                }
            }
        }
        return true;
    }
    false
}

fn rank(counts: HashMap<u32, usize>, mut names: HashMap<u32, String>) -> Rows {
    let mut grouped = HashMap::new();
    for (pid, n) in counts {
        let label = names
            .remove(&pid)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("PID {pid}"));
        *grouped.entry(label).or_insert(0usize) += n;
    }
    let mut rows: Vec<_> = grouped.into_iter().collect();
    rows.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows.into_iter()
        .take(5)
        .map(|(name, n)| (name, tr_format!("{n}", "{n} 条")))
        .collect()
}

pub(super) fn read(speeds: Option<super::traffic::Report>) -> Network {
    let mut counts = HashMap::new();
    let v4 = read_table(AF_INET, &mut counts);
    let v6 = read_table(AF_INET6, &mut counts);

    let total = counts.values().sum::<usize>();
    let connections = match (v4, v6) {
        (false, false) => tr("Unavailable", "不可用").into(),
        (true, true) => tr_format!("{total}", "{total} 条"),
        (true, false) => tr_format!("{total} · IPv4", "{total} 条 · IPv4"),
        (false, true) => tr_format!("{total} · IPv6", "{total} 条 · IPv6"),
    };
    Network {
        status: connectivity(),
        connections,
        processes: if speeds.is_some() {
            vec![]
        } else {
            let names = super::process_names(&counts);
            rank(counts, names)
        },
        speeds,
        partial: !v4 || !v6,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_same_name_and_preserves_unknown_processes() {
        let rows = rank(
            HashMap::from([(3, 4), (5, 3), (7, 6)]),
            HashMap::from([(3, "app".into()), (5, "app".into())]),
        );
        assert_eq!(
            rows,
            [("app".into(), "7".into()), ("PID 7".into(), "6".into())]
        );
    }
    #[test]
    #[ignore = "local Windows connection table"]
    fn local_connections() {
        let n = read(None);
        println!("{} {} rows: {}", n.status, n.connections, n.processes.len());
        assert!(!n.partial);
    }
}
