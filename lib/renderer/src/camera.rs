use crate::camera_arm::{Arm, Surroundings, Wanted, out_of_ground};
use crate::relief::Hidden;
use crate::third_person;

pub struct Camera {
    pub target: glam::Vec3,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// Where the camera is heading; `target`/`distance`/`yaw`/`pitch` chase these
    /// every frame through [`Camera::interpolate`].
    pub dest_target: glam::Vec3,
    pub dest_distance: f32,
    pub dest_yaw: f32,
    pub dest_pitch: f32,
    pub fov_y: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
    pub shake_offset: glam::Vec3,
    /// Ground height under the eye, keeping it from sinking through terrain.
    /// World Y grows downwards, so this is an upper bound on the eye's Y.
    pub eye_floor: Option<f32>,
    /// Low behind the character ([`crate::third_person`]) instead of the classic view; see [`Camera::set_view`]
    pub third_person: bool,
    /// The third-person eye where something is in its way; `distance` and `pitch` stay the player's
    arm: Option<Arm>,
    /// The eighth `yaw` is in, as sprites are drawn in third person ([`Camera::settle_sector`])
    sector: u8,
    /// How far the black round a room is taken away from in front of the player, 0 to 1
    uncovered: f32,
    /// Only right round the player: a painted wall's black top
    uncovers_top: bool,
    /// Time not stepped yet, when frames come faster than the steps
    pending: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            target: glam::Vec3::ZERO,
            distance: DEFAULT_DISTANCE,
            yaw: 0.0,
            pitch: DEFAULT_PITCH_DEG.to_radians(),
            dest_target: glam::Vec3::ZERO,
            dest_distance: DEFAULT_DISTANCE,
            dest_yaw: 0.0,
            dest_pitch: DEFAULT_PITCH_DEG.to_radians(),
            fov_y: third_person::CLASSIC_FOV_DEG.to_radians(),
            aspect: 4.0 / 3.0,
            near: third_person::CLASSIC_NEAR,
            far: 5000.0,
            shake_offset: glam::Vec3::ZERO,
            eye_floor: None,
            third_person: false,
            arm: None,
            sector: 0,
            uncovered: 0.0,
            uncovers_top: false,
            pending: 0.0,
        }
    }
}

/// Indoor maps clamp the zoom to a narrow band and forbid free rotation, matching
/// the original client's fixed indoor camera.
pub const INDOOR_MIN_DISTANCE: f32 = 150.0;
pub const INDOOR_MAX_DISTANCE: f32 = 300.0;
pub const OUTDOOR_MIN_DISTANCE: f32 = 50.0;
pub const OUTDOOR_MAX_DISTANCE: f32 = 1500.0;
/// kRO 2022's starting distance (its camera reset 0x667e45 and option default 0x86bced)
pub const DEFAULT_DISTANCE: f32 = 300.0;

/// kRO 2022's starting latitude, -45 (its camera reset 0x667e4c and option default 0x86bcd3)
const DEFAULT_PITCH_DEG: f32 = 45.0;
const INDOOR_YAW_DEG: f32 = -45.0;
const INDOOR_YAW_HALF_DEG: f32 = 20.0;
const PITCH_CENTER_DEG: f32 = 45.0;
const OUTDOOR_PITCH_HALF_DEG: f32 = 20.0;
const INDOOR_PITCH_HALF_DEG: f32 = 10.0;
/// Without Ctrl the band's floor is measured from 70° instead of 45°.
const PITCH_NARROW_CENTER_DEG: f32 = 70.0;
const YAW_DRAG_DEG_PER_PIXEL: f32 = 1.0;
const PITCH_DRAG_DEG_PER_PIXEL: f32 = 0.5;
const DISTANCE_DRAG_PER_PIXEL: f32 = 0.5;
const WHEEL_DISTANCE_STEP: f32 = 24.3;
const WHEEL_PITCH_STEP_DEG: f32 = 5.0;
/// The distances where a sprite's pixel is a whole number of the screen's: 1 (the farthest) to this many
const SHARP_MOST: u32 = 4;
/// How near one a zoom must end to settle on it, as a share of its distance
const SHARP_REACH: f32 = 0.12;
/// Distance below which the bypassed zoom clamp still refuses to go, so the
/// projection never degenerates.
const BYPASS_MIN_DISTANCE: f32 = 5.0;
const STAR_GAZE_DISTANCE_FACTOR: f32 = 3.0;
const STAR_GAZE_MIN_PITCH_DEG: f32 = 50.0;
const RESET_DISTANCE: f32 = 300.0;
const RESET_PITCH_DEG: f32 = 50.0;

const INTERP_STEP: f32 = 1.0 / 60.0;
const INTERP_MAX_STEPS: f32 = 4.0;
/// The part of a step frames are rounded to: at 120 a second each takes half a one. Shorter frames share it
const INTERP_SHARE: f32 = 0.5;

/// Each step the angles and the zoom close this share of the gap to where they are heading, as kRO 2022's camera
/// does each time it builds the view (0x6679c0: a tenth of the gap)
const EASE: f32 = 0.1;
/// A gap under these is closed at once, so the view settles
const ANGLE_SNAP_DEG: f32 = 0.06;
const DISTANCE_SNAP: f32 = 0.04;
/// Seconds the black in front of the player takes to go
const UNCOVER_TIME: f32 = 0.2;
/// In third person the next eighth starts this far past the border
const SECTOR_SLACK_DEG: f32 = 4.0;
const TARGET_BIG: f32 = 5.0;
const TARGET_SMALL: f32 = 0.08;
const TARGET_BIG_DIVISOR: f32 = 9.0;
const TARGET_SMALL_DIVISOR: f32 = 4.0;

/// What `steps` steps (or a part of one) close of a gap that one closes `share` of
fn share_of(share: f32, steps: f32) -> f32 {
    if steps == 1.0 {
        share
    } else {
        1.0 - (1.0 - share).powf(steps)
    }
}

/// A move of `steps` towards a destination: [`EASE`] of the gap a step, all of it under `snap`
fn ease(error: f32, snap: f32, steps: f32) -> f32 {
    if error.abs() > snap {
        error * share_of(EASE, steps)
    } else {
        error
    }
}

/// One step of the target following the player: a big error is divided down
/// hard, a small one softly, and anything under `small` snaps.
fn interpolation_step(
    error: f32,
    [big, small]: [f32; 2],
    [big_div, small_div]: [f32; 2],
    steps: f32,
) -> f32 {
    if error.abs() > big {
        error * share_of(1.0 / big_div, steps)
    } else if error.abs() > small {
        error * share_of(1.0 / small_div, steps)
    } else {
        error
    }
}

fn wrap_pi(angle: f32) -> f32 {
    let wrapped = angle.rem_euclid(std::f32::consts::TAU);
    if wrapped > std::f32::consts::PI {
        wrapped - std::f32::consts::TAU
    } else {
        wrapped
    }
}

/// Which modifiers are held and what the current map/player allow, resolved by
/// the caller and handed to every camera adjustment.
#[derive(Clone, Copy, Default, Debug)]
pub struct CameraControl {
    pub indoor: bool,
    /// GM accounts may rotate freely on indoor maps.
    pub gm: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// Star Gladiator sitting without Demon of the Sun, Moon and Stars: zooms out
    /// three times as far to watch the sky.
    pub star_gazing: bool,
    /// Escape hatch for screenshots: drop the angle bands entirely.
    pub unbounded: bool,
    /// The yaw that looks at the player's back: where the third-person view resets to
    pub behind: f32,
}

/// Yaw, pitch and distance are remembered per environment and restored on map
/// entry.
#[derive(Clone, Copy, Debug)]
pub struct SavedCameraView {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl Default for SavedCameraView {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: DEFAULT_PITCH_DEG.to_radians(),
            distance: DEFAULT_DISTANCE,
        }
    }
}

impl SavedCameraView {
    /// The third-person view as it starts
    pub fn third_person() -> Self {
        Self {
            yaw: 0.0,
            pitch: third_person::DEFAULT_PITCH_DEG.to_radians(),
            distance: third_person::DEFAULT_DISTANCE,
        }
    }

