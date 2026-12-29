//! How long music takes to decode, the measure behind decoding it on a thread of its own
//! (`nostalre_audio::SoundManager::play_bgm`):
//! `cargo run --release -p nostalre-audio --example decode_time -- <track.mp3>...`

use std::time::Instant;

/// What Android's mixers and most desktops run at
const OUT_RATE: u32 = 48_000;

fn main() {
    for path in std::env::args().skip(1) {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("{path}: {e}");
                continue;
            }
        };
        let start = Instant::now();
        match nostalre_audio::decode::decode(&bytes, OUT_RATE) {
            Ok(pcm) => println!(
                "{path}: {:.0} s of music, {:.0} MB decoded, {:.0} ms",
                pcm.frames() as f64 / f64::from(OUT_RATE),
                (pcm.samples.len() * size_of::<f32>()) as f64 / 1e6,
                start.elapsed().as_secs_f64() * 1000.0
            ),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
}
