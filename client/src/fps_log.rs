//! Frames per second in the log, once a second, when SOLO_FPS_LOG is set (env.txt on Android): what the native
//! skill spam test (Ragnarok Solo's scripts/test-skill-spam-native.sh) reads. Its `fps N` line ends there, as the
//! scripts match it whole; the times between the frames have a line of their own.

use std::time::{Duration, Instant};

/// A frame up longer than this missed a refresh at 60 a second
const SLOW: Duration = Duration::from_millis(20);

/// The times between a second's frames
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct FrameTimes {
    frames: u32,
    total: Duration,
    slow: u32,
    worst: Duration,
}

impl FrameTimes {
    fn add(&mut self, time: Duration) {
        self.frames += 1;
        self.total += time;
        self.slow += u32::from(time > SLOW);
        self.worst = self.worst.max(time);
    }
}

impl std::fmt::Display for FrameTimes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ms = |time: Duration| time.as_secs_f64() * 1000.0;
        write!(
            f,
            "frames {}, average {:.1} ms, over {} ms {}, worst {:.1} ms",
            self.frames,
            ms(self.total) / f64::from(self.frames.max(1)),
            SLOW.as_millis(),
            self.slow,
            ms(self.worst)
        )
    }
}

pub(crate) struct FpsLog {
    on: bool,
    /// The last frame's time; none until the first
    last: Option<Instant>,
    times: FrameTimes,
}

impl FpsLog {
    pub(crate) fn from_env() -> Self {
        Self::new(std::env::var_os("SOLO_FPS_LOG").is_some())
    }

    fn new(on: bool) -> Self {
        Self {
            on,
            last: None,
            times: FrameTimes::default(),
        }
    }

    pub(crate) fn frame(&mut self, now: Instant) {
        if let Some(times) = self.count(now) {
            tracing::info!("fps {}", times.frames);
            tracing::info!("frame times: {times}");
        }
    }

    /// The second's times once it is over
    fn count(&mut self, now: Instant) -> Option<FrameTimes> {
        if !self.on {
            return None;
        }
        let last = self.last.replace(now)?;
        self.times.add(now.duration_since(last));
        (self.times.total >= Duration::from_secs(1)).then(|| std::mem::take(&mut self.times))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_counts_its_slow_frames_and_keeps_the_worst() {
        let mut log = FpsLog::new(true);
        let mut now = Instant::now();
        assert_eq!(log.count(now), None);
        let mut second = None;
        for frame in 0..57 {
            let ms = match frame {
                10 => 25,
                20 => 40,
                _ => 17,
            };
            assert_eq!(second, None, "not before the second is over");
            now += Duration::from_millis(ms);
            second = log.count(now);
        }
        let times = second.expect("the second is over");
        assert_eq!(times.frames, 57);
        assert_eq!(
            times.to_string(),
            "frames 57, average 17.5 ms, over 20 ms 2, worst 40.0 ms"
        );
        assert_eq!(log.times, FrameTimes::default(), "the next one starts over");
    }

    #[test]
    fn nothing_is_counted_when_off() {
        let mut log = FpsLog::new(false);
        let now = Instant::now();
        assert_eq!(log.count(now), None);
        assert_eq!(log.count(now + Duration::from_secs(5)), None);
    }
}