    /// This view as entering a map puts it on screen: see [`Camera::on_map_enter`]
    pub fn entering(self, indoor: bool) -> Self {
        let mut camera = Camera::default();
        camera.on_map_enter(indoor, self);
        camera.saved_view()
    }
}

fn pitch_half_width_deg(indoor: bool) -> f32 {
    if indoor {
        INDOOR_PITCH_HALF_DEG
    } else {
        OUTDOOR_PITCH_HALF_DEG
    }
}

fn distance_range(indoor: bool) -> (f32, f32) {
    if indoor {
        (INDOOR_MIN_DISTANCE, INDOOR_MAX_DISTANCE)
    } else {
        (OUTDOOR_MIN_DISTANCE, OUTDOOR_MAX_DISTANCE)
    }
}

/// A world point on a `screen_w` by `screen_h` screen through `view_projection`, `None` behind the camera
fn project(
    view_projection: glam::Mat4,
    point: glam::Vec3,
    screen_w: f32,
    screen_h: f32,
) -> Option<(f32, f32)> {
    let clip = view_projection * point.extend(1.0);
    if clip.w <= 0.0 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    Some((
        (ndc.x + 1.0) * 0.5 * screen_w,
        (1.0 - ndc.y) * 0.5 * screen_h,
    ))
}

impl Camera {
    pub fn with_aspect(aspect: f32) -> Self {
        Self {
            aspect,
            ..Default::default()
        }
    }

    /// Aim the camera at a cell; the current target glides there.
    pub fn set_target(&mut self, x: f32, y: f32, z: f32) {
        self.dest_target = glam::Vec3::new(x, y, z);
    }

    pub fn snap_target(&mut self) {
        self.target = self.dest_target;
    }

    pub fn saved_view(&self) -> SavedCameraView {
        SavedCameraView {
            yaw: self.dest_yaw,
            pitch: self.dest_pitch,
            distance: self.dest_distance,
        }
    }

    /// The third-person view or the classic one, at `view`. At once: easing from lens to lens looks like a dolly zoom
    pub fn set_view(&mut self, third_person: bool, view: SavedCameraView) {
        self.third_person = third_person;
        let (fov, near) = if third_person {
            (third_person::FOV_DEG, third_person::NEAR)
        } else {
            (third_person::CLASSIC_FOV_DEG, third_person::CLASSIC_NEAR)
        };
        self.fov_y = fov.to_radians();
        self.near = near;
        self.eye_floor = None;
        self.arm = None;
        (self.yaw, self.dest_yaw) = (view.yaw, view.yaw);
        (self.pitch, self.dest_pitch) = (view.pitch, view.pitch);
        (self.distance, self.dest_distance) = (view.distance, view.distance);
        self.sector = self.yaw_sector();
        self.snap_target();
    }

    /// Turns at once to look at the back of a character facing `yaw`
    pub fn snap_behind(&mut self, yaw: f32) {
        (self.yaw, self.dest_yaw) = (yaw, yaw);
        self.sector = self.yaw_sector();
        self.arm = None;
    }

    /// Keeps the third-person eye out of what is around, once a frame after [`Camera::interpolate`]
    pub fn keep_clear(&mut self, around: &Surroundings, seconds: f32) {
        if !self.third_person {
            return;
        }
        self.target = out_of_ground(self.target, self.dest_target, around);
        let want = Wanted {
            look: self.look_point(),
            yaw: self.yaw,
            pitch: self.pitch,
            distance: self.distance,
        };
        self.arm = Some(Arm::after(self.arm, want, around, seconds));
    }

    /// `distance`, or the arm's where that is shorter, as the classic lens would show it: sizes on screen made for that
    /// lens go by it
    pub fn classic_distance(&self, distance: f32) -> f32 {
        if self.third_person {
            let distance = self.arm.map_or(distance, |arm| arm.length.min(distance));
            let classic = third_person::CLASSIC_FOV_DEG.to_radians();
            distance * (self.fov_y / 2.0).tan() / (classic / 2.0).tan()
        } else {
            distance
        }
    }

    fn distance_range(&self, indoor: bool) -> (f32, f32) {
        if self.third_person {
            third_person::DISTANCE
        } else {
            distance_range(indoor)
        }
    }

    /// Snap onto the environment's saved view, each axis pulled into the bands
    /// that environment allows. Indoor maps face the one fixed angle instead of
    /// whatever was saved.
    pub fn on_map_enter(&mut self, indoor: bool, saved: SavedCameraView) {
        let half = pitch_half_width_deg(indoor);
        let pitch = saved
            .pitch
            .to_degrees()
            .clamp(PITCH_CENTER_DEG - half, PITCH_CENTER_DEG + half)
            .to_radians();
        self.pitch = pitch;
        self.dest_pitch = pitch;
        let yaw = if indoor {
            INDOOR_YAW_DEG.to_radians()
        } else {
            saved.yaw
        };
        self.yaw = yaw;
        self.dest_yaw = yaw;
        let (min, max) = distance_range(indoor);
        let distance = saved.distance.clamp(min, max);
        self.distance = distance;
        self.dest_distance = distance;
    }

    pub fn apply_drag(&mut self, dx: f32, dy: f32, control: CameraControl) {
        if !control.alt && !control.shift {
            self.rotate(-dx * YAW_DRAG_DEG_PER_PIXEL, control);
        }
        if !control.alt && control.shift {
            self.adjust_pitch(dy * PITCH_DRAG_DEG_PER_PIXEL, control);
        }
        if control.ctrl {
            self.adjust_distance(-dy * DISTANCE_DRAG_PER_PIXEL, control);
        }
    }

    /// Right-double-click in the world snaps one axis back to its default: Ctrl
    /// the distance, Shift the pitch, neither the yaw. The yaw reset is refused
    /// where free rotation is, since 0 sits outside the indoor band.
    pub fn apply_reset_gesture(&mut self, control: CameraControl) {
        if self.third_person {
            let whole = self.starting_view(control);
            if control.ctrl {
                self.dest_distance = whole.distance;
            }
            if control.shift {
                self.dest_pitch = whole.pitch;
            }
            if !control.ctrl && !control.shift {
                self.dest_yaw = whole.yaw;
            }
            return;
        }
        if control.ctrl {
            self.dest_distance = RESET_DISTANCE;
        }
        if control.shift {
            self.dest_pitch = RESET_PITCH_DEG.to_radians();
        }
        if !control.ctrl && !control.shift && !control.indoor {
            self.dest_yaw = 0.0;
        }
    }

    pub fn apply_wheel(&mut self, notches: f32, control: CameraControl) {
        if control.shift {
            self.adjust_pitch(-notches * WHEEL_PITCH_STEP_DEG, control);
        } else {
            // the third-person view's whole band is a few of the classic one's steps
            let step = if self.third_person { 0.5 } else { 1.0 } * WHEEL_DISTANCE_STEP;
            self.adjust_distance(notches * step, control);
        }
    }

    /// Turns the camera by `delta_deg`, within what the map allows (controller camera keys).
    pub fn rotate_by(&mut self, delta_deg: f32, control: CameraControl) {
        self.rotate(delta_deg, control);
    }

    /// Steeper by `delta_deg` (flatter when negative), within the band `control` allows
    pub fn tilt_by(&mut self, delta_deg: f32, control: CameraControl) {
        self.adjust_pitch(delta_deg, control);
    }

    /// Turns and tilts at once, with nothing left to ease: the view stops with the stick that turns it. The whole
    /// tilt band, as Ctrl gives
    pub fn look_by(&mut self, turn_deg: f32, tilt_deg: f32, control: CameraControl) {
        let (yaw, pitch) = (self.dest_yaw, self.dest_pitch);
        // each only when asked: a call by 0 still pulls the view into its band
        if turn_deg != 0.0 {
            self.rotate(turn_deg, control);
            self.yaw += self.dest_yaw - yaw;
        }
        if tilt_deg != 0.0 {
            let control = CameraControl {
                ctrl: true,
                ..control
            };
            self.adjust_pitch(tilt_deg, control);
            self.pitch += self.dest_pitch - pitch;
        }
    }

    /// The starting view again: 45° down at 300, facing north outdoors, the fixed angle indoors; in third person behind
    /// the player
    pub fn reset_view(&mut self, control: CameraControl) {
        let start = self.starting_view(control);
        self.dest_pitch = start.pitch;
        self.dest_distance = start.distance;
        self.dest_yaw = start.yaw;
    }

