use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const UPDATE_INTERVAL: Duration = Duration::from_secs(1);

/// Logs percent complete and estimated time remaining, at most once a second.
/// Can be shared between threads.
pub(crate) struct Progress {
    total: usize,
    done: AtomicUsize,
    started: Instant,
    updated: Mutex<Instant>,
}

impl Progress {
    pub fn new(total: usize) -> Self {
        let now = Instant::now();
        Self {
            total,
            done: AtomicUsize::new(0),
            started: now,
            updated: Mutex::new(now),
        }
    }

    /// Record that one more item is complete.
    pub fn step(&self) {
        let done = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        // Checking the time for each of millions of items would be slow.
        if !done.is_multiple_of(self.total / 1000 + 1) {
            return;
        }
        // If another thread holds the lock, it is already doing this.
        let Ok(mut updated) = self.updated.try_lock() else {
            return;
        };
        if updated.elapsed() < UPDATE_INTERVAL {
            return;
        }
        *updated = Instant::now();
        let remaining = self.total.saturating_sub(done);
        let eta = self
            .started
            .elapsed()
            .mul_f64(remaining as f64 / done as f64);
        log::info!(
            "{}% ({} of {}) {} remaining",
            100 * done / self.total.max(1),
            done,
            self.total,
            format_duration(eta)
        );
    }

    pub fn finish(self, phase: &str) {
        log::debug!(
            "{phase} processing time: {}",
            format_duration(self.started.elapsed())
        );
    }
}

fn format_duration(duration: Duration) -> String {
    let secs = duration.as_secs();
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_hours_minutes_seconds() {
        assert_eq!(
            format_duration(Duration::from_secs(3 * 3600 + 125)),
            "03:02:05"
        );
    }
}
