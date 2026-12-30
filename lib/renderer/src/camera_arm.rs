//! The third-person camera's arm, from the character's middle to the eye: it gets shorter and steeper where the ground,
//! the water, the map's edge or a wall is in its way. The zoom and tilt the player set stay as they are. World Y grows
//! downwards.

use crate::third_person::{LOOK_HEIGHT, distance_direction};
use glam::{Vec2, Vec3};

/// Between two looks along the arm
const STEP: f32 = 2.5;
/// The eye stays this far over the ground and the water
const OVER_GROUND: f32 = 5.0;
/// Never nearer, whatever is there
pub const SHORTEST: f32 = 12.0;
/// The arm is long enough at this, or at the player's own zoom
const ENOUGH: f32 = 60.0;
/// A steeper arm goes back to the player's tilt only where this much is free, or it would go up and down
const ENOUGH_AGAIN: f32 = 75.0;
const STEEPER: f32 = 10.0;
const STEEPEST: f32 = 70.0;
const UP_RATE: f32 = 8.0;
const DOWN_RATE: f32 = 2.0;
/// Seconds the eye takes to come in from behind a wall or a rock: both are cut away before the player meanwhile
const WALL_TIME: f32 = 0.12;
/// Free for so long before the eye goes out again: posts passed by do not pump it
const CLEAR_TIME: f32 = 0.3;
const OUT_RATE: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// Of the ground or the water on it
    pub top: f32,
    /// Black or bare round a room, with nothing in it (`relief`): the eye may be there
    pub hollow: bool,
}

/// What the arm can run into
pub struct Surroundings<'a> {
    /// The ground at (x, z), none off the map
    pub ground: &'a dyn Fn(Vec2) -> Option<Ground>,
    /// How far from the first point a wall is on the way to the second
    pub wall: &'a dyn Fn(Vec3, Vec3) -> Option<f32>,
}

/// What the player asks for
#[derive(Clone, Copy)]
pub(crate) struct Wanted {
    pub look: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Arm {
    pub length: f32,
    /// Steeper than the player's tilt by this
    pub lift: f32,
    lift_to: f32,
    /// Something keeps it short
    held: bool,
    clear_for: f32,
}

impl Arm {
    /// The arm `seconds` after `before`, none at a map's or the view's start: then it is there at once
    pub fn after(before: Option<Self>, want: Wanted, around: &Surroundings, seconds: f32) -> Self {
        let mut arm = before.unwrap_or(Self {
            length: want.distance,
            lift: 0.0,
            lift_to: 0.0,
            held: false,
            clear_for: 0.0,
        });
        arm.tilt(want, around, before.is_some().then_some(seconds));

        let pitch = want.pitch + arm.lift;
        let clear = ground_reach(want, pitch, around).min(wall_reach(want, pitch, around));
        let clear = clear.max(SHORTEST).min(want.distance);
        if before.is_none() {
            arm.length = clear;
            arm.held = clear < want.distance;
            return arm;
        }
        // zoomed in as far as it was kept, it is the player's again
        arm.held = clear < want.distance || arm.held && arm.length < want.distance;
        if !arm.held {
            arm.length = want.distance;
            return arm;
        }
        arm.length = arm.length.min(want.distance);
        if clear < arm.length {
            arm.clear_for = 0.0;
            // a third of the time each: at its end a twentieth of the way is left
            arm.length += (clear - arm.length) * (1.0 - (-3.0 * seconds / WALL_TIME).exp());
        } else if clear > arm.length {
            let late = (arm.clear_for + seconds - CLEAR_TIME).clamp(0.0, seconds);
            arm.clear_for += seconds;
            arm.length += (clear - arm.length) * (1.0 - (-OUT_RATE * late).exp());
            arm.held = want.distance - arm.length > 0.5;
        }
        arm.length = out_of_what_is_there(want, pitch, arm.length, around);
        arm
    }