    fn starting_view(&self, control: CameraControl) -> SavedCameraView {
        if self.third_person {
            return SavedCameraView {
                yaw: control.behind,
                ..SavedCameraView::third_person()
            };
        }
        SavedCameraView {
            yaw: if control.indoor {
                INDOOR_YAW_DEG.to_radians()
            } else {
                0.0
            },
            ..SavedCameraView::default()
        }
    }

    /// A zoom that began at `from` was let go: where it ended near a distance at which a sprite's pixel covers a
    /// whole number of the screen's, it settles there, and sprites are sharpest. Never back to where it began or
    /// further, so a small zoom away from such a distance stays. `screen_h` in real pixels; exact for what stands
    /// as far from the eye as the target does
    pub fn settle_zoom(&mut self, from: f32, screen_h: f32, map_zoom: f32, control: CameraControl) {
        let (min, max) = self.distance_range(control.indoor);
        // where one covers one: `sprite_projection`'s scale, solved for the distance
        let one = self.projection_matrix().col(1).y * screen_h / 2.0 * map_zoom / 75.0;
        let to = self.dest_distance;
        let near = (1..=SHARP_MOST)
            .map(|pixels| one / pixels as f32)
            .map(|from_feet| {
                if self.third_person {
                    third_person::distance_to_feet(from_feet, self.dest_pitch)
                } else {
                    from_feet
                }
            })
            .filter(|sharp| (min..=max).contains(sharp))
            .filter(|sharp| (to - sharp).abs() <= sharp * SHARP_REACH)
            .filter(|sharp| (sharp - from).abs() > 1.0 && (sharp - from) * (to - from) > 0.0)
            .min_by(|a, b| (to - a).abs().total_cmp(&(to - b).abs()));
        if let Some(sharp) = near {
            self.dest_distance = sharp;
        }
    }

    fn rotate(&mut self, delta_deg: f32, control: CameraControl) {
        let yaw = self.dest_yaw + delta_deg.to_radians();
        let banded = control.indoor && !control.gm && !control.unbounded && !self.third_person;
        self.dest_yaw = if banded {
            let fixed = INDOOR_YAW_DEG.to_radians();
            let half = INDOOR_YAW_HALF_DEG.to_radians();
            yaw.clamp(fixed - half, fixed + half)
        } else {
            yaw
        };
    }

    fn adjust_pitch(&mut self, delta_deg: f32, control: CameraControl) {
        let mut deg = self.dest_pitch.to_degrees() + delta_deg;
        if self.third_person && !control.unbounded {
            let (min, max) = third_person::PITCH_DEG;
            deg = deg.clamp(min, max);
        } else if !control.unbounded {
            let half = pitch_half_width_deg(control.indoor);
            deg = deg.min(PITCH_CENTER_DEG + half);
            // Ctrl widens the floor, and the angle it reaches survives release
            // because nothing re-clamps until the next adjustment.
            let floor = if control.ctrl && self.dest_distance <= OUTDOOR_MAX_DISTANCE {
                PITCH_CENTER_DEG - half
            } else {
                PITCH_NARROW_CENTER_DEG - half
            };
            deg = deg.max(floor);
        }
        self.dest_pitch = deg.to_radians();
    }

    fn adjust_distance(&mut self, delta: f32, control: CameraControl) {
        let (min, max) = self.distance_range(control.indoor);
        let distance = self.dest_distance + delta;
        self.dest_distance = if self.third_person && !control.unbounded {
            distance.clamp(min, max)
        } else if control.star_gazing {
            let distance = distance.clamp(min, max * STAR_GAZE_DISTANCE_FACTOR);
            if distance > max {
                self.dest_pitch = self.dest_pitch.max(STAR_GAZE_MIN_PITCH_DEG.to_radians());
            }
            distance
        } else if control.ctrl || control.unbounded {
            distance.max(BYPASS_MIN_DISTANCE)
        } else {
            distance.clamp(min, max)
        };
    }

    /// Advance the current view towards its destination: one step per frame at
    /// the nominal 60Hz, more only when a frame ran long and half a one at
    /// 120Hz, so the view moves in every frame and as fast at each rate.
    /// Rounding rather than accumulating keeps a jittery frame clock from
    /// turning into a jittery camera.
    pub fn interpolate(&mut self, delta: f32) {
        self.pending += delta;
        let mut steps = (self.pending / INTERP_STEP / INTERP_SHARE).round() * INTERP_SHARE;
        if self.pending < INTERP_STEP * INTERP_SHARE * 0.7 {
            return;
        }
        self.pending = 0.0;
        steps = steps.min(INTERP_MAX_STEPS);
        while steps > 0.0 {
            self.interpolate_once(steps.min(1.0));
            steps -= 1.0;
        }
    }

    /// `steps`: a whole one or a part of it
    fn interpolate_once(&mut self, steps: f32) {
        self.dest_yaw = wrap_pi(self.dest_yaw);
        let yaw_error = wrap_pi(self.dest_yaw - self.yaw).to_degrees();
        self.yaw = wrap_pi(self.yaw + Self::angle_step(yaw_error, steps).to_radians());

        let pitch_error = (self.dest_pitch - self.pitch).to_degrees();
        self.pitch += Self::angle_step(pitch_error, steps).to_radians();

        self.distance += ease(self.dest_distance - self.distance, DISTANCE_SNAP, steps);

        if self.third_person {
            let bands = (
                [TARGET_BIG, TARGET_SMALL],
                [TARGET_BIG_DIVISOR, TARGET_SMALL_DIVISOR],
            );
            self.target = third_person::follow_target(
                self.target,
                self.dest_target,
                self.yaw,
                steps * INTERP_STEP,
                |gap| interpolation_step(gap, bands.0, bands.1, steps),
            );
            return;
        }
        for axis in 0..3 {
            self.target[axis] += interpolation_step(
                self.dest_target[axis] - self.target[axis],
                [TARGET_BIG, TARGET_SMALL],
                [TARGET_BIG_DIVISOR, TARGET_SMALL_DIVISOR],
                steps,
            );
        }
    }

    fn angle_step(error_deg: f32, steps: f32) -> f32 {
        ease(error_deg, ANGLE_SNAP_DEG, steps)
    }

    /// The player's feet, which `target` follows
    pub fn player(&self) -> glam::Vec3 {
        self.dest_target
    }

    /// The black between the player and the eye goes, and comes back, in a moment. The classic view keeps a painted wall
    /// that hides the player, as it always did
    pub(crate) fn uncover(&mut self, hidden: Hidden, seconds: f32) {
        let step = seconds / UNCOVER_TIME;
        self.uncovered = if hidden > Hidden::ByWall || self.third_person && hidden != Hidden::No {
            self.uncovers_top = hidden == Hidden::ByTop;
            (self.uncovered + step).min(1.0)
        } else {
            (self.uncovered - step).max(0.0)
        };
    }

    /// Whether black at this point is out of the picture: `cut_away.wgsl` for a point
    pub(crate) fn uncovers(&self, at: glam::Vec3) -> bool {
        let [half_width, half_height, gone, _] = CutAway::from_camera(self).black;
        let view = self.view_matrix();
        let to = at - self.player();
        let ahead = glam::Vec2::new(-view.row(2).x, -view.row(2).z).normalize_or_zero();
        let in_front = -glam::Vec2::new(to.x, to.z).dot(ahead);
        let body = to + glam::Vec3::Y * 7.0;
        let seen = glam::Vec2::new(
            view.row(0).truncate().dot(body) / half_width,
            view.row(1).truncate().dot(body) / half_height,
        );
        // the middle of the dithered edge
        gone > 0.5 && in_front >= 1.0 && seen.length() < 0.875
    }

    /// The point the view turns around: the feet, or in third person the character's middle. `target` stays at the feet,
    /// where shadows, lamps and grass want it
    fn look_point(&self) -> glam::Vec3 {
        let up = if self.third_person {
            third_person::LOOK_HEIGHT
        } else {
            0.0
        };
        self.target - glam::Vec3::Y * up
    }

