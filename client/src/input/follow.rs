//! The third-person view turns with the walk. Never after the character's own direction, which jumps by an eighth and
//! itself goes by the view: after the stick, or the way walked where something else walks.
//!
//! Angles as in `walk_line`: the camera's yaw, turning to the west.

use std::f32::consts::PI;

use super::look::Smooth;

/// With the stick straight aside, and half as much half way there
const STICK_DEG_PER_SEC: f32 = 60.0;
/// The stick this near straight up or down turns nothing
const STICK_REST_DEG: f32 = 10.0;
const STICK_SMOOTH: f32 = 0.15;
/// Walking by a tap or to something, which goes in steps of an eighth
const WAY_DEG_PER_SEC: f32 = 45.0;
const WAY_REST_DEG: f32 = 25.0;
/// Turned the most from here on
const WAY_FULL_DEG: f32 = 70.0;
/// Walking back toward the eye turns nothing: it may be one step
const WAY_MOST_DEG: f32 = 120.0;
const WAY_SMOOTH: f32 = 0.25;
const WAY_AFTER: f32 = 0.3;
/// The hand on the camera has it this long, then the follow comes in slowly
const PAUSE: f32 = 1.5;
const BLEND: f32 = 0.5;

/// How the player walks this frame
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Walk {
    /// By the stick: the way it asks for, and how far it is tilted
    Stick { push: f32, tilt: f32 },
    /// By a tap, or to an item or someone; how far since the last frame, in cells
    Way(f32, f32),
}

pub(super) struct Follow {
    rate: Smooth,
    /// Since the hand left the camera
    quiet: f32,
    /// The way walked without the stick, and for how long
    way: (f32, f32),
    walked: f32,
}

impl Default for Follow {
    fn default() -> Self {
        Self {
            rate: Smooth::default(),
            quiet: PAUSE + BLEND,
            way: (0.0, 0.0),
            walked: 0.0,
        }
    }
}

/// 0 at `rest` degrees to 1 at `full`
fn ramp(degrees: f32, rest: f32, full: f32) -> f32 {
    ((degrees - rest) / (full - rest)).clamp(0.0, 1.0)
}

fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(2.0 * PI) - PI
}

impl Follow {
    /// The player turns the camera now
    pub fn hand(&mut self) {
        self.quiet = 0.0;
        self.rate = Smooth::default();
    }

    /// Not now: aiming, the menu, the classic view, or switched off
    pub fn stop(&mut self) {
        self.rate = Smooth::default();
        self.walked = 0.0;
    }

    /// Degrees to turn the camera at `yaw` over `dt`; `walk`: `None` while the player stands or fights
    pub fn frame(&mut self, yaw: f32, walk: Option<Walk>, dt: f32) -> f32 {
        self.quiet = (self.quiet + dt).min(PAUSE + BLEND);
        let goal = match walk {
            Some(Walk::Stick { push, tilt }) => {
                self.walked = 0.0;
                // straight aside is the most, straight back nothing again
                let off = wrap(push - yaw).to_degrees();
                let aside = 90.0 - (90.0 - off.abs()).abs();
                let share = ramp(aside, STICK_REST_DEG, 90.0) * tilt.min(1.0);
                STICK_DEG_PER_SEC * share * off.signum()
            }
            Some(Walk::Way(dx, dy)) => self.way_rate(yaw, (dx, dy), dt),
            None => {
                self.walked = 0.0;
                0.0
            }
        };
        let blend = ((self.quiet - PAUSE) / BLEND).clamp(0.0, 1.0);
        self.rate.over(goal * blend, STICK_SMOOTH, dt)
    }

