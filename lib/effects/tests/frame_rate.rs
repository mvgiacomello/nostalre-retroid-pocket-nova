//! Every effect the factory makes, played at 30, 60 and 120 frames a second: how long it lives and what it draws
//! may not depend on the rate (`frame_rate` in config.json).

use models::enums::EnumWithNumberValue;
use models::enums::effect_id::EffectId;
use nostalre_effects::spec::EffectAnchor;
use nostalre_effects::{
    EffectDrawList, EffectRenderCtx, EffectStatus, EffectUpdateCtx, make_effect,
};

const CASTER: [f32; 3] = [10.0, 0.0, 20.0];
const TARGET: [f32; 3] = [60.0, 0.0, 50.0];
/// An effect still alive then is one that is held
const WATCHED_SECS: u32 = 8;
/// When the drawings are compared, in seconds
const LOOKS: [f32; 6] = [0.1, 0.3, 0.6, 1.2, 2.5, 5.0];
/// What blinks may do so this much earlier or later: a frame at 30 a second, and a bit
const LATE: f32 = 0.04;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    drawn: usize,
    /// The farthest a number of the drawing goes: where, how big, how strong
    reach: f32,
}

struct Played {
    /// Seconds; `None` when it never ended
    life: Option<f32>,
    /// Every frame drawn within [`LATE`] of each of [`LOOKS`]
    looks: [Vec<Look>; LOOKS.len()],
}

fn reach(draws: &EffectDrawList) -> f32 {
    let text = format!("{:?}{:?}", draws.primitives, draws.behind);
    text.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .filter(|number| number.contains('.'))
        .filter_map(|number| number.parse::<f32>().ok())
        .fold(0.0, |most, n| most.max(n.abs()))
}

fn play(id: EffectId, anchor: EffectAnchor, rate: u32) -> Option<Played> {
    let mut effect = make_effect(id, anchor, Some(3), Some([5.0, 10.0]), None)?;
    effect.set_link_endpoints(CASTER, TARGET);
    let mut played = Played {
        life: None,
        looks: Default::default(),
    };
    for frame in 1..=WATCHED_SECS * rate {
        let now = frame as f32 / rate as f32;
        let status = effect.update(&EffectUpdateCtx {
            delta: 1.0 / rate as f32,
            camera_target: Some(CASTER),
            caster_yaw: Some(0.0),
        });
        if status == EffectStatus::Dead {
            played.life = Some(now);
            break;
        }
        for (at, looks) in LOOKS.iter().zip(&mut played.looks) {
            if (now - at).abs() > LATE {
                continue;
            }
            let mut draws = EffectDrawList::new();
            effect.collect_draws(
                &mut draws,
                &EffectRenderCtx {
                    camera: Default::default(),
                    screen_w: 800.0,
                    screen_h: 600.0,
                    elapsed: now,
                },
            );
            looks.push(Look {
                drawn: draws.primitives.len() + draws.behind.len(),
                reach: reach(&draws),
            });
        }
    }
    Some(played)
}

/// Motes that wander at random draw other numbers at another rate: only how long they live is compared
const WANDERING: [EffectId; 4] = [
    EffectId::Level993,
    EffectId::Level994,
    EffectId::Green993,
    EffectId::MapGhost,
];

/// Some frame of `a` looks like some frame of `b`
fn alike(a: &[Look], b: &[Look]) -> bool {
    a.is_empty()
        || b.is_empty()
        || a.iter().any(|a| {
            b.iter().any(|b| {
                a.drawn.abs_diff(b.drawn) <= 1.max(a.drawn / 5)
                    && (a.reach - b.reach).abs() <= 1.0_f32.max(a.reach * 0.1)
            })
        })
}

/// How many effects were made of `ids`, and what differs from 60 frames a second
fn compare(ids: &[EffectId]) -> (usize, Vec<String>) {
    let anchors = [
        EffectAnchor::Point(CASTER),
        EffectAnchor::Trail {
            from: CASTER,
            to: TARGET,
        },
    ];
    let mut seen = 0;
    let mut wrong = Vec::new();
    for &id in ids {
        for anchor in anchors {
            let Some(at_60) = play(id, anchor, 60) else {
                continue;
            };
            seen += 1;
            for rate in [30, 120] {
                let other = play(id, anchor, rate).expect("made at 60");
                let as_long = match (at_60.life, other.life) {
                    (Some(a), Some(b)) => (a - b).abs() < 0.07,
                    (a, b) => a == b,
                };
                if !as_long {
                    wrong.push(format!(
                        "{id:?} at {rate}: lives {:?} s, {:?} at 60",
                        other.life, at_60.life
                    ));
                }
                for ((a, b), at) in at_60.looks.iter().zip(&other.looks).zip(LOOKS) {
                    if !WANDERING.contains(&id) && !alike(a, b) {
                        wrong.push(format!("{id:?} at {rate}, {at} s in: {b:?}, {a:?} at 60"));
                    }
                }
            }
        }
    }
    (seen, wrong)
}

#[test]
fn every_effect_lives_and_looks_the_same_at_every_frame_rate() {
    let ids: Vec<EffectId> = (0..12_000)
        .filter_map(|id| EffectId::try_from_value(id).ok())
        .collect();
    let parts: Vec<_> = std::thread::scope(|threads| {
        let started: Vec<_> = ids
            .chunks(ids.len().div_ceil(4))
            .map(|ids| threads.spawn(|| compare(ids)))
            .collect();
        started.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let seen: usize = parts.iter().map(|(seen, _)| seen).sum();
    let wrong: Vec<String> = parts.into_iter().flat_map(|(_, wrong)| wrong).collect();
    assert!(seen > 3000, "only {seen} effects were made");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
