use std::time::{Duration, Instant};

use super::{NetworkShared, publish_transfer};

/// Throttles snapshot progress updates to ~10 Hz and maintains a smoothed
/// transfer speed for the UI and ETA calculation.
pub(super) struct ProgressReporter {
    last_emit: Instant,
    last_sample: Instant,
    last_bytes: u64,
    speed: u64,
}

impl ProgressReporter {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            last_emit: now,
            last_sample: now,
            last_bytes: 0,
            speed: 0,
        }
    }

    pub fn update(
        &mut self,
        shared: &NetworkShared,
        transfer_id: &str,
        transferred: u64,
        completed_files: u32,
        force: bool,
    ) {
        let now = Instant::now();
        if !force && now.duration_since(self.last_emit) < Duration::from_millis(100) {
            return;
        }
        let elapsed = now.duration_since(self.last_sample).as_secs_f64();
        let delta = transferred.saturating_sub(self.last_bytes);
        let instant = if elapsed > 0.0 {
            delta as f64 / elapsed
        } else {
            0.0
        };
        self.speed = if self.speed == 0 {
            instant as u64
        } else {
            ((self.speed as f64 * 0.35) + (instant * 0.65)) as u64
        };
        self.last_emit = now;
        self.last_sample = now;
        self.last_bytes = transferred;
        let speed = self.speed;

        publish_transfer(shared, transfer_id, move |view| {
            view.transferred_bytes = transferred.max(view.transferred_bytes);
            view.completed_files = completed_files.max(view.completed_files);
            if !view.status.is_terminal() {
                view.speed_bytes_per_sec = speed;
            }
        });
    }
}
