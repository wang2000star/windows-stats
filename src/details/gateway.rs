//! A bounded, user-started measurement of the local router. No public target,
//! persisted IP address or periodic probe when the network panel is closed.
use crate::i18n::tr;
use std::{
    net::Ipv4Addr,
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, INVALID_HANDLE_VALUE},
    NetworkManagement::IpHelper::*,
    Networking::WinSock::AF_INET,
};

const COUNT: usize = 10;
#[derive(Clone, Copy, Default)]
pub struct Report {
    pub running: bool,
    pub error: Option<&'static str>,
    pub sent: usize,
    samples: [Option<u32>; COUNT],
}
impl Report {
    fn add(&mut self, value: Option<u32>) {
        self.samples[self.sent] = value;
        self.sent += 1;
        self.running = self.sent < COUNT;
    }
    pub fn average(self) -> Option<f64> {
        let mut values = self.samples.into_iter().flatten();
        let n = values.clone().count();
        (n > 0).then(|| values.by_ref().map(f64::from).sum::<f64>() / n as f64)
    }
    pub fn jitter(self) -> Option<f64> {
        let mut n = 0;
        let mut sum = 0.;
        for pair in self.samples[..self.sent].windows(2) {
            if let [Some(a), Some(b)] = pair {
                n += 1;
                sum += f64::from(a.abs_diff(*b));
            }
        }
        (n > 0).then(|| sum / n as f64)
    }
    pub fn missing(self) -> usize {
        self.samples[..self.sent]
            .iter()
            .filter(|s| s.is_none())
            .count()
    }
    pub fn action(self) -> String {
        if self.running {
            tr_format!("Stop  {}/{}", "停止  {}/{}", self.sent, COUNT)
        } else if self.sent > 0 || self.error.is_some() {
            tr("Retest", "重新测试").into()
        } else {
            tr("Test router", "测试网关").into()
        }
    }
}
#[derive(Default)]
pub struct Probe(Arc<Mutex<Report>>);
impl Probe {
    pub fn snapshot(&self) -> Report {
        *self.0.lock().unwrap_or_else(|err| err.into_inner())
    }
    pub fn toggle(&mut self) {
        let stop = self.snapshot().running;
        *self = Self::default(); // The previous worker only holds a Weak between calls.
        if stop {
            return;
        }
        self.0.lock().unwrap().running = true;
        let weak = Arc::downgrade(&self.0);
        let language = crate::i18n::Language::current();
        thread::spawn(move || {
            language.activate();
            let mut target = None;
            for _ in 0..COUNT {
                let start = Instant::now();
                if weak.strong_count() == 0 {
                    return;
                }
                let result = match router() {
                    None => Err(tr(
                        "No local IPv4 gateway available",
                        "无可测的本地 IPv4 网关",
                    )),
                    Some(ip) if target.is_some_and(|old| old != ip) => {
                        Err(tr("Gateway changed. Try again.", "网关已切换，请重试"))
                    }
                    Some(ip) => {
                        target = Some(ip);
                        if weak.strong_count() == 0 {
                            return;
                        }
                        echo(ip)
                    }
                };
                {
                    let Some(shared) = weak.upgrade() else { return };
                    let mut report = shared.lock().unwrap_or_else(|err| err.into_inner());
                    match result {
                        Ok(value) => report.add(value),
                        Err(msg) => {
                            report.running = false;
                            report.error = Some(msg);
                        }
                    }
                    if !report.running {
                        return;
                    }
                }
                thread::sleep(Duration::from_secs(1).saturating_sub(start.elapsed()));
            }
        });
    }
}

fn local_gateway(ip: u32) -> bool {
    Ipv4Addr::from(ip.to_ne_bytes()).is_private()
}

fn router() -> Option<u32> {
    let mut table = null_mut();
    // Only consider active physical adapters and their own private IPv4 next hop.
    unsafe {
        if GetIpForwardTable2(AF_INET, &mut table) != 0 || table.is_null() {
            return None;
        }
        let routes = std::slice::from_raw_parts(
            std::ptr::addr_of!((*table).Table).cast::<MIB_IPFORWARD_ROW2>(),
            (*table).NumEntries as usize,
        );
        let selected = routes
            .iter()
            .filter_map(|r| {
                if r.DestinationPrefix.PrefixLength != 0
                    || r.Loopback
                    || r.NextHop.si_family != AF_INET
                    || r.ValidLifetime == 0
                {
                    return None;
                }
                let ip = r.NextHop.Ipv4.sin_addr.S_un.S_addr;
                let mut idx = 0;
                if !local_gateway(ip)
                    || GetBestInterface(ip, &mut idx) != 0
                    || idx != r.InterfaceIndex
                {
                    return None;
                }
                let mut iface = MIB_IF_ROW2 {
                    InterfaceIndex: idx,
                    ..Default::default()
                };
                if GetIfEntry2(&mut iface) != 0 || !crate::sensors::active_link(&iface) {
                    return None;
                }
                let mut config = MIB_IPINTERFACE_ROW {
                    Family: AF_INET,
                    InterfaceIndex: idx,
                    ..Default::default()
                };
                if GetIpInterfaceEntry(&mut config) != 0 {
                    return None;
                }
                Some((r.Metric.saturating_add(config.Metric), ip))
            })
            .min()
            .map(|(_, ip)| ip);
        FreeMibTable(table.cast());
        selected
    }
}

fn echo(ip: u32) -> Result<Option<u32>, &'static str> {
    // Synchronous on the short-lived worker only, one hop and a 400 ms timeout.
    let packet = [0u8; 8];
    let mut buffer = [0u64; 32];
    let options = IP_OPTION_INFORMATION {
        Ttl: 1,
        ..Default::default()
    };
    unsafe {
        let handle = IcmpCreateFile();
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(tr("Could not start gateway test", "无法启动网关测试"));
        }
        let replies = IcmpSendEcho2(
            handle,
            null_mut(),
            None,
            null(),
            ip,
            packet.as_ptr().cast(),
            packet.len() as u16,
            &options,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            400,
        );
        let err = GetLastError();
        IcmpCloseHandle(handle);
        if replies == 0 {
            return if err == IP_REQ_TIMED_OUT {
                Ok(None)
            } else {
                Err(tr(
                    "Gateway unreachable or ICMP blocked",
                    "网关不可达或禁止测试",
                ))
            };
        }
        let reply = &*buffer.as_ptr().cast::<ICMP_ECHO_REPLY>();
        Ok((reply.Status == IP_SUCCESS && reply.Address == ip).then_some(reply.RoundTripTime))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packet_loss_is_not_zero_and_breaks_jitter_pairs() {
        let mut s = Report::default();
        for n in [Some(2), Some(4), None, Some(12), Some(16)] {
            s.add(n);
        }
        assert_eq!(s.average(), Some(8.5));
        assert_eq!(s.jitter(), Some(3.));
        assert_eq!(s.missing(), 1);
    }
    #[test]
    fn rejects_non_private_addresses_and_empty_results() {
        let ip = |a: [u8; 4]| local_gateway(u32::from_ne_bytes(a));
        assert!(ip([192, 168, 1, 1]));
        assert!(!ip([203, 0, 113, 1]));
        assert!(!ip([127, 0, 0, 1]));
        let mut s = Report::default();
        for _ in 0..COUNT {
            s.add(None);
        }
        assert_eq!(s.average(), None);
        assert_eq!(s.jitter(), None);
        assert_eq!(s.missing(), COUNT);
        assert!(!s.running);
    }
}