    /// `seconds`: none for at once
    fn tilt(&mut self, want: Wanted, around: &Surroundings, seconds: Option<f32>) {
        let reach =
            |pitch: f32| ground_reach(want, pitch, around).min(wall_reach(want, pitch, around));
        let own = reach(want.pitch);
        if own < want.distance.min(ENOUGH) {
            let steepest = STEEPEST.to_radians().max(want.pitch);
            let mut best = (own, want.pitch);
            for n in 1.. {
                let pitch = (want.pitch + n as f32 * STEEPER.to_radians()).min(steepest);
                let clear = reach(pitch);
                if clear > best.0 {
                    best = (clear, pitch);
                }
                if best.0 >= want.distance.min(ENOUGH) || pitch >= steepest {
                    break;
                }
            }
            self.lift_to = best.1 - want.pitch;
        } else if own >= want.distance.min(ENOUGH_AGAIN) {
            self.lift_to = 0.0;
        }
        let gap = self.lift_to - self.lift;
        let rate = if gap > 0.0 { UP_RATE } else { DOWN_RATE };
        self.lift += gap * seconds.map_or(1.0, |s| 1.0 - (-rate * s).exp());
    }
}

/// Whether the eye can be here
fn is_free(eye: Vec3, ground: Ground) -> bool {
    ground.hollow || eye.y <= ground.top - OVER_GROUND
}

/// `length`, or the next shorter one where the eye can be: in the ground, the water or off the map it is not for a
/// single frame
fn out_of_what_is_there(want: Wanted, pitch: f32, length: f32, around: &Surroundings) -> f32 {
    let way = distance_direction(want.yaw, pitch);
    let free = |length: f32| {
        let eye = want.look + way * length;
        (around.ground)(Vec2::new(eye.x, eye.z)).is_some_and(|ground| is_free(eye, ground))
    };
    let mut far = length;
    while !free(far) {
        let near = far - STEP;
        if near <= SHORTEST {
            return SHORTEST.min(length);
        }
        if free(near) {
            return last_free(near, far, free);
        }
        far = near;
    }
    far
}

/// On from `near`, which is free, to where `far` is not, or a walk would shake the eye by steps
fn last_free(mut near: f32, mut far: f32, free: impl Fn(f32) -> bool) -> f32 {
    for _ in 0..6 {
        let middle = (near + far) / 2.0;
        if free(middle) {
            near = middle;
        } else {
            far = middle;
        }
    }
    near
}

/// How long the arm is before the ground, the water or the map's edge
fn ground_reach(want: Wanted, pitch: f32, around: &Surroundings) -> f32 {
    let way = distance_direction(want.yaw, pitch);
    // none where the eye cannot be, else the top of the hollow it is in
    let look = |length: f32, was_in: Option<f32>| {
        let eye = want.look + way * length;
        let ground = (around.ground)(Vec2::new(eye.x, eye.z))?;
        if ground.hollow {
            return Some((eye.y > ground.top).then_some(ground.top));
        }
        // out of the black through its side is into another room, whose wall would be in the way
        let into_a_room = was_in.is_some_and(|top| eye.y > top);
        (is_free(eye, ground) && !into_a_room).then_some(None)
    };
    // the first of it is never given up, so what is there does not matter
    let mut length = SHORTEST.min(want.distance);
    let Some(mut was_in) = look(length, None) else {
        return length;
    };
    while length < want.distance {
        let next = (length + STEP).min(want.distance);
        let Some(now_in) = look(next, was_in) else {
            return last_free(length, next, |length| look(length, was_in).is_some());
        };
        was_in = now_in;
        length = next;
    }
    length
}

fn wall_reach(want: Wanted, pitch: f32, around: &Surroundings) -> f32 {
    let eye = want.look + distance_direction(want.yaw, pitch) * want.distance;
    (around.wall)(want.look, eye).map_or(want.distance, |at| (at - OVER_GROUND).max(0.0))
}

/// The view follows the character late, and must not cut a corner through a rock: the first point on the way from
/// `target` (feet) to `character` whose middle is out of the ground
pub(crate) fn out_of_ground(target: Vec3, character: Vec3, around: &Surroundings) -> Vec3 {
    let free = |feet: Vec3| {
        (around.ground)(Vec2::new(feet.x, feet.z)).is_some_and(|ground| {
            ground.hollow || feet.y - LOOK_HEIGHT <= ground.top - LOOK_HEIGHT / 4.0
        })
    };
    (0..4)
        .map(|n| target.lerp(character, n as f32 / 4.0))
        .find(|&feet| free(feet))
        .unwrap_or(character)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WANT: Wanted = Wanted {
        look: Vec3::new(500.0, -LOOK_HEIGHT, 500.0),
        yaw: 0.0,
        pitch: 0.35,
        distance: 116.0,
    };
    const FRAME: f32 = 1.0 / 60.0;

    fn solid(top: f32) -> Option<Ground> {
        Some(Ground { top, hollow: false })
    }

    fn no_wall(_: Vec3, _: Vec3) -> Option<f32> {
        None
    }

    fn settle(want: Wanted, around: &Surroundings) -> Arm {
        (0..600).fold(Arm::after(None, want, around, 0.0), |arm, _| {
            Arm::after(Some(arm), want, around, FRAME)
        })
    }

    fn eye(want: Wanted, arm: Arm) -> Vec3 {
        want.look + distance_direction(want.yaw, want.pitch + arm.lift) * arm.length
    }

    #[test]
    fn flat_ground_leaves_the_view_as_it_is_set() {
        for pitch in [12f32, 20.0, 50.0] {
            for distance in [55.0, 116.0, 240.0] {
                let want = Wanted {
                    pitch: pitch.to_radians(),
                    distance,
                    ..WANT
                };
                let arm = settle(
                    want,
                    &Surroundings {
                        ground: &|_| solid(0.0),
                        wall: &no_wall,
                    },
                );
                assert_eq!((arm.length, arm.lift), (distance, 0.0));
            }
        }
        // and the zoom is followed at once, nothing being in the way
        let around = Surroundings {
            ground: &|_| solid(0.0),
            wall: &no_wall,
        };
        let far = Wanted {
            distance: 150.0,
            ..WANT
        };
        let arm = Arm::after(Some(settle(WANT, &around)), far, &around, FRAME);
        assert_eq!(arm.length, 150.0);
    }

    #[test]
    fn a_cliff_the_water_and_the_edge_behind_raise_or_shorten_it() {
        // 60 behind the character: a cliff 80 tall, water 20 up, the end of the map
        let cliff = |at: Vec2| solid(if at.y < 440.0 { -80.0 } else { 0.0 });
        let water = |at: Vec2| solid(if at.y < 440.0 { -20.0 } else { 0.0 });
        let edge = |at: Vec2| solid(0.0).filter(|_| at.y >= 440.0);
        let grounds: [&dyn Fn(Vec2) -> Option<Ground>; 3] = [&cliff, &water, &edge];
        for ground in grounds {
            let around = Surroundings {
                ground,
                wall: &no_wall,
            };
            for pitch in [12f32, 20.0, 35.0] {
                let want = Wanted {
                    pitch: pitch.to_radians(),
                    ..WANT
                };
                let arm = settle(want, &around);
                let eye = eye(want, arm);
                let top = ground(Vec2::new(eye.x, eye.z)).expect("on the map").top;
                assert!(eye.y <= top - OVER_GROUND + 0.1, "{eye} over {top}");
                assert!(arm.length >= 59.0, "{arm:?}");
            }
        }
    }

    #[test]
    fn it_goes_into_the_black_behind_a_room_but_not_on_into_the_next() {
        // black from 40 to 60 behind the character, 80 tall, and lower black or another room behind that
        let run = |behind: Ground| {
            let ground = move |at: Vec2| {
                Some(match at.y {
                    460.0.. => Ground {
                        top: 0.0,
                        hollow: false,
                    },
                    440.0.. => Ground {
                        top: -80.0,
                        hollow: true,
                    },
                    _ => behind,
                })
            };
            let around = Surroundings {
                ground: &ground,
                wall: &no_wall,
            };
            let arm = settle(WANT, &around);
            (arm, ground_reach(WANT, WANT.pitch, &around))
        };
        let (arm, _) = run(Ground {
            top: -5.0,
            hollow: true,
        });
        assert_eq!((arm.length, arm.lift), (116.0, 0.0));
        let (arm, reach) = run(Ground {
            top: 0.0,
            hollow: false,
        });
        assert!((60.0..65.0).contains(&reach), "{reach}");
        assert_eq!(arm.lift, 0.0, "it is long enough");
    }

    #[test]
    fn no_ground_ever_covers_the_eye() {
        // hills of 10 units a cell, each frame another place and direction
        let mut seed = 7u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32
        };
        let tops: Vec<f32> = (0..100 * 100).map(|_| random() * -60.0).collect();
        let ground = |at: Vec2| {
            let cell = (at / 10.0).floor();
            let on_map = cell.min_element() >= 0.0 && cell.max_element() < 100.0;
            on_map.then(|| Ground {
                top: tops[cell.y as usize * 100 + cell.x as usize],
                hollow: false,
            })
        };
        let around = Surroundings {
            ground: &ground,
            wall: &no_wall,
        };
        let mut arm = None;
        for _ in 0..20_000 {
            let at = Vec2::new(random(), random()) * 999.0;
            let want = Wanted {
                look: Vec3::new(at.x, ground(at).unwrap().top - LOOK_HEIGHT, at.y),
                yaw: random() * 6.3,
                pitch: 0.2 + random() * 0.6,
                distance: 55.0 + random() * 185.0,
            };
            let next = Arm::after(arm, want, &around, FRAME);
            let eye = eye(want, next);
            assert!(next.length >= SHORTEST && next.length <= want.distance);
            if next.length > SHORTEST {
                let top = ground(Vec2::new(eye.x, eye.z)).expect("on the map").top;
                assert!(eye.y <= top - OVER_GROUND + 0.01, "{eye} over {top}");
            }
            arm = Some(next);
        }
    }

