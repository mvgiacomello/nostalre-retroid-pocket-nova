//! The right stick on the camera: how far it turns and tilts the view each frame.

use nostalre_game::camera_prefs::CameraPrefs;

/// At full tilt and a speed of 100%
const TURN_DEG_PER_SEC: f32 = 180.0;
const TILT_DEG_PER_SEC: f32 = 70.0;
/// Takes the steps out of the stick, short enough that the view stops with it
const SMOOTH: f32 = 0.05;

/// A rate that follows its goal by a time constant, the same at every frame rate
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Smooth(f32);

impl Smooth {
    /// What it adds up to over `dt` on its way to `goal`
    pub fn over(&mut self, goal: f32, time: f32, dt: f32) -> f32 {
        let off = self.0 - goal;
        let left = (-dt / time).exp();
        self.0 = goal + off * left;
        // too small to see: at rest nothing pulls at the view
        if goal == 0.0 && self.0.abs() < 0.01 {
            self.0 = 0.0;
        }
        goal * dt + off * time * (1.0 - left)
    }
}

#[derive(Default)]
pub(super) struct Look {
    turn: Smooth,
    tilt: Smooth,
}

impl Look {
    /// Degrees to turn (left positive, as the camera's yaw) and to tilt down over `dt`. By the tilt squared, as the
    /// triggers: a light push stays fine
    pub fn frame(&mut self, (x, y): (f32, f32), prefs: &CameraPrefs, dt: f32) -> (f32, f32) {
        let gain = x.hypot(y).min(1.0) * f32::from(prefs.stick_speed) / 100.0;
        let up = if prefs.invert_y { -1.0 } else { 1.0 };
        (
            self.turn.over(-x * gain * TURN_DEG_PER_SEC, SMOOTH, dt),
            self.tilt.over(y * gain * up * TILT_DEG_PER_SEC, SMOOTH, dt),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hold(
        look: &mut Look,
        stick: (f32, f32),
        prefs: &CameraPrefs,
        fps: u32,
        secs: f32,
    ) -> (f32, f32) {
        let frames = (secs * fps as f32).round() as u32;
        (0..frames).fold((0.0, 0.0), |sum, _| {
            let (turn, tilt) = look.frame(stick, prefs, 1.0 / fps as f32);
            (sum.0 + turn, sum.1 + tilt)
        })
    }

    #[test]
    fn right_turns_right_and_up_looks_up() {
        let prefs = CameraPrefs::default();
        let go = |stick, prefs: &CameraPrefs| hold(&mut Look::default(), stick, prefs, 60, 1.0);
        let (turn, tilt) = go((1.0, 0.0), &prefs);
        assert!((-172.0..-170.0).contains(&turn) && tilt == 0.0, "{turn}");
        let (turn, tilt) = go((0.0, -1.0), &prefs);
        assert!(turn == 0.0 && (-67.0..-66.0).contains(&tilt), "{tilt}");
        let inverted = CameraPrefs {
            invert_y: true,
            stick_speed: 200,
            ..prefs
        };
        assert!((go((0.0, -1.0), &inverted).1 + 2.0 * tilt).abs() < 1e-3);
        // half the tilt is a quarter of the speed
        let half = go((0.5, 0.0), &prefs).0;
        assert!((half * 4.0 - go((1.0, 0.0), &prefs).0).abs() < 1e-3);
    }

    #[test]
    fn the_view_stops_with_the_stick() {
        let (mut look, prefs) = (Look::default(), CameraPrefs::default());
        hold(&mut look, (1.0, 1.0), &prefs, 60, 1.0);
        let (turn, tilt) = hold(&mut look, (0.0, 0.0), &prefs, 60, 0.5);
        assert!(turn.abs() < 180.0 * SMOOTH * 1.5 && tilt.abs() < 5.0);
        assert_eq!(look.frame((0.0, 0.0), &prefs, 0.016), (0.0, 0.0));
    }

    #[test]
    fn every_frame_rate_turns_as_far() {
        let far = |fps| {
            let (mut look, prefs) = (Look::default(), CameraPrefs::default());
            let on = hold(&mut look, (0.7, 0.3), &prefs, fps, 0.4);
            let off = hold(&mut look, (0.0, 0.0), &prefs, fps, 0.4);
            (on.0 + off.0, on.1 + off.1)
        };
        let at = far(60);
        for other in [far(30), far(120)] {
            assert!((at.0 - other.0).abs() < 0.05 && (at.1 - other.1).abs() < 0.05);
        }
    }
}
