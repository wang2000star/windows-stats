//! A connection to this read-only pipe is the lifetime of a network panel.
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    os::windows::io::AsRawHandle,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{Pipes::PeekNamedPipe, SystemInformation::GetTickCount64};
const HEADER: usize = 24;
const ROW: usize = 20;
const MAX_ROWS: usize = 64;
const SIZE: usize = HEADER + MAX_ROWS * ROW;
const TTL: u64 = 3500;

#[derive(Clone, Default)]
pub struct Report {
    tick: u64,
    pub rows: Vec<(String, [f64; 2])>,
    pub partial: bool,
}
#[derive(Default)]
pub(super) struct Reader {
    pipe: Option<File>,
    retry: Option<Instant>,
    latest: Option<Report>,
}
impl Reader {
    pub fn poll(&mut self) -> Option<Report> {
        if self.pipe.is_none() {
            if self
                .retry
                .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
            {
                return None;
            }
            self.retry = Some(Instant::now());
            self.pipe = crate::thermal::network_pipe();
        }
        let pipe = self.pipe.as_mut()?;
        let mut packet = [0; SIZE];
        let mut received = false;
        // Never wait for a partial frame. This worker also samples the taskbar.
        for _ in 0..4 {
            let mut available = 0;
            let ok = unsafe {
                PeekNamedPipe(
                    pipe.as_raw_handle(),
                    null_mut(),
                    0,
                    null_mut(),
                    &mut available,
                    null_mut(),
                )
            };
            if ok == 0 {
                self.pipe = None;
                self.latest = None;
                return None;
            }
            if available < SIZE as u32 {
                break;
            }
            if pipe.read_exact(&mut packet).is_err() {
                self.pipe = None;
                self.latest = None;
                return None;
            }
            received = true;
        }
        let now = unsafe { GetTickCount64() };
        if received {
            self.latest = decode(&packet, now);
        }
        self.latest
            .as_ref()
            .filter(|r| now.saturating_sub(r.tick) <= TTL)
            .cloned()
    }
}
fn decode(data: &[u8], now: u64) -> Option<Report> {
    if data.len() != SIZE || &data[..4] != b"PN01" {
        return None;
    }
    let u32_at = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
    let u64_at = |i: usize| u64::from_le_bytes(data[i..i + 8].try_into().unwrap());
    let tick = u64_at(4);
    let elapsed = u32_at(12);
    let count = u32_at(16) as usize;
    if now.checked_sub(tick)? > TTL
        || !(1..=5000).contains(&elapsed)
        || count > MAX_ROWS
        || u32_at(20) > 1
    {
        return None;
    }
    let mut counts = HashMap::with_capacity(count);
    for i in 0..count {
        let p = HEADER + i * ROW;
        let pid = u32_at(p);
        let rates = [u64_at(p + 4), u64_at(p + 12)].map(|n| n as f64 * 1000. / elapsed as f64);
        if pid == 0 || counts.insert(pid, rates).is_some() {
            return None;
        }
    }
    let names = super::process_names(&counts);
    Some(Report {
        tick,
        rows: rank(counts, names),
        partial: u32_at(20) == 1,
    })
}
fn rank(
    counts: HashMap<u32, [f64; 2]>,
    mut names: HashMap<u32, String>,
) -> Vec<(String, [f64; 2])> {
    let mut groups = HashMap::new();
    for (pid, [down, up]) in counts {
        let name = names
            .remove(&pid)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("PID {pid}"));
        let t = groups.entry(name).or_insert([0_f64; 2]);
        t[0] += down;
        t[1] += up;
    }
    let mut rows: Vec<_> = groups.into_iter().collect();
    rows.sort_unstable_by(|a, b| {
        (b.1[0] + b.1[1])
            .total_cmp(&(a.1[0] + a.1[1]))
            .then_with(|| a.0.cmp(&b.0))
    });
    rows.truncate(5);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_frames_and_uses_measured_interval() {
        let mut p = [0; SIZE];
        p[..4].copy_from_slice(b"PN01");
        p[4..12].copy_from_slice(&5000u64.to_le_bytes());
        p[12..16].copy_from_slice(&2000u32.to_le_bytes());
        p[16] = 1;
        p[20] = 1;
        p[24] = 22;
        p[28] = 200;
        p[36] = 50;
        let r = decode(&p, 5200).unwrap();
        assert!(r.partial);
        assert_eq!(r.rows[0].1, [100., 25.]);
        assert!(decode(&p, 4999).is_none() && decode(&p, 9000).is_none());
        assert!(decode(&p[..40], 5000).is_none());
        for (i, val) in [(0, 0), (16, 65), (20, 2), (24, 0)] {
            let mut bad = p;
            bad[i] = val;
            assert!(decode(&bad, 5000).is_none());
        }
        p[12..16].fill(0);
        assert!(decode(&p, 5000).is_none());
    }
    #[test]
    fn ranks_by_combined_rate() {
        let r = rank(
            HashMap::from([(1, [5., 2.]), (2, [1., 3.]), (3, [9., 0.])]),
            HashMap::from([(1, "app".into()), (2, "app".into())]),
        );
        assert_eq!(r, [("app".into(), [6., 5.]), ("PID 3".into(), [9., 0.])]);
    }
    #[test]
    #[ignore = "requires installed service with GUI closed"]
    fn live_rates() {
        crate::thermal::start();
        let mut reader = Reader::default();
        let mut frames = 0;
        let mut tick = 0;
        let filter = std::env::var("PULSE_TEST_PROCESS").ok();
        for _ in 0..12 {
            std::thread::sleep(Duration::from_secs(1));
            if let Some(r) = reader.poll() {
                if r.tick != tick {
                    frames += 1;
                    tick = r.tick;
                    println!("{} active processes, partial={}", r.rows.len(), r.partial);
                    for (name, [down, up]) in &r.rows {
                        if filter
                            .as_ref()
                            .is_some_and(|list| list.split(',').any(|p| p == name))
                        {
                            println!("{name}: down={down:.0} B/s, up={up:.0} B/s");
                        }
                    }
                }
            }
        }
        assert!(frames >= 3);
    }
}