    #[test]
    fn what_only_stands_between_does_not_cut_to_the_player() {
        // for five frames a block 40 to 60 behind, of the black under a house or of rock: beyond it the eye has room
        for hollow in [true, false] {
            let around = |there: bool| {
                move |at: Vec2| {
                    let block = there && (440.0..460.0).contains(&at.y);
                    let top = if block { -40.0 } else { 0.0 };
                    let hollow = block && hollow;
                    Some(Ground { top, hollow })
                }
            };
            let (free, blocked) = (around(false), around(true));
            let mut arm = None;
            let mut lengths = Vec::new();
            for n in 0..200 {
                let ground: &dyn Fn(Vec2) -> Option<Ground> = if (20..25).contains(&n) {
                    &blocked
                } else {
                    &free
                };
                let around = Surroundings {
                    ground,
                    wall: &no_wall,
                };
                let next = Arm::after(arm, WANT, &around, FRAME);
                let eye = eye(WANT, next);
                assert!(is_free(eye, ground(Vec2::new(eye.x, eye.z)).unwrap()));
                lengths.push(next.length);
                arm = Some(next);
            }
            let most = lengths.windows(2).map(|two| two[0] - two[1]);
            let most = most.fold(0.0, f32::max);
            // over the rock it goes at once, no further
            assert!(most > 5.0 && most < 45.0, "{most} {hollow}");
            assert_eq!(lengths[199], WANT.distance);
        }
    }

