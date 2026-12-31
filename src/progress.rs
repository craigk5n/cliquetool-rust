use std::time::{Duration, Instant};

const UPDATE_INTERVAL: Duration = Duration::from_secs(1);

/// Logs percent complete and estimated time remaining, at most once a second.
pub(crate) struct Progress {
    total: usize,
    done: usize,
    started: Instant,
    updated: Instant,
}

impl Progress {
    pub fn new(total: usize) -> Self {
        let now = Instant::now();
        Self {
            total,
            done: 0,
            started: now,
            updated: now,
        }
    }

    /// Record that one more item is complete.
    pub fn step(&mut self) {
        self.done += 1;
        if self.updated.elapsed() < UPDATE_INTERVAL {
            return;
        }
        self.updated = Instant::now();
        let remaining = self.total.saturating_sub(self.done);
        let eta = self
            .started
            .elapsed()
            .mul_f64(remaining as f64 / self.done as f64);
        log::info!(
            "{}% ({} of {}) {} remaining",
            100 * self.done / self.total.max(1),
            self.done,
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