    /// How far toward the eye an upright sprite's depth moves, so the ground at the feet does not cover them. The lower
    /// the eye, the longer the ground is seen over there
    pub fn entity_depth_bias(&self) -> f32 {
        let classic = crate::effect_sprite::ENTITY_DEPTH_BIAS_UNITS;
        if !self.third_person {
            return classic;
        }
        let to_eye = self.eye() - self.look_point();
        let over = (-to_eye.y).max(f32::EPSILON);
        (classic * to_eye.x.hypot(to_eye.z) / over).clamp(classic, 3.0 * classic)
    }

    /// Eye position before the terrain clamp; sample the ground here to fill
    /// [`Camera::eye_floor`].
    pub fn eye_unclamped(&self) -> glam::Vec3 {
        if self.third_person {
            let (length, lift) = self
                .arm
                .map_or((self.distance, 0.0), |a| (a.length, a.lift));
            return self.look_point()
                + third_person::distance_direction(self.yaw, self.pitch + lift) * length;
        }
        self.look_point()
            + glam::Vec3::new(
                self.distance * self.pitch.cos() * self.yaw.sin(),
                -self.distance * self.pitch.sin(),
                -self.distance * self.pitch.cos() * self.yaw.cos(),
            )
    }

    pub fn eye(&self) -> glam::Vec3 {
        let mut eye = self.eye_unclamped();
        if let Some(floor) = self.eye_floor
            && eye.y > floor
        {
            eye.y = floor;
        }
        eye
    }

    pub fn view_matrix(&self) -> glam::Mat4 {
        glam::Mat4::look_at_rh(
            self.eye() + self.shake_offset,
            self.look_point() + self.shake_offset,
            glam::Vec3::NEG_Y,
        )
    }

    pub fn projection_matrix(&self) -> glam::Mat4 {
        glam::Mat4::perspective_rh(self.fov_y, self.aspect, self.near, self.far)
    }

    pub fn view_projection(&self) -> glam::Mat4 {
        self.projection_matrix() * self.view_matrix()
    }

    pub fn right_vector(&self) -> glam::Vec3 {
        self.view_matrix().row(0).truncate()
    }

    pub fn world_to_screen(
        &self,
        wx: f32,
        wy: f32,
        wz: f32,
        screen_w: f32,
        screen_h: f32,
    ) -> Option<(f32, f32)> {
        project(
            self.view_projection(),
            glam::Vec3::new(wx, wy, wz),
            screen_w,
            screen_h,
        )
    }

    pub fn is_world_pos_visible(&self, wx: f32, wy: f32, wz: f32, ndc_margin: f32) -> bool {
        let clip = self.view_projection() * glam::Vec4::new(wx, wy, wz, 1.0);
        if clip.w <= 0.0 {
            return false;
        }
        let ndc = clip.truncate() / clip.w;
        let m = 1.0 + ndc_margin;
        ndc.x.abs() <= m && ndc.y.abs() <= m && ndc.z >= 0.0 && ndc.z <= 1.0
    }

    pub fn world_to_screen_with_depth(
        &self,
        wx: f32,
        wy: f32,
        wz: f32,
        screen_w: f32,
        screen_h: f32,
    ) -> Option<(f32, f32, f32, f32)> {
        let clip = self.view_projection() * glam::Vec4::new(wx, wy, wz, 1.0);
        if clip.w <= 0.0 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        let sx = (ndc.x + 1.0) * 0.5 * screen_w;
        let sy = (1.0 - ndc.y) * 0.5 * screen_h;
        Some((sx, sy, ndc.z, clip.w))
    }

    pub fn perspective_scale(&self, wx: f32, wy: f32, wz: f32, screen_h: f32) -> f32 {
        let clip = self.view_projection() * glam::Vec4::new(wx, wy, wz, 1.0);
        if clip.w <= 0.0 {
            return 1.0;
        }
        let proj_y = self.projection_matrix().col(1).y;
        proj_y / clip.w * screen_h / 2.0
    }

    /// The way from `from` to `to` on screen, in degrees: 0 straight down, 90 to the right, 180 up (kRO's facing as
    /// its effect pickers read it, 0x789610); `None` when either is behind the camera or they meet on screen
    pub fn screen_facing(&self, from: [f32; 3], to: [f32; 3]) -> Option<f32> {
        self.screen_facing_in(self.view_projection(), from, to)
    }

