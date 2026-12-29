use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::bgm_retry::BgmRetry;
use crate::decode::{self, DecodeError, Pcm};
use crate::mixer::MixerCore;

const CACHE_EXPIRE: Duration = Duration::from_secs(15);
const SWEEP_INTERVAL: Duration = Duration::from_secs(1);

struct CacheEntry {
    pcm: Arc<Pcm>,
    last_used: Instant,
}

/// A track on its way: a whole one takes 0.1 to 0.3 s to decode on a fast desktop (`examples/decode_time.rs`),
/// many frames, so a thread does it and [`SoundManager::tick`] plays it once done. Dropped, its result goes
/// nowhere.
struct BgmDecoding {
    key: String,
    result: mpsc::Receiver<Result<Pcm, DecodeError>>,
}

impl BgmDecoding {
    fn start(key: &str, bytes: Vec<u8>, out_rate: u32) -> std::io::Result<Self> {
        let (sender, result) = mpsc::channel();
        std::thread::Builder::new()
            .name("bgm-decode".to_string())
            .spawn(move || {
                // no one listens any more when another track was asked for meanwhile
                let _ = sender.send(decode::decode(&bytes, out_rate));
            })?;
        Ok(Self {
            key: key.to_string(),
            result,
        })
    }
}

pub struct SoundManager {
    core: Option<Arc<Mutex<MixerCore>>>,
    stream: Option<cpal::Stream>,
    cache: HashMap<String, CacheEntry>,
    failed: HashSet<String>,
    bgm_retry: BgmRetry,
    current_bgm: Option<String>,
    bgm_decoding: Option<BgmDecoding>,
    out_rate: u32,
    last_sweep: Instant,
    dropped_voices: u64,
    paused: bool,
}

impl SoundManager {
    pub fn new(bgm_volume: f32, sfx_volume: f32) -> Self {
        match init_stream(bgm_volume, sfx_volume) {
            Ok((core, stream, out_rate)) => Self {
                core: Some(core),
                stream: Some(stream),
                cache: HashMap::new(),
                failed: HashSet::new(),
                bgm_retry: BgmRetry::default(),
                current_bgm: None,
                bgm_decoding: None,
                out_rate,
                last_sweep: Instant::now(),
                dropped_voices: 0,
                paused: false,
            },
            Err(e) => {
                tracing::warn!("audio disabled: {e}");
                Self::disabled()
            }
        }
    }

    pub fn disabled() -> Self {
        Self {
            core: None,
            stream: None,
            cache: HashMap::new(),
            failed: HashSet::new(),
            bgm_retry: BgmRetry::default(),
            current_bgm: None,
            bgm_decoding: None,
            out_rate: 44100,
            last_sweep: Instant::now(),
            dropped_voices: 0,
            paused: false,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.core.is_some()
    }

    pub fn play_sfx(
        &mut self,
        key: &str,
        gain: f32,
        pan: f32,
        load: impl FnOnce() -> Option<Vec<u8>>,
    ) {
        let Some(core) = &self.core else { return };
        // A paused mixer never advances a voice cursor, so anything accepted here
        // would sit at frame 0 and burst out together on resume.
        if self.paused {
            return;
        }
        if self.failed.contains(key) {
            return;
        }
        let now = Instant::now();
        let pcm = if let Some(entry) = self.cache.get_mut(key) {
            entry.last_used = now;
            entry.pcm.clone()
        } else {
            let Some(bytes) = load() else {
                tracing::warn!("sound not found: {key}");
                self.failed.insert(key.to_string());
                return;
            };
            match decode::decode(&bytes, self.out_rate) {
                Ok(pcm) => {
                    let pcm = Arc::new(pcm);
                    self.cache.insert(
                        key.to_string(),
                        CacheEntry {
                            pcm: pcm.clone(),
                            last_used: now,
                        },
                    );
                    pcm
                }
                Err(e) => {
                    tracing::warn!("failed to decode sound {key}: {e}");
                    self.failed.insert(key.to_string());
                    return;
                }
            }
        };
        if !core.lock().unwrap().play(pcm, gain, pan) {
            self.dropped_voices += 1;
            tracing::trace!(
                "sfx voice pool full, dropped {key} ({} total)",
                self.dropped_voices
            );
        }
    }

    /// Starts `key` once it is decoded; the track before it plays until then
    pub fn play_bgm(&mut self, key: &str, load: impl FnOnce() -> Option<Vec<u8>>) {
        if self.core.is_none() {
            return;
        }
        if self.current_bgm.as_deref() == Some(key) {
            // back to it before the next one was ready
            self.bgm_decoding = None;
            return;
        }
        if self.bgm_decoding.as_ref().is_some_and(|d| d.key == key) {
            return;
        }
        self.bgm_decoding = None;
        let Some(bytes) = load() else {
            tracing::warn!("bgm not found: {key}");
            self.bgm_retry.schedule(key, Instant::now());
            return;
        };
        self.bgm_retry.clear();
        match BgmDecoding::start(key, bytes, self.out_rate) {
            Ok(decoding) => self.bgm_decoding = Some(decoding),
            Err(e) => {
                tracing::warn!("no thread to decode bgm {key}: {e}");
                self.bgm_retry.schedule(key, Instant::now());
            }
        }
    }

    /// Plays the track that finished decoding since the last call
    fn start_decoded_bgm(&mut self) {
        let Some(decoding) = &self.bgm_decoding else {
            return;
        };
        let result = match decoding.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(DecodeError("the decoder died".into())),
            Ok(result) => result,
        };
        let key = std::mem::take(&mut self.bgm_decoding)
            .map(|d| d.key)
            .unwrap_or_default();
        match result {
            Ok(pcm) => {
                if let Some(core) = &self.core {
                    core.lock().unwrap().play_bgm(Arc::new(pcm));
                }
                self.current_bgm = Some(key);
            }
            Err(e) => {
                tracing::warn!("failed to decode bgm {key}: {e}");
                self.bgm_retry.schedule(&key, Instant::now());
            }
        }
    }

