use std::time::{SystemTime, UNIX_EPOCH};
use tracing::info;

/// Time synchronization manager
pub struct TimeSync {
    /// Estimated clock offset: client_time = server_time + offset
    offset: i64,
    /// Last measured round-trip time in milliseconds
    rtt: u64,
    /// Number of sync samples collected
    samples: usize,
}

impl TimeSync {
    pub fn new() -> Self {
        Self {
            offset: 0,
            rtt: 0,
            samples: 0,
        }
    }

    /// Get current local time in milliseconds since epoch
    pub fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    }

    /// Process a pong response to update time sync
    ///
    /// Algorithm:
    /// 1. Calculate RTT = (now - client_time_sent)
    /// 2. Estimate one-way latency = RTT / 2
    /// 3. Calculate offset = server_time - (client_time + latency)
    pub fn process_pong(&mut self, client_time_sent: u64, server_time: u64) {
        let now = Self::now();
        let rtt = now.saturating_sub(client_time_sent);
        let one_way_latency = rtt / 2;

        // Server time when the pong was sent (approximately)
        let adjusted_server_time = server_time + one_way_latency;

        // Calculate offset: how much to add to server time to get client time
        let offset = now as i64 - adjusted_server_time as i64;

        // Use exponential moving average for smoothing
        if self.samples == 0 {
            self.offset = offset;
            self.rtt = rtt;
        } else {
            // Weight: 0.2 for new sample, 0.8 for existing estimate
            self.offset = ((self.offset * 4) + offset) / 5;
            self.rtt = ((self.rtt * 4) + rtt) / 5;
        }

        self.samples += 1;

        info!(
            "Time sync update: offset={}ms, rtt={}ms (sample #{})",
            self.offset, self.rtt, self.samples
        );
    }

    /// Convert server timestamp to local time
    pub fn server_to_local(&self, server_time: u64) -> u64 {
        (server_time as i64 + self.offset).max(0) as u64
    }

    /// Convert local time to server time
    pub fn local_to_server(&self, local_time: u64) -> u64 {
        (local_time as i64 - self.offset).max(0) as u64
    }

    /// Get the current server time estimate
    pub fn server_now(&self) -> u64 {
        self.local_to_server(Self::now())
    }

    /// Get clock offset
    pub fn offset(&self) -> i64 {
        self.offset
    }

    /// Get round-trip time
    pub fn rtt(&self) -> u64 {
        self.rtt
    }

    /// Calculate how long to wait until a server timestamp
    pub fn delay_until(&self, server_timestamp: u64) -> i64 {
        let local_target = self.server_to_local(server_timestamp);
        let now = Self::now();
        local_target as i64 - now as i64
    }
}

impl Default for TimeSync {
    fn default() -> Self {
        Self::new()
    }
}

/// Drift correction strategy:
///
/// Every 10 seconds, check the playback position against expected position:
/// - If drift > 1 second: perform absolute seek
/// - If drift 200-1000ms: briefly adjust playback rate (e.g., 1.05x for 5s) to catch up
/// - If drift < 200ms: ignore (within acceptable tolerance)
///
/// This prevents accumulation of small errors while avoiding jarring seeks.
pub struct DriftCorrector {
    last_correction: u64,
    correction_interval: u64, // milliseconds
}

impl DriftCorrector {
    pub fn new(correction_interval_ms: u64) -> Self {
        Self {
            last_correction: TimeSync::now(),
            correction_interval: correction_interval_ms,
        }
    }

    /// Check if it's time to perform drift correction
    pub fn should_check(&mut self) -> bool {
        let now = TimeSync::now();
        if now - self.last_correction >= self.correction_interval {
            self.last_correction = now;
            true
        } else {
            false
        }
    }

    /// Calculate correction action based on drift
    pub fn calculate_correction(&self, drift_ms: i64) -> CorrectionAction {
        let abs_drift = drift_ms.abs();

        if abs_drift > 1000 {
            // Large drift: seek
            CorrectionAction::Seek
        } else if abs_drift > 200 {
            // Medium drift: adjust playback rate temporarily
            let rate = if drift_ms > 0 {
                1.05 // Speed up to catch up
            } else {
                0.95 // Slow down
            };
            CorrectionAction::AdjustRate(rate)
        } else {
            // Small drift: acceptable
            CorrectionAction::None
        }
    }
}

impl Default for DriftCorrector {
    fn default() -> Self {
        Self::new(10000) // 10 seconds
    }
}

#[derive(Debug, Clone, Copy)]
pub enum CorrectionAction {
    None,
    Seek,
    AdjustRate(f64),
}
