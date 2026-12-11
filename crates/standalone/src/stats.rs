use std::{
    fmt,
    sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
    time::Duration,
};

/// Right-inclusive bins: a callback using exactly its deadline still met it.
fn bucket(percent: f64) -> usize {
    if percent > 150. {
        11
    } else if percent > 100. {
        10
    } else {
        ((percent / 10.).ceil() as usize).saturating_sub(1)
    }
}
pub struct Stats {
    histogram: [AtomicU64; 12],
    callbacks: AtomicU64,
    worst: AtomicU64,
    min: AtomicUsize,
    max: AtomicUsize,
    pub xruns: AtomicU64,
}
impl Default for Stats {
    fn default() -> Self {
        Self {
            histogram: Default::default(),
            callbacks: 0.into(),
            worst: 0.into(),
            min: usize::MAX.into(),
            max: 0.into(),
            xruns: 0.into(),
        }
    }
}
impl Stats {
    pub fn record(&self, time: Duration, frames: usize, rate: u32) {
        self.callbacks.fetch_add(1, Relaxed);
        self.min.fetch_min(frames, Relaxed);
        self.max.fetch_max(frames, Relaxed);
        if frames > 0 {
            let percent = time.as_secs_f64() * f64::from(rate) * 100. / frames as f64;
            self.histogram[bucket(percent)].fetch_add(1, Relaxed);
            self.worst.fetch_max(percent.to_bits(), Relaxed);
        }
    }
}
impl fmt::Display for Stats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let min = self.min.load(Relaxed);
        write!(
            f,
            "callbacks {} frames {}..{} xruns {} worst {:.2}% deadline bins",
            self.callbacks.load(Relaxed),
            if min == usize::MAX { 0 } else { min },
            self.max.load(Relaxed),
            self.xruns.load(Relaxed),
            f64::from_bits(self.worst.load(Relaxed))
        )?;
        for (label, count) in [
            "0-10", "10-20", "20-30", "30-40", "40-50", "50-60", "60-70", "70-80", "80-90",
            "90-100", "100-150", ">150",
        ]
        .into_iter()
        .zip(&self.histogram)
        {
            write!(f, " {label}%={}", count.load(Relaxed))?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges() {
        assert_eq!(bucket(0.), 0);
        for i in 1..=10 {
            let edge = i as f64 * 10.;
            assert_eq!(bucket(edge), i - 1);
            assert_eq!(bucket(edge + 0.001), i);
        }
        assert_eq!(bucket(150.), 10);
        assert_eq!(bucket(150.001), 11);
    }
}
