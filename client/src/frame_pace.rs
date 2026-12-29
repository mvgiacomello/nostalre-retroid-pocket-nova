//! When the next frame is due: the previous one's due time plus the interval, not the time it was noticed plus
//! the interval. Counted from "now", every late wake-up pushed all later frames back, so 60 frames a second
//! drifted against the panel's refresh and some frames stayed up for three refreshes instead of two.

use std::time::{Duration, Instant};

/// The rates the client is made for; any other in the config is read as the default
const RATES: [u32; 3] = [30, 60, 120];
pub(crate) const DEFAULT_RATE: u32 = 60;

pub(crate) struct FramePacer {
    interval: Duration,
    due: Instant,
}

impl FramePacer {
    pub(crate) fn new(rate: u32, now: Instant) -> Self {
        let rate = if RATES.contains(&rate) {
            rate
        } else {
            tracing::warn!("frame_rate {rate} is not one of {RATES:?}, using {DEFAULT_RATE}");
            DEFAULT_RATE
        };
        Self {
            interval: Duration::from_secs(1) / rate,
            due: now,
        }
    }

    /// Whether a frame is due, which then moves the due time on
    pub(crate) fn take(&mut self, now: Instant) -> bool {
        if now < self.due {
            return false;
        }
        self.due += self.interval;
        // a whole frame behind (a map load, the app off screen): start over, no burst of frames to catch up
        if self.due <= now {
            self.due = now + self.interval;
        }
        true
    }

    pub(crate) fn due(&self) -> Instant {
        self.due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn late_wake_ups_do_not_add_up() {
        let start = Instant::now();
        let mut pacer = FramePacer::new(60, start);
        for _ in 0..600 {
            // every wake-up 2 ms late
            assert!(pacer.take(pacer.due() + ms(2)));
        }
        let ten_secs = pacer.due() - start;
        assert!(
            ten_secs.abs_diff(Duration::from_secs(10)) < ms(1),
            "600 frames in {ten_secs:?}"
        );
    }

    #[test]
    fn no_frame_before_it_is_due() {
        let start = Instant::now();
        let mut pacer = FramePacer::new(30, start);
        assert!(pacer.take(start));
        assert!(!pacer.take(start + ms(33)));
        assert!(pacer.take(start + ms(34)));
    }

    #[test]
    fn a_long_stall_is_not_caught_up_in_a_burst() {
        let start = Instant::now();
        let mut pacer = FramePacer::new(60, start);
        assert!(pacer.take(start));
        let back = start + Duration::from_secs(5);
        assert!(pacer.take(back));
        assert!(!pacer.take(back + ms(1)));
        assert_eq!(pacer.due(), back + Duration::from_secs(1) / 60);
    }

    #[test]
    fn a_rate_the_client_is_not_made_for_is_the_default() {
        let now = Instant::now();
        let interval = |rate| FramePacer::new(rate, now).interval;
        assert_eq!(interval(120), Duration::from_secs(1) / 120);
        assert_eq!(interval(0), Duration::from_secs(1) / 60);
        assert_eq!(interval(1000), Duration::from_secs(1) / 60);
    }
}