    #[test]
    fn a_row_of_posts_walked_past_does_not_pump_it() {
        // a wall 40 behind for 3 frames of every 15
        let mut arm = None;
        let (mut shortest, mut longest) = (f32::MAX, 0f32);
        for n in 0..600 {
            let blocked = n % 15 < 3;
            let around = Surroundings {
                ground: &|_| solid(0.0),
                wall: &|_, _| blocked.then_some(40.0),
            };
            let next = Arm::after(arm, WANT, &around, FRAME);
            if n > 60 {
                shortest = shortest.min(next.length);
                longest = longest.max(next.length);
            }
            arm = Some(next);
        }
        assert!(longest - shortest < 1.0, "{shortest} to {longest}");
    }

    #[test]
    fn a_wall_pulls_it_in_quickly_and_lets_it_out_slowly_at_every_frame_rate() {
        let free = Surroundings {
            ground: &|_| solid(0.0),
            wall: &no_wall,
        };
        let walled = Surroundings {
            ground: &|_| solid(0.0),
            wall: &|_, _| Some(75.0),
        };
        let lengths = |rate: u32| {
            let dt = 1.0 / rate as f32;
            let run = |arm: Arm, around: &Surroundings, tenths: u32| {
                (0..rate * tenths / 10).fold(arm, |arm, _| Arm::after(Some(arm), WANT, around, dt))
            };
            let start = settle(WANT, &free);
            let pulled = run(start, &walled, 2);
            let waiting = run(pulled, &free, 2);
            let out = run(waiting, &free, 10);
            [pulled, waiting, out, run(out, &free, 40)].map(|arm| arm.length)
        };
        let at_60 = lengths(60);
        let [pulled, waiting, out, end] = at_60;
        assert!((pulled - 70.0).abs() < 1.0 && (waiting - pulled).abs() < 0.01);
        assert!(out > 90.0 && out < 116.0 && end == 116.0, "{at_60:?}");
        for rate in [30, 120] {
            for (a, b) in lengths(rate).into_iter().zip(at_60) {
                assert!((a - b).abs() < 1.0, "{rate}: {a} and {b}");
            }
        }
    }

    #[test]
    fn a_zoom_past_a_wall_that_is_gone_is_followed_at_once() {
        let free = Surroundings {
            ground: &|_| solid(0.0),
            wall: &no_wall,
        };
        let walled = Surroundings {
            ground: &|_| solid(0.0),
            wall: &|_, _| Some(75.0),
        };
        // in to 60 before the wall, away from it, and out again
        let near = Wanted {
            distance: 60.0,
            ..WANT
        };
        let arm = Arm::after(Some(settle(WANT, &walled)), near, &walled, FRAME);
        let arm = Arm::after(Some(arm), near, &free, FRAME);
        let arm = Arm::after(Some(arm), WANT, &free, FRAME);
        assert_eq!(arm.length, WANT.distance);
    }

    #[test]
    fn the_late_view_does_not_cut_through_a_rock() {
        let around = Surroundings {
            ground: &|at| solid(if at.x < 100.0 { -50.0 } else { 0.0 }),
            wall: &no_wall,
        };
        let character = Vec3::new(103.0, 0.0, 0.0);
        let late = Vec3::new(96.0, 0.0, 0.0);
        assert!(out_of_ground(late, character, &around).x >= 100.0);
        let beside = Vec3::new(108.0, 1.0, 0.0);
        assert_eq!(out_of_ground(beside, character, &around), beside);
    }
}
