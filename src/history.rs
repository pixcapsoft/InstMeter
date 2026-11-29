use std::collections::VecDeque;

/// Keep enough samples for the longest range offered in the menu.
pub const RETENTION_SECS: f64 = 6.0 * 60.0 * 60.0;

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// Seconds since the sampler started.
    pub t: f64,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
}

#[derive(Default)]
pub struct History {
    samples: VecDeque<Sample>,
}

impl History {
    pub fn push(&mut self, t: f64, down: f64, up: f64) {
        self.samples.push_back(Sample { t, down, up });
        let cutoff = t - RETENTION_SECS;
        while self.samples.front().is_some_and(|s| s.t < cutoff) {
            self.samples.pop_front();
        }
    }

    pub fn last_t(&self) -> Option<f64> {
        self.samples.back().map(|s| s.t)
    }

    /// Reduce the samples in `[now - range, now]` to at most `buckets` points.
    /// Each bucket keeps the peak speed so short spikes stay visible.
    pub fn buckets(&self, now: f64, range: f64, buckets: usize) -> Vec<Sample> {
        if buckets == 0 || range <= 0.0 {
            return Vec::new();
        }
        let start = now - range;
        let mut peaks: Vec<Option<Sample>> = vec![None; buckets];

        for s in self.samples.iter().filter(|s| s.t >= start && s.t <= now) {
            let fraction = (s.t - start) / range;
            let index = ((fraction * buckets as f64) as usize).min(buckets - 1);
            match &mut peaks[index] {
                Some(peak) => {
                    peak.t = s.t;
                    peak.down = peak.down.max(s.down);
                    peak.up = peak.up.max(s.up);
                }
                slot @ None => *slot = Some(*s),
            }
        }

        peaks
            .into_iter()
            .enumerate()
            .filter_map(|(i, sample)| {
                sample.map(|mut s| {
                    // Plot the bucket at its center so the line is evenly spaced.
                    s.t = start + (i as f64 + 0.5) * range / buckets as f64;
                    s
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_samples_older_than_retention() {
        let mut history = History::default();
        history.push(0.0, 1.0, 1.0);
        history.push(RETENTION_SECS + 1.0, 2.0, 2.0);
        assert_eq!(history.samples.len(), 1);
        assert_eq!(history.last_t(), Some(RETENTION_SECS + 1.0));
    }

    #[test]
    fn buckets_keep_peak_values() {
        let mut history = History::default();
        history.push(10.0, 100.0, 10.0);
        history.push(11.0, 900.0, 20.0);
        history.push(19.0, 200.0, 30.0);
        let buckets = history.buckets(20.0, 10.0, 2);
        assert_eq!(buckets.len(), 2);
        let max_down = buckets.iter().map(|s| s.down).fold(0.0, f64::max);
        let max_up = buckets.iter().map(|s| s.up).fold(0.0, f64::max);
        assert_eq!(max_down, 900.0);
        assert_eq!(max_up, 30.0);
    }

    #[test]
    fn buckets_ignore_out_of_range_samples() {
        let mut history = History::default();
        history.push(1.0, 1.0, 1.0);
        history.push(100.0, 2.0, 2.0);
        let buckets = history.buckets(100.0, 10.0, 10);
        assert_eq!(buckets.len(), 1);
        assert_eq!(buckets[0].down, 2.0);
    }
}