    /// The track to re-attempt, once its retry interval has elapsed.
    pub fn take_bgm_retry(&mut self) -> Option<String> {
        self.bgm_retry.take_due(Instant::now())
    }

    pub fn stop_bgm(&mut self) {
        if let Some(core) = &self.core {
            core.lock().unwrap().stop_bgm();
        }
        self.current_bgm = None;
        self.bgm_decoding = None;
        self.bgm_retry.clear();
    }

    pub fn stop_all_sfx(&mut self) {
        if let Some(core) = &self.core {
            core.lock().unwrap().stop_all_sfx();
        }
    }

    pub fn set_stereo(&mut self, stereo: bool) {
        if let Some(core) = &self.core {
            core.lock().unwrap().set_stereo(stereo);
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        if let Some(core) = &self.core {
            core.lock().unwrap().set_paused(paused);
        }
        // a stream that plays silence keeps a handheld's audio hardware, and the handheld, awake
        if let Some(stream) = &self.stream {
            let result = if paused {
                stream.pause().map_err(|e| e.to_string())
            } else {
                stream.play().map_err(|e| e.to_string())
            };
            if let Err(e) = result {
                tracing::warn!("audio stream: {e}");
            }
        }
    }

    pub fn set_volumes(&mut self, bgm: f32, sfx: f32) {
        if let Some(core) = &self.core {
            core.lock().unwrap().set_masters(bgm, sfx);
        }
    }

    /// Once a frame
    pub fn tick(&mut self) {
        self.start_decoded_bgm();
        let now = Instant::now();
        if now.duration_since(self.last_sweep) >= SWEEP_INTERVAL {
            self.last_sweep = now;
            self.sweep(now);
        }
    }

    fn sweep(&mut self, now: Instant) {
        self.cache
            .retain(|_, entry| now.duration_since(entry.last_used) < CACHE_EXPIRE);
    }
}

fn init_stream(
    bgm_volume: f32,
    sfx_volume: f32,
) -> Result<(Arc<Mutex<MixerCore>>, cpal::Stream, u32), String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("no output device".to_string())?;
    let default = device.default_output_config().map_err(|e| e.to_string())?;
    let config = if default.sample_format() == cpal::SampleFormat::F32 {
        default
    } else {
        device
            .supported_output_configs()
            .map_err(|e| e.to_string())?
            .find(|c| c.sample_format() == cpal::SampleFormat::F32)
            .map(|c| c.with_max_sample_rate())
            .ok_or("no f32 output config".to_string())?
    };
    let out_rate = config.sample_rate().0;
    let out_channels = config.channels() as usize;
    let core = Arc::new(Mutex::new(MixerCore::new(out_rate, bgm_volume, sfx_volume)));
    let cb_core = core.clone();
    let stream = device
        .build_output_stream(
            &config.config(),
            move |data: &mut [f32], _| match cb_core.try_lock() {
                Ok(mut mixer) => mixer.render(data, out_channels),
                Err(_) => data.fill(0.0),
            },
            |e| tracing::warn!("audio stream error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((core, stream, out_rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_sweep_expires_stale_entries_but_arc_stays_alive() {
        let mut m = SoundManager::disabled();
        let pcm = Arc::new(Pcm {
            samples: vec![0.0; 10],
            channels: 1,
        });
        let playing = pcm.clone();
        let now = Instant::now();
        m.cache.insert(
            "old.wav".into(),
            CacheEntry {
                pcm,
                last_used: now - Duration::from_secs(20),
            },
        );
        m.cache.insert(
            "fresh.wav".into(),
            CacheEntry {
                pcm: Arc::new(Pcm {
                    samples: vec![0.0; 10],
                    channels: 1,
                }),
                last_used: now,
            },
        );
        m.sweep(now);
        assert!(!m.cache.contains_key("old.wav"));
        assert!(m.cache.contains_key("fresh.wav"));
        assert_eq!(playing.frames(), 10);
    }

    /// A mixer-backed manager with no output stream.
    fn silent(out_rate: u32) -> SoundManager {
        let mut m = SoundManager::disabled();
        m.core = Some(Arc::new(Mutex::new(MixerCore::new(out_rate, 1.0, 1.0))));
        m.out_rate = out_rate;
        m
    }

    fn active_voices(m: &SoundManager) -> usize {
        m.core.as_ref().unwrap().lock().unwrap().active_sfx_voices()
    }

    #[test]
    fn sfx_requested_while_paused_is_discarded_not_deferred() {
        let mut m = silent(22050);
        let wav = || Some(crate::decode::wav_pcm16(22050, 1, 2205));

        m.set_paused(true);
        for _ in 0..5 {
            m.play_sfx("hit.wav", 1.0, 0.0, wav);
        }
        assert_eq!(active_voices(&m), 0);
        assert!(m.cache.is_empty());

        m.set_paused(false);
        m.play_sfx("hit.wav", 1.0, 0.0, wav);
        assert_eq!(active_voices(&m), 1);
    }

    /// Frames until the track on its way was played or given up
    fn wait_for_decode(m: &mut SoundManager) {
        let start = Instant::now();
        while m.bgm_decoding.is_some() {
            assert!(start.elapsed() < Duration::from_secs(20), "still decoding");
            std::thread::sleep(Duration::from_millis(1));
            m.tick();
        }
    }

    #[test]
    fn a_track_is_decoded_aside_and_plays_once_ready() {
        let mut m = silent(22050);
        let wav = || Some(crate::decode::wav_pcm16(22050, 1, 2205));

        m.play_bgm("01.mp3", wav);
        assert_eq!(m.current_bgm, None, "the caller does not wait for it");
        m.play_bgm("01.mp3", || panic!("read again while it decodes"));
        wait_for_decode(&mut m);
        assert_eq!(m.current_bgm.as_deref(), Some("01.mp3"));
        m.play_bgm("01.mp3", || panic!("read again while it plays"));
    }

    #[test]
    fn the_track_asked_for_last_is_the_one_that_plays() {
        let mut m = silent(22050);
        let wav = || Some(crate::decode::wav_pcm16(22050, 1, 2205));

        m.play_bgm("01.mp3", wav);
        m.play_bgm("02.mp3", wav);
        wait_for_decode(&mut m);
        assert_eq!(m.current_bgm.as_deref(), Some("02.mp3"));

        // on the way to a third, back to the one still playing
        m.play_bgm("03.mp3", wav);
        m.play_bgm("02.mp3", || panic!("it is playing"));
        assert!(m.bgm_decoding.is_none());
        assert_eq!(m.current_bgm.as_deref(), Some("02.mp3"));

        m.play_bgm("03.mp3", wav);
        m.stop_bgm();
        wait_for_decode(&mut m);
        assert_eq!(m.current_bgm, None, "stopped, nothing starts by itself");
    }

    #[test]
    fn a_track_that_does_not_decode_is_tried_again_and_the_last_one_plays_on() {
        let mut m = silent(22050);
        m.play_bgm("01.mp3", || Some(crate::decode::wav_pcm16(22050, 1, 2205)));
        wait_for_decode(&mut m);
        m.play_bgm("bad.mp3", || Some(vec![0; 64]));
        wait_for_decode(&mut m);
        assert_eq!(m.current_bgm.as_deref(), Some("01.mp3"));
        let later = Instant::now() + crate::bgm_retry::BGM_RETRY_INTERVAL;
        assert_eq!(m.bgm_retry.take_due(later).as_deref(), Some("bad.mp3"));
    }

    #[test]
    fn disabled_manager_is_noop() {
        let mut m = SoundManager::disabled();
        assert!(!m.is_enabled());
        m.play_sfx("x.wav", 1.0, 0.0, || Some(vec![0u8; 4]));
        m.play_bgm("01.mp3", || None);
        m.stop_bgm();
        m.set_volumes(0.5, 0.5);
        m.tick();
        assert!(m.cache.is_empty());
    }
}
