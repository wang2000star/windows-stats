//! Time-weighted CPU utilization, independent of the short chart history.
use std::collections::VecDeque;

const WINDOWS: [u64; 3] = [60_000, 300_000, 900_000];

#[derive(Default)]
pub(super) struct Averages {
    last_ms: Option<u64>,
    // Absolute start time and utilization for each contiguous interval.
    intervals: VecDeque<(u64, f64)>,
}

impl Averages {
    pub(super) fn record(&mut self, now: u64, load: Option<f64>) -> ([Option<f64>; 3], u16) {
        let start = self.last_ms.replace(now);
        let mut result = [None; 3];
        let Some((start, value)) = start.zip(load).filter(|(t, v)| {
            (1..=5000).contains(&now.saturating_sub(*t)) && (0.0..=100.0).contains(v)
        }) else {
            self.intervals.clear();
            return (result, 0);
        };
        self.intervals.push_back((start, value));
        while self
            .intervals
            .get(1)
            .is_some_and(|&(t, _)| now - t >= WINDOWS[2])
        {
            self.intervals.pop_front();
        }

        // Split intervals crossing a window edge instead of counting a late
        // sample as a full second. At most 15 min of one-second readings.
        let mut elapsed = 0;
        let mut weighted = 0.;
        let mut i = 0;
        for &(t, value) in self.intervals.iter().rev() {
            let end = (now - t).min(WINDOWS[2]);
            while i < WINDOWS.len() && end >= WINDOWS[i] {
                weighted += value * (WINDOWS[i] - elapsed) as f64;
                elapsed = WINDOWS[i];
                result[i] = Some(weighted / elapsed as f64);
                i += 1;
            }
            weighted += value * (end - elapsed) as f64;
            elapsed = end;
        }
        // The first column shows its actual length during warm-up.
        if i == 0 {
            result[0] = Some(weighted / elapsed as f64);
        }
        (result, (elapsed / 1000) as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_window_weights_elapsed_time_and_resets_after_gaps() {
        let mut a = Averages::default();
        a.record(0, None);
        a.record(1000, Some(80.));
        assert_eq!(a.record(4000, Some(0.)), ([Some(20.), None, None], 4));
        assert_eq!(a.record(15000, Some(40.)), ([None; 3], 0));
        assert_eq!(a.record(16000, Some(30.)).0[0], Some(30.));
        assert_eq!(a.record(17000, None), ([None; 3], 0));
    }
    #[test]
    fn windows_clip_boundaries_and_evict_old_intervals() {
        let mut a = Averages::default();
        a.record(0, None);
        for i in 1..=900 {
            let load = if i <= 600 {
                0.
            } else if i <= 840 {
                50.
            } else {
                100.
            };
            let (means, _) = a.record(i * 1000, Some(load));
            if i == 900 {
                assert_eq!(means, [Some(100.), Some(60.), Some(20.)]);
            }
        }
        let (m, span) = a.record(901500, Some(0.));
        assert_eq!(span, 900);
        assert_eq!(m, [Some(97.5), Some(59.75), Some(20.)]);
        assert_eq!(a.intervals.len(), 900);
    }
}