    fn way_rate(&mut self, yaw: f32, (dx, dy): (f32, f32), dt: f32) -> f32 {
        let cells = dx.hypot(dy);
        // between two steps the way is still the last one
        if cells > 1e-4 {
            let to = (dx / cells, dy / cells);
            if self.walked == 0.0 {
                self.way = to;
            }
            let share = 1.0 - (-dt / WAY_SMOOTH).exp();
            self.way.0 += (to.0 - self.way.0) * share;
            self.way.1 += (to.1 - self.way.1) * share;
        }
        self.walked += dt;
        if self.walked < WAY_AFTER {
            return 0.0;
        }
        let off = wrap((-self.way.0).atan2(self.way.1) - yaw).to_degrees();
        if off.abs() > WAY_MOST_DEG {
            return 0.0;
        }
        WAY_DEG_PER_SEC * ramp(off.abs(), WAY_REST_DEG, WAY_FULL_DEG) * off.signum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rate once settled, for the stick `degrees` to the right of straight up
    fn stick_rate(degrees: f32) -> f32 {
        let (mut follow, dt) = (Follow::default(), 1.0 / 60.0);
        let push = 1.0 - degrees.to_radians();
        let walk = Some(Walk::Stick { push, tilt: 1.0 });
        for _ in 0..120 {
            follow.frame(1.0, walk, dt);
        }
        follow.frame(1.0, walk, dt) / dt
    }

    #[test]
    fn the_stick_aside_turns_and_up_or_down_does_not() {
        for degrees in [0.0, 5.0, 10.0, -10.0, 170.0, 180.0] {
            assert!(stick_rate(degrees).abs() < 0.01, "{degrees}");
        }
        assert!(stick_rate(11.0).abs() < 1.0, "no jump past the rest");
        assert!((stick_rate(90.0) + 60.0).abs() < 0.1, "right is less yaw");
        assert!((stick_rate(-90.0) - 60.0).abs() < 0.1);
        assert!((stick_rate(50.0) + 30.0).abs() < 0.1);
        assert!((stick_rate(130.0) - stick_rate(50.0)).abs() < 0.1);
    }

    #[test]
    fn a_hand_on_the_camera_keeps_it_for_a_while() {
        let mut follow = Follow::default();
        let walk = Some(Walk::Stick {
            push: -PI / 2.0,
            tilt: 1.0,
        });
        follow.frame(0.0, walk, 0.1);
        follow.hand();
        for _ in 0..14 {
            assert_eq!(follow.frame(0.0, walk, 0.1), 0.0);
        }
        let turned: Vec<f32> = (0..10)
            .map(|_| follow.frame(0.0, walk, 0.1).abs())
            .collect();
        assert!(turned.is_sorted(), "{turned:?}");
        assert!(turned[1] < 1.0 && turned[9] > 5.0, "{turned:?}");
    }

    #[test]
    fn it_rests_with_the_player_and_stops_for_the_aim() {
        let mut follow = Follow::default();
        let walk = Some(Walk::Stick {
            push: -PI / 2.0,
            tilt: 1.0,
        });
        for _ in 0..60 {
            follow.frame(0.0, walk, 0.016);
        }
        let rest: f32 = (0..120).map(|_| follow.frame(0.0, None, 0.016)).sum();
        assert!((-10.0..0.0).contains(&rest), "it runs out: {rest}");
        assert_eq!(follow.frame(0.0, None, 0.016), 0.0);
        for _ in 0..60 {
            follow.frame(0.0, walk, 0.016);
        }
        follow.stop();
        assert_eq!(follow.frame(0.0, None, 0.016), 0.0);
    }

    /// Walks a tapped way of `angle` for `secs`; how far off it the view is then
    fn after_way(angle: f32, secs: f32, fps: u32) -> f32 {
        let (mut follow, mut yaw) = (Follow::default(), 0.0f32);
        let angle = angle.to_radians();
        let step = 6.0 / fps as f32;
        for _ in 0..(secs * fps as f32) as u32 {
            let walk = Some(Walk::Way(-angle.sin() * step, angle.cos() * step));
            yaw += follow.frame(yaw, walk, 1.0 / fps as f32).to_radians();
        }
        wrap(angle - yaw).to_degrees()
    }

    #[test]
    fn a_tapped_way_is_turned_to_unless_it_leads_back() {
        assert_eq!(after_way(90.0, 0.25, 60), 90.0, "a step is no walk");
        let left = after_way(90.0, 10.0, 60);
        assert!((24.0..32.0).contains(&left), "{left}");
        assert!((after_way(-90.0, 10.0, 60) + left).abs() < 0.1);
        assert!((after_way(20.0, 5.0, 60) - 20.0).abs() < 1e-3);
        assert!((after_way(150.0, 5.0, 60) - 150.0).abs() < 1e-3);
    }

    #[test]
    fn every_frame_rate_follows_as_fast() {
        let stick = |fps: u32| -> f32 {
            let mut follow = Follow::default();
            follow.hand();
            let walk = Some(Walk::Stick {
                push: -1.0,
                tilt: 0.8,
            });
            (0..fps * 3)
                .map(|_| follow.frame(0.0, walk, 1.0 / fps as f32))
                .sum()
        };
        for fps in [30, 120] {
            assert!((stick(fps) - stick(60)).abs() < 0.5);
            assert!((after_way(90.0, 2.0, fps) - after_way(90.0, 2.0, 60)).abs() < 1.0);
        }
    }
}