    /// [`Self::screen_facing`] with the camera's `view_projection()` already made, for many at once
    pub fn screen_facing_in(
        &self,
        view_projection: glam::Mat4,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Option<f32> {
        let on_screen = |p: [f32; 3]| project(view_projection, p.into(), self.aspect, 1.0);
        let ((fx, fy), (tx, ty)) = (on_screen(from)?, on_screen(to)?);
        let (dx, dy) = (tx - fx, ty - fy);
        (dx != 0.0 || dy != 0.0).then(|| dx.atan2(dy).to_degrees().rem_euclid(360.0))
    }

    /// 0=S, 1=SW, 2=W, 3=NW, 4=N, 5=NE, 6=E, 7=SE
    pub fn direction_index(&self) -> u8 {
        if self.third_person {
            self.sector
        } else {
            self.yaw_sector()
        }
    }

    /// Once a frame in third person: a view that turns with the walk may rest right on a border between two
    /// directions, where every sprite would flip back and forth. All of a frame is drawn by the one
    pub fn settle_sector(&mut self) {
        let off = wrap_pi(self.yaw - f32::from(self.sector) * std::f32::consts::FRAC_PI_4).abs();
        if off > std::f32::consts::FRAC_PI_8 + SECTOR_SLACK_DEG.to_radians() {
            self.sector = self.yaw_sector();
        }
    }

    fn yaw_sector(&self) -> u8 {
        let angle = self.yaw.rem_euclid(std::f32::consts::TAU);
        let sector = ((angle + std::f32::consts::FRAC_PI_8) / std::f32::consts::FRAC_PI_4) as u8;
        sector % 8
    }

    pub fn screen_to_ray(
        &self,
        screen_x: f32,
        screen_y: f32,
        screen_w: f32,
        screen_h: f32,
    ) -> (glam::Vec3, glam::Vec3) {
        let ndc_x = (2.0 * screen_x / screen_w) - 1.0;
        let ndc_y = 1.0 - (2.0 * screen_y / screen_h);
        let inv_vp = self.view_projection().inverse();

        let near = inv_vp * glam::Vec4::new(ndc_x, ndc_y, -1.0, 1.0);
        let far = inv_vp * glam::Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        let near = near.truncate() / near.w;
        let far = far.truncate() / far.w;
        let dir = (far - near).normalize();
        (near, dir)
    }
}

/// What the map's shaders leave out in front of the player (`cut_away.wgsl`)
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CutAway {
    pub feet: [f32; 4],
    /// Half width and half height round the body's middle, and how far it is gone: of the black round a room
    pub black: [f32; 4],
    /// Of everything else, in third person only; and the share of the distance in which what the eye all but touches goes
    pub rest: [f32; 4],
}

impl CutAway {
    fn from_camera(camera: &Camera) -> Self {
        let [x, y, z] = camera.player().to_array();
        let arm = camera.eye().distance(camera.look_point());
        // in third person wider than the picture at the player, a room is seen whole; the classic view keeps its look
        // but round the player
        let (rest, [half_width, half_height]) = match camera.uncovers_top {
            _ if camera.third_person => (1.0, [camera.distance, camera.distance * 0.75]),
            false => (0.0, [45.0, 36.0]),
            true => (0.0, [12.0, 14.0]),
        };
        Self {
            feet: [x, y, z, 0.0],
            black: [half_width, half_height, camera.uncovered, 0.0],
            // a wall pulled the eye in: a floor of planks at the feet is not in its way
            rest: [10.0, 12.0, rest, (arm / 75.0).min(1.0)],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    pub view_proj: [[f32; 4]; 4],
    pub view: [[f32; 4]; 4],
    pub proj: [[f32; 4]; 4],
    pub eye_pos: [f32; 4],
    pub cut: CutAway,
}

impl CameraUniform {
    pub fn from_camera(camera: &Camera) -> Self {
        let eye = camera.eye();
        Self {
            view_proj: camera.view_projection().to_cols_array_2d(),
            view: camera.view_matrix().to_cols_array_2d(),
            proj: camera.projection_matrix().to_cols_array_2d(),
            eye_pos: [eye.x, eye.y, eye.z, 1.0],
            cut: CutAway::from_camera(camera),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera_arm::Ground;

    #[test]
    fn camera_eye_at_default_is_above_and_behind_target() {
        let camera = Camera::default();
        let eye = camera.eye();
        assert!(eye.y < camera.target.y);
        assert!(eye.z < camera.target.z);
    }

    #[test]
    fn view_projection_transforms_target_near_center() {
        let camera = Camera::default();
        let vp = camera.view_projection();
        let clip = vp * glam::Vec4::new(camera.target.x, camera.target.y, camera.target.z, 1.0);
        let ndc = clip.truncate() / clip.w;
        assert!(ndc.x.abs() < 0.1, "ndc.x = {}", ndc.x);
        assert!(ndc.y.abs() < 0.5, "ndc.y = {}", ndc.y);
    }

    #[test]
    fn yaw_rotates_eye_around_target() {
        let mut camera = Camera::default();
        let eye0 = camera.eye();
        camera.yaw = std::f32::consts::FRAC_PI_2;
        let eye90 = camera.eye();
        assert!((eye90.x - eye0.x).abs() > 50.0);
        assert!((eye90.y - eye0.y).abs() < 0.01);

        let mut camera = Camera::default();
        camera.apply_drag(30.0, 0.0, CameraControl::default());
        camera.interpolate(1.0);
        assert!(
            camera.eye().x < -1.0,
            "dragging right must swing the eye toward -X, got {}",
            camera.eye().x
        );
    }

    #[test]
    fn screen_center_ray_hits_near_target() {
        let camera = Camera::default();
        let (origin, dir) = camera.screen_to_ray(400.0, 300.0, 800.0, 600.0);
        assert!(dir.y > 0.0, "dir.y = {}", dir.y);
        if dir.y.abs() > 1e-6 {
            let t = -origin.y / dir.y;
            let hit = origin + dir * t;
            assert!(hit.x.abs() < 5.0, "hit.x = {}", hit.x);
            assert!(hit.z.abs() < 5.0, "hit.z = {}", hit.z);
        }
    }

    #[test]
    fn world_to_screen_target_projects_near_center() {
        let camera = Camera::default();
        let t = camera.target;
        let result = camera.world_to_screen(t.x, t.y, t.z, 800.0, 600.0);
        let (sx, sy) = result.expect("target should be visible");
        assert!((sx - 400.0).abs() < 50.0, "sx = {sx}");
        assert!((sy - 300.0).abs() < 200.0, "sy = {sy}");
    }

    #[test]
    fn screen_facing_reads_down_right_up_left_as_kro_does() {
        let camera = Camera::default();
        let at = |dx: f32, dz: f32| {
            let t = camera.target.to_array();
            camera
                .screen_facing(t, [t[0] + dx, t[1], t[2] + dz])
                .unwrap()
        };
        let right = camera.right_vector();
        let toward = |deg: f32| {
            let r = at(right.x * 10.0, right.z * 10.0);
            (r + deg).rem_euclid(360.0)
        };
        assert!(
            (toward(0.0) - 90.0).abs() < 1.0,
            "the camera's right is 90: {}",
            toward(0.0)
        );
        let back = at(-right.x * 10.0, -right.z * 10.0);
        assert!((back - 270.0).abs() < 1.0, "its left 270: {back}");
        let eye = camera.eye();
        let near = at(eye.x - camera.target.x, eye.z - camera.target.z);
        assert!(
            near.min(360.0 - near) < 1.0,
            "toward the camera is down the screen, 0: {near}"
        );
    }

    #[test]
    fn a_look_is_done_at_once_and_keeps_to_the_bands() {
        let mut camera = Camera::default();
        camera.look_by(30.0, -5.0, CameraControl::default());
        let (yaw, pitch) = (camera.yaw, camera.pitch);
        assert!((yaw.to_degrees() - 30.0).abs() < 1e-3 && (pitch.to_degrees() - 40.0).abs() < 1e-3);
        camera.interpolate(1.0);
        assert!((camera.yaw - yaw).abs() < 1e-5 && (camera.pitch - pitch).abs() < 1e-5);
        // what R2 left to ease goes on by itself
        camera.rotate_by(10.0, CameraControl::default());
        camera.look_by(5.0, 0.0, CameraControl::default());
        assert!((camera.yaw - yaw).to_degrees() < 5.1);
        assert!((camera.dest_yaw - yaw).to_degrees() > 14.9);

        camera.look_by(0.0, -90.0, CameraControl::default());
        assert!((camera.dest_pitch.to_degrees() - 25.0).abs() < 1e-3);
        let indoor = CameraControl {
            indoor: true,
            ..CameraControl::default()
        };
        camera.look_by(180.0, 90.0, indoor);
        assert!((camera.dest_yaw.to_degrees() + 25.0).abs() < 1e-3);
        assert!((camera.dest_pitch.to_degrees() - 55.0).abs() < 1e-3);
    }

    #[test]
    fn direction_index_at_yaw_zero() {
        let camera = Camera::default();
        assert_eq!(camera.direction_index(), 0);
    }

    #[test]
    fn direction_index_rotates_with_yaw() {
        let mut camera = Camera::default();
        camera.yaw = std::f32::consts::FRAC_PI_2;
        assert_eq!(camera.direction_index(), 2);
        camera.yaw = std::f32::consts::PI;
        assert_eq!(camera.direction_index(), 4);
    }

    #[test]
    fn a_view_on_a_border_does_not_flip_the_sprites() {
        let mut camera = Camera::default();
        camera.set_view(true, SavedCameraView::third_person());
        for border in 0..8u8 {
            let at = f32::from(border) * 45.0 + 22.5;
            let mut look = |deg: f32| {
                camera.yaw = wrap_pi(deg.to_radians());
                camera.settle_sector();
                camera.direction_index()
            };
            assert_eq!(look(at - 10.0), border);
            for off in [-2.0, 2.0, -2.0, 2.0] {
                assert_eq!(look(at + off), border, "{off} off {at}");
            }
            let next = (border + 1) % 8;
            assert_eq!(look(at + 4.5), next);
            assert_eq!(look(at - 2.0), next);
        }
        // a jump is seen from where it ends, at once
        camera.snap_behind(std::f32::consts::PI);
        assert_eq!(camera.direction_index(), 4);
        // the classic view as ever
        camera.set_view(false, SavedCameraView::default());
        camera.yaw = 24f32.to_radians();
        assert_eq!(camera.direction_index(), 1);
    }

    #[test]
    fn interpolation_bands_divide_then_snap() {
        let step = |error| {
            let (big, small) = (TARGET_BIG_DIVISOR, TARGET_SMALL_DIVISOR);
            interpolation_step(error, [TARGET_BIG, TARGET_SMALL], [big, small], 1.0)
        };
        assert!((step(90.0) - 10.0).abs() < 1e-5);
        assert!((step(1.0) - 0.25).abs() < 1e-5);
        assert!((step(0.01) - 0.01).abs() < 1e-9);
    }

    #[test]
    fn reset_view_goes_back_to_the_starting_view() {
        let mut camera = Camera::default();
        let outdoor = CameraControl::default();
        camera.apply_wheel(4.0, outdoor);
        camera.rotate_by(90.0, outdoor);
        camera.tilt_by(15.0, outdoor);
        camera.reset_view(outdoor);
        assert!((camera.dest_pitch.to_degrees() - DEFAULT_PITCH_DEG).abs() < 1e-4);
        assert!((camera.dest_distance - DEFAULT_DISTANCE).abs() < 1e-4);
        assert!(camera.dest_yaw.abs() < 1e-6);
        let indoor = CameraControl {
            indoor: true,
            ..outdoor
        };
        camera.reset_view(indoor);
        assert!((camera.dest_yaw.to_degrees() - INDOOR_YAW_DEG).abs() < 1e-4);
    }

    #[test]
    fn angles_and_zoom_ease_a_tenth_of_the_gap_a_step() {
        assert!((ease(90.0, ANGLE_SNAP_DEG, 1.0) - 9.0).abs() < 1e-5);
        assert!((ease(1.0, ANGLE_SNAP_DEG, 1.0) - 0.1).abs() < 1e-6);
        assert!((ease(0.01, ANGLE_SNAP_DEG, 1.0) - 0.01).abs() < 1e-9);
        // a wheel notch glides instead of jumping, and never overshoots
        let mut camera = Camera::default();
        camera.dest_distance = camera.distance + 24.3;
        camera.interpolate(1.0 / 60.0);
        assert!((camera.distance - (DEFAULT_DISTANCE + 2.43)).abs() < 1e-3);
        for _ in 0..200 {
            camera.interpolate(1.0 / 60.0);
            assert!(camera.distance <= camera.dest_distance);
        }
        assert_eq!(camera.distance, camera.dest_distance);
    }

    #[test]
    fn the_view_moves_as_fast_at_every_frame_rate() {
        let after_a_tenth = |rate: u32| {
            let mut camera = Camera::default();
            camera.dest_yaw = 1.0;
            for _ in 0..rate / 10 {
                camera.interpolate(1.0 / rate as f32);
            }
            camera.yaw
        };
        let at_60 = after_a_tenth(60);
        for rate in [30, 120, 240] {
            assert!((after_a_tenth(rate) - at_60).abs() < 1e-4, "{rate}");
        }
    }

    #[test]
    fn at_120_frames_a_second_the_view_moves_in_every_one() {
        let mut camera = Camera::default();
        camera.dest_yaw = 1.0;
        camera.set_target(100.0, 0.0, 0.0);
        let mut last = (f32::MAX, f32::MAX);
        for frame in 0..24 {
            let before = (camera.yaw, camera.target.x);
            camera.interpolate(1.0 / 120.0);
            let moved = (camera.yaw - before.0, camera.target.x - before.1);
            assert!(moved.0 > 0.0 && moved.1 > 0.0, "frame {frame} stood still");
            assert!(moved.0 < last.0 && moved.1 < last.1, "frame {frame} jerked");
            last = moved;
        }
    }

    #[test]
    fn a_jittery_60hz_clock_still_steps_evenly() {
        let mut camera = Camera::default();
        camera.dest_distance = camera.distance + 100.0;
        for (step, ms) in [14.0, 19.0, 16.0, 20.0, 13.0].into_iter().enumerate() {
            camera.interpolate(ms / 1000.0);
            let left = 100.0 * 0.9_f32.powi(step as i32 + 1);
            assert!((camera.dest_distance - camera.distance - left).abs() < 1e-2);
        }
    }

    #[test]
    fn yaw_interpolation_turns_the_short_way_and_settles() {
        let mut camera = Camera::default();
        camera.yaw = 10_f32.to_radians();
        camera.dest_yaw = 350_f32.to_radians();
        camera.interpolate(1.0 / 60.0);
        assert!(
            camera.yaw < 10_f32.to_radians(),
            "yaw = {}",
            camera.yaw.to_degrees()
        );

        for _ in 0..600 {
            camera.interpolate(1.0 / 60.0);
        }
        let error = wrap_pi(camera.dest_yaw - camera.yaw).to_degrees();
        assert!(error.abs() < 1e-3, "residual yaw error {error}");
    }

    #[test]
    fn diagonal_target_moves_glide_on_both_axes() {
        let mut camera = Camera::default();
        camera.set_target(100.0, 0.0, 100.0);
        camera.interpolate(1.0 / 60.0);
        assert!(camera.target.x > 0.0 && camera.target.x < 100.0);
        assert!((camera.target.x - camera.target.z).abs() < 1e-4);

        for _ in 0..600 {
            camera.interpolate(1.0 / 60.0);
        }
        assert!((camera.target.x - 100.0).abs() < 1e-2);
        assert!((camera.target.z - 100.0).abs() < 1e-2);
    }

    #[test]
    fn pitch_band_is_narrow_until_ctrl_and_the_reached_angle_persists() {
        let mut camera = Camera::default();
        let outdoor = CameraControl::default();
        camera.apply_wheel(
            20.0,
            CameraControl {
                shift: true,
                ..outdoor
            },
        );
        assert!((camera.dest_pitch.to_degrees() - 50.0).abs() < 1e-4);

        let ctrl = CameraControl {
            shift: true,
            ctrl: true,
            ..outdoor
        };
        camera.apply_wheel(20.0, ctrl);
        assert!((camera.dest_pitch.to_degrees() - 25.0).abs() < 1e-4);

        camera.apply_drag(40.0, 0.0, outdoor);
        camera.interpolate(1.0);
        assert!(
            (camera.dest_pitch.to_degrees() - 25.0).abs() < 1e-4,
            "a Ctrl-widened pitch must survive release, got {}",
            camera.dest_pitch.to_degrees()
        );

        camera.apply_wheel(
            1.0,
            CameraControl {
                shift: true,
                ..outdoor
            },
        );
        assert!((camera.dest_pitch.to_degrees() - 50.0).abs() < 1e-4);
    }

    #[test]
    fn wheel_zooms_out_within_the_band_and_ctrl_bypasses_it() {
        let mut camera = Camera::default();
        let outdoor = CameraControl::default();
        camera.apply_wheel(1.0, outdoor);
        assert!((camera.dest_distance - (DEFAULT_DISTANCE + 24.3)).abs() < 1e-3);

        camera.apply_wheel(-100.0, outdoor);
        assert!((camera.dest_distance - OUTDOOR_MIN_DISTANCE).abs() < 1e-3);

        camera.apply_wheel(
            -1.0,
            CameraControl {
                ctrl: true,
                ..outdoor
            },
        );
        assert!(camera.dest_distance < OUTDOOR_MIN_DISTANCE);
    }

    #[test]
    fn indoor_entry_faces_the_fixed_angle_and_rotation_stays_banded() {
        let mut camera = Camera::default();
        camera.dest_yaw = std::f32::consts::PI;
        camera.on_map_enter(true, SavedCameraView::default());
        assert!((camera.yaw.to_degrees() - INDOOR_YAW_DEG).abs() < 1e-4);
        assert!((camera.dest_yaw.to_degrees() - INDOOR_YAW_DEG).abs() < 1e-4);

        let indoor = CameraControl {
            indoor: true,
            ..Default::default()
        };
        camera.apply_drag(-500.0, 0.0, indoor);
        assert!((camera.dest_yaw.to_degrees() - (INDOOR_YAW_DEG + 20.0)).abs() < 1e-4);

        camera.apply_drag(-500.0, 0.0, CameraControl { gm: true, ..indoor });
        assert!(camera.dest_yaw.to_degrees() > INDOOR_YAW_DEG + 20.0);
    }

    #[test]
    fn reset_gesture_picks_one_axis_and_spares_the_indoor_yaw() {
        let outdoor = CameraControl::default();
        let mut camera = Camera::default();
        camera.apply_drag(100.0, 0.0, outdoor);
        camera.apply_wheel(10.0, outdoor);
        let zoomed = camera.dest_distance;

        camera.apply_reset_gesture(outdoor);
        assert!(camera.dest_yaw.abs() < 1e-6);
        assert!((camera.dest_distance - zoomed).abs() < 1e-6);

        camera.apply_reset_gesture(CameraControl {
            ctrl: true,
            ..outdoor
        });
        assert!((camera.dest_distance - 300.0).abs() < 1e-4);

        camera.apply_reset_gesture(CameraControl {
            shift: true,
            ..outdoor
        });
        assert!((camera.dest_pitch.to_degrees() - 50.0).abs() < 1e-4);

        let indoor = CameraControl {
            indoor: true,
            ..Default::default()
        };
        camera.on_map_enter(true, SavedCameraView::default());
        camera.apply_reset_gesture(indoor);
        assert!((camera.dest_yaw.to_degrees() - INDOOR_YAW_DEG).abs() < 1e-4);
    }

    #[test]
    fn map_entry_pulls_the_saved_view_into_the_environment_bands() {
        let mut camera = Camera::default();
        let saved = SavedCameraView {
            yaw: 100_f32.to_radians(),
            pitch: 60_f32.to_radians(),
            distance: 800.0,
        };
        camera.on_map_enter(false, saved);
        assert!((camera.distance - 800.0).abs() < 1e-4);
        assert!((camera.dest_distance - 800.0).abs() < 1e-4);
        assert!((camera.pitch.to_degrees() - 60.0).abs() < 1e-4);

        camera.on_map_enter(true, saved);
        assert!((camera.pitch.to_degrees() - 55.0).abs() < 1e-4);
        assert!((camera.dest_distance - INDOOR_MAX_DISTANCE).abs() < 1e-4);
    }

    #[test]
    fn leaving_an_indoor_map_restores_the_outdoor_view() {
        let mut camera = Camera::default();
        let outdoor = CameraControl::default();
        camera.apply_drag(100.0, 0.0, outdoor);
        camera.apply_drag(
            0.0,
            -20.0,
            CameraControl {
                shift: true,
                ..outdoor
            },
        );
        camera.apply_wheel(10.0, outdoor);
        let outdoor_view = camera.saved_view();

        camera.on_map_enter(true, SavedCameraView::default());
        assert!((camera.dest_yaw.to_degrees() - INDOOR_YAW_DEG).abs() < 1e-4);
        camera.apply_wheel(
            10.0,
            CameraControl {
                indoor: true,
                ..outdoor
            },
        );

        camera.on_map_enter(false, outdoor_view);
        assert!((camera.yaw.to_degrees() + 100.0).abs() < 1e-4);
        assert!((camera.dest_yaw.to_degrees() + 100.0).abs() < 1e-4);
        assert!((camera.dest_pitch - outdoor_view.pitch).abs() < 1e-4);
        assert!((camera.dest_distance - outdoor_view.distance).abs() < 1e-4);
        assert!(
            camera.dest_distance > DEFAULT_DISTANCE,
            "zoom must come back as the player left it, got {}",
            camera.dest_distance
        );
    }

    /// The Pocket Nova's 960 pixels, on a map of the usual 10-unit cells
    fn settled(from: f32, to: f32, indoor: bool) -> f32 {
        let mut camera = Camera {
            dest_distance: to,
            ..Default::default()
        };
        let control = CameraControl {
            indoor,
            ..Default::default()
        };
        camera.settle_zoom(from, 960.0, 10.0, control);
        camera.dest_distance
    }

    #[test]
    fn a_zoom_let_go_settles_where_sprite_pixels_are_whole() {
        for (from, to, sharp, pixels) in [
            (300.0, 470.0, 486.0, 1.0),
            (300.0, 500.0, 486.0, 1.0),
            (300.0, 255.0, 243.0, 2.0),
            (300.0, 230.0, 243.0, 2.0),
        ] {
            let at = settled(from, to, false);
            assert!((at - sharp).abs() < 1.0, "{from} to {to} settles at {at}");
            // what is drawn there: a sprite's pixel over the screen's
            let mut camera = Camera::default();
            camera.distance = at;
            let scale = camera.perspective_scale(0.0, 0.0, 0.0, 960.0) * 10.0 / 75.0;
            assert!((scale - pixels).abs() < 1e-3, "{scale}");
        }
    }

    #[test]
    fn a_zoom_elsewhere_stays_where_it_was_let_go() {
        // nowhere near one
        assert_eq!(settled(300.0, 380.0, false), 380.0);
        // away from one: not pulled back to it, however small the step
        assert_eq!(settled(486.1, 470.0, false), 470.0);
        assert_eq!(settled(470.0, 455.0, false), 455.0);
        // the one beyond an indoor map's band
        assert_eq!(settled(250.0, 300.0, true), 300.0);
    }

    #[test]
    fn star_gazing_zooms_three_times_out_and_raises_the_pitch() {
        let mut camera = Camera::default();
        let control = CameraControl {
            star_gazing: true,
            ..Default::default()
        };
        camera.apply_wheel(1000.0, control);
        assert!(
            (camera.dest_distance - OUTDOOR_MAX_DISTANCE * 3.0).abs() < 1e-3,
            "distance = {}",
            camera.dest_distance
        );
        assert!(camera.dest_pitch.to_degrees() >= 50.0);
    }

    #[test]
    fn eye_never_sinks_below_the_ground_under_it() {
        let mut camera = Camera::default();
        let free = camera.eye().y;
        camera.eye_floor = Some(free - 10.0);
        assert!((camera.eye().y - (free - 10.0)).abs() < 1e-4);
        camera.eye_floor = Some(free + 10.0);
        assert!((camera.eye().y - free).abs() < 1e-4);
    }

    #[test]
    fn camera_uniform_matches_matrices() {
        let camera = Camera::default();
        let uniform = CameraUniform::from_camera(&camera);
        let vp_from_uniform = glam::Mat4::from_cols_array_2d(&uniform.view_proj);
        let vp_direct = camera.view_projection();
        for i in 0..16 {
            assert!(
                (vp_from_uniform.to_cols_array()[i] - vp_direct.to_cols_array()[i]).abs() < 1e-6,
            );
        }
    }

    fn third_person_at(view: SavedCameraView) -> Camera {
        let mut camera = Camera::default();
        camera.set_view(true, view);
        camera
    }

    #[test]
    fn third_person_has_its_own_bands_indoors_too_and_turns_freely() {
        for indoor in [false, true] {
            let mut camera = third_person_at(SavedCameraView::third_person());
            for (shift, ctrl) in [(false, false), (true, false), (false, true), (true, true)] {
                let control = CameraControl {
                    indoor,
                    shift,
                    ctrl,
                    star_gazing: true,
                    ..Default::default()
                };
                for notches in [100.0, -100.0] {
                    camera.apply_wheel(notches, control);
                    camera.tilt_by(notches, control);
                    let pitch = camera.dest_pitch.to_degrees();
                    assert!((11.99..=50.01).contains(&pitch), "{pitch}");
                    assert!((55.0..=240.0).contains(&camera.dest_distance));
                }
            }
            let control = CameraControl {
                indoor,
                ..Default::default()
            };
            camera.rotate_by(170.0, control);
            assert!((camera.dest_yaw.to_degrees() - 170.0).abs() < 1e-3);
        }
    }

    #[test]
    fn third_person_resets_go_behind_the_character() {
        let control = CameraControl {
            indoor: true,
            behind: 2.0,
            ..Default::default()
        };
        let far = SavedCameraView {
            yaw: 0.5,
            pitch: 0.8,
            distance: 200.0,
        };
        let mut camera = third_person_at(far);
        camera.reset_view(control);
        assert_eq!(camera.dest_yaw, 2.0);
        assert!((camera.dest_pitch.to_degrees() - 20.0).abs() < 1e-4);
        assert_eq!(camera.dest_distance, 116.0);

        let mut camera = third_person_at(far);
        camera.apply_reset_gesture(control);
        assert_eq!((camera.dest_yaw, camera.dest_distance), (2.0, 200.0));
        camera.apply_reset_gesture(CameraControl {
            ctrl: true,
            ..control
        });
        assert_eq!((camera.dest_pitch, camera.dest_distance), (0.8, 116.0));
        camera.apply_reset_gesture(CameraControl {
            shift: true,
            ..control
        });
        assert!((camera.dest_pitch.to_degrees() - 20.0).abs() < 1e-4);
    }

    #[test]
    fn the_classic_view_comes_back_as_it_was_left() {
        let mut camera = Camera::default();
        let outdoor = CameraControl::default();
        camera.rotate_by(30.0, outdoor);
        camera.apply_wheel(3.0, outdoor);
        for _ in 0..300 {
            camera.interpolate(1.0 / 60.0);
        }
        let (left, view) = (camera.saved_view(), camera.view_projection());
        camera.set_view(true, SavedCameraView::third_person());
        assert!((camera.fov_y.to_degrees() - 30.0).abs() < 1e-4);
        assert_eq!(camera.near, 3.0);
        camera.set_view(false, left);
        assert!(camera.view_projection().abs_diff_eq(view, 1e-3));
    }

    #[test]
    fn the_starting_distance_shows_a_sprite_pixel_as_two() {
        let camera = third_person_at(SavedCameraView::third_person());
        let scale = camera.perspective_scale(0.0, 0.0, 0.0, 960.0) * 10.0 / 75.0;
        assert!((scale - 2.0).abs() < 0.02, "{scale}");
        // a zoom let go near it settles there
        let mut camera = camera;
        camera.dest_distance = 125.0;
        camera.settle_zoom(200.0, 960.0, 10.0, CameraControl::default());
        camera.distance = camera.dest_distance;
        let scale = camera.perspective_scale(0.0, 0.0, 0.0, 960.0) * 10.0 / 75.0;
        assert!((scale - 2.0).abs() < 0.03, "{scale}");
    }

    #[test]
    fn sizes_made_for_the_classic_lens_go_by_its_distance() {
        let mut camera = Camera::default();
        assert_eq!(camera.classic_distance(300.0), 300.0);
        let classic = camera.perspective_scale(0.0, 0.0, 0.0, 960.0);
        camera = third_person_at(SavedCameraView::third_person());
        let there = camera.classic_distance(camera.distance);
        let look = camera.look_point();
        let scale = camera.perspective_scale(look.x, look.y, look.z, 960.0);
        assert!((scale * there / 300.0 - classic).abs() < 1e-3);
    }

    #[test]
    fn the_arm_leaves_the_players_view_alone() {
        let mut camera = third_person_at(SavedCameraView::third_person());
        let own = camera.saved_view();
        camera.keep_clear(
            &Surroundings {
                ground: &|at| {
                    Some(Ground {
                        top: if at.y < -30.0 { -200.0 } else { 0.0 },
                        hollow: false,
                    })
                },
                wall: &|_, _| None,
            },
            1.0 / 60.0,
        );
        let eye = camera.eye();
        assert!(eye.z > -30.0 && eye.distance(camera.look_point()) < 116.0);
        assert!(camera.classic_distance(300.0) < 300.0);
        let kept = camera.saved_view();
        assert_eq!((own.pitch, own.distance), (kept.pitch, kept.distance));
        // the classic view knows no arm
        camera.set_view(false, SavedCameraView::default());
        assert_eq!(camera.eye().y, camera.eye_unclamped().y);
        assert_eq!(camera.classic_distance(300.0), 300.0);
    }

    #[test]
    fn the_player_is_cut_free_the_classic_view_only_of_black() {
        let mut camera = Camera::default();
        camera.set_target(3.0, -4.0, 5.0);
        let cut = CameraUniform::from_camera(&camera).cut;
        assert_eq!((cut.black[2], cut.rest[2]), (0.0, 0.0));
        // what hides the player there: a painted wall stays, its black top goes close by, plain black wide
        let mut uncovered = |hidden| {
            camera.uncover(Hidden::No, UNCOVER_TIME);
            camera.uncover(hidden, UNCOVER_TIME);
            let cut = CameraUniform::from_camera(&camera).cut;
            assert_eq!(cut.rest[2], 0.0);
            (cut.black[2], cut.black[0])
        };
        assert_eq!(uncovered(Hidden::ByWall).0, 0.0);
        let (top, black) = (uncovered(Hidden::ByTop), uncovered(Hidden::ByBlack));
        assert_eq!((top.0, black.0), (1.0, 1.0));
        assert!(top.1 < black.1 / 3.0);
        camera.uncover(Hidden::No, UNCOVER_TIME);

        camera.set_view(true, SavedCameraView::third_person());
        camera.uncover(Hidden::ByWall, UNCOVER_TIME / 2.0);
        let cut = CameraUniform::from_camera(&camera).cut;
        // round the player, not round the view that follows
        assert_eq!(cut.feet, [3.0, -4.0, 5.0, 0.0]);
        assert_eq!((cut.black[2], cut.rest[2]), (0.5, 1.0));
        camera.uncover(Hidden::No, UNCOVER_TIME);
        assert_eq!(CameraUniform::from_camera(&camera).cut.black[2], 0.0);
    }

    #[test]
    fn the_floor_in_the_picture_stays_however_near_the_eye() {
        // cut_away.wgsl, CUT_NEAR
        let whole_from = 45.0;
        for pitch in [12f32, 20.0, 35.0, 50.0, 70.0] {
            for length in [12.0, 20.0, 30.0, 55.0, 116.0, 240.0] {
                let mut view = SavedCameraView::third_person();
                (view.pitch, view.distance) = (pitch.to_radians(), length);
                let mut camera = Camera::default();
                camera.set_view(true, view);
                // the nearest of it: straight down from the eye, or at the lower edge
                let lowest = (pitch + third_person::FOV_DEG / 2.0).min(90.0).to_radians();
                let floor = -camera.eye().y / lowest.sin();
                let share = CameraUniform::from_camera(&camera).cut.rest[3];
                assert!(share * whole_from <= floor, "{pitch} {length}: {floor}");
                assert!(length < 116.0 || share == 1.0);
            }
        }
    }

    #[test]
    fn a_tap_goes_through_what_is_cut_away_and_nothing_else() {
        let mut camera = Camera::default();
        // toward the eye, which is south of the player, up on the way to it, and to the side
        let at = |camera: &Camera, near: f32, aside: f32| {
            let way = camera.player().lerp(camera.eye(), near);
            camera.uncovers(way + glam::Vec3::X * aside)
        };
        assert!(!at(&camera, 0.1, 0.0), "nothing is cut");
        camera.uncover(Hidden::ByBlack, 1.0);
        assert!(at(&camera, 0.1, 0.0) && at(&camera, 0.1, 35.0));
        assert!(!at(&camera, 0.1, 45.0) && !at(&camera, -0.1, 0.0));
        camera.uncover(Hidden::ByTop, 1.0);
        assert!(at(&camera, 0.1, 9.0) && !at(&camera, 0.1, 12.0));
        // in third person as wide as the picture
        camera.set_view(true, SavedCameraView::third_person());
        assert!(at(&camera, 0.3, 90.0) && !at(&camera, -0.3, 0.0));
    }

    #[test]
    fn the_lower_the_eye_the_nearer_a_sprites_depth() {
        let bias = |third_person, tilt: f32| {
            let mut camera = Camera::default();
            let mut view = SavedCameraView::third_person();
            view.pitch = tilt.to_radians();
            camera.set_view(third_person, view);
            camera.entity_depth_bias()
        };
        for tilt in [12.0, 45.0] {
            assert_eq!(bias(false, tilt), 4.0);
        }
        assert_eq!(bias(true, 12.0), 12.0);
        assert!((bias(true, 35.0) - 4.0 / 35f32.to_radians().tan()).abs() < 1e-3);
        assert_eq!(bias(true, 60.0), 4.0);
    }

    #[test]
    fn a_zigzag_walk_hardly_sways_the_third_person_view() {
        // 22.5° off the view's own way: a straight step, then a diagonal one, 150 ms each
        let mut camera = third_person_at(SavedCameraView::third_person());
        let (cell, step) = (5.0, 9);
        let (mut at, mut path) = (glam::Vec2::ZERO, Vec::new());
        for n in 0..80 {
            let way = glam::Vec2::new((n % 2) as f32, 1.0) * cell;
            for _ in 0..step {
                at += way / step as f32;
                camera.set_target(at.x, 0.0, at.y);
                camera.interpolate(1.0 / 60.0);
                path.push((at, camera.target));
                assert!((camera.target.x - at.x).abs() <= 7.5 + 1e-3);
            }
        }
        // off the straight line both take, over the walk's second half
        let swing = |x: fn(&(glam::Vec2, glam::Vec3)) -> f32| {
            let walked = &path[path.len() / 2..];
            let slope = cell / (2 * step) as f32;
            let off: Vec<f32> = walked
                .iter()
                .enumerate()
                .map(|(i, p)| x(p) - slope * i as f32)
                .collect();
            let most = off.iter().copied().fold(f32::MIN, f32::max);
            most - off.iter().copied().fold(f32::MAX, f32::min)
        };
        let (walked, seen) = (swing(|p| p.0.x), swing(|p| p.1.x));
        assert!(seen < walked / 3.0, "{seen} of {walked}");
    }

    #[test]
    fn the_third_person_target_follows_as_fast_at_every_frame_rate() {
        let after = |rate: u32| {
            let mut camera = third_person_at(SavedCameraView::third_person());
            camera.set_target(6.0, -4.0, 3.0);
            for _ in 0..rate / 5 {
                camera.interpolate(1.0 / rate as f32);
            }
            camera.target
        };
        for rate in [30, 120] {
            assert!(after(rate).abs_diff_eq(after(60), 0.02), "{rate}");
        }
    }
}
