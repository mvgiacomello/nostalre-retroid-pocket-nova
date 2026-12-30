//! The left stick's walk (`gamepad.rs`), apart from the pad and the game. The way it points is turned into a line over the
//! map and the walk goes to the cells along it: a target 3 cells ahead of the player rounds to 16 directions, and
//! its path takes the diagonal steps first, so pushed 10° it went 45° and pushed 5° straight on.
//!
//! Angles are the entities' directions and the camera's yaw: radians from the map's north (+y), turning to the west, so
//! that forward is the yaw itself and direction `n` is `n` eighths.

use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_4, FRAC_PI_8, PI, TAU};
use std::time::{Duration, Instant};

use nostalre_formats::gat::GatFile;
use nostalre_game::path::{MoveAction, try_move_to};

/// Cells ahead the walk aims at full tilt; a partial tilt aims shorter, one cell at least
const REACH: f32 = 3.0;
/// This near one of the eight directions the walk takes it exactly: no zigzag for a nearly straight push
const MAGNET: f32 = 4.0 * PI / 180.0;
/// The line starts again once the push turns this far off it, or the player is this many cells beside it
const TURN: f32 = 10.0 * PI / 180.0;
const ASTRAY: f32 = 2.0;
/// A push turned this far is asked for at once, not with the next step
const HASTE: f32 = 22.5 * PI / 180.0;
/// A held direction is let go once the stick turns this far
const HOLD: f32 = 20.0 * PI / 180.0;
/// Along a wall the walk takes one of the eight directions, at most this far off the push: square on, it stops
const SLIDE: f32 = 75.0 * PI / 180.0;

/// The shown direction gives way this far past the border to the next
const FACING_SLACK: f32 = 8.0 * PI / 180.0;
/// The way really walked is taken over this long
const TRAIL: Duration = Duration::from_millis(300);
/// It is shown when it is further off the push than the first, until it is nearer than the second
const ELSEWHERE: f32 = 60.0 * PI / 180.0;
const BACK: f32 = 45.0 * PI / 180.0;
/// Walked less than this many cells over `TRAIL` is no way
const TRAIL_MIN: f32 = 0.2;

/// An angle between -PI and PI
fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

fn apart(a: f32, b: f32) -> f32 {
    wrap(a - b).abs()
}

fn heading(angle: f32) -> (f32, f32) {
    (-angle.sin(), angle.cos())
}

/// The nearest of the eight directions
fn eighth(angle: f32) -> i32 {
    ((angle / FRAC_PI_4).round() as i32).rem_euclid(8)
}

/// The stick from straight up, to the right; `y` is down, as it reports it
fn stick_angle(stick: (f32, f32)) -> f32 {
    stick.0.atan2(-stick.1)
}

fn magnet(angle: f32) -> f32 {
    let straight = eighth(angle) as f32 * FRAC_PI_4;
    if apart(angle, straight) <= MAGNET {
        straight
    } else {
        angle
    }
}

/// The walk while the stick is held
pub(super) struct WalkLine {
    /// The way over the map the stick asks for
    push: f32,
    /// The stick's own angle a camera jump found: `push` stays until it turns
    held: Option<f32>,
    from: (f32, f32),
    along: f32,
    /// The last request: when, and `push` then
    sent: Option<(Instant, f32)>,
}

impl WalkLine {
    pub(super) fn new(cell: (u16, u16), stick: (f32, f32), yaw: f32) -> Self {
        let push = yaw - stick_angle(stick);
        Self {
            push,
            held: None,
            from: (f32::from(cell.0), f32::from(cell.1)),
            along: magnet(push),
            sent: None,
        }
    }

    pub(super) fn push(&self) -> f32 {
        self.push
    }

    /// The camera is about to jump: the walk goes on the way it goes, not where the stick points then
    pub(super) fn hold(&mut self, stick: (f32, f32)) {
        self.held = Some(stick_angle(stick));
    }

    /// The same way on, from where a warp put the player
    pub(super) fn on_from(self, cell: (u16, u16)) -> Self {
        Self {
            from: (f32::from(cell.0), f32::from(cell.1)),
            along: magnet(self.push),
            sent: None,
            ..self
        }
    }

    /// The stick and the camera as they are now, the player on `cell`
    pub(super) fn steer(&mut self, cell: (u16, u16), stick: (f32, f32), yaw: f32) {
        let angle = stick_angle(stick);
        if self.held.is_some_and(|held| apart(held, angle) > HOLD) {
            self.held = None;
        }
        if self.held.is_none() {
            self.push = yaw - angle;
        }
        let cell = (f32::from(cell.0), f32::from(cell.1));
        let wanted = magnet(self.push);
        let (dx, dy) = heading(self.along);
        let beside = (cell.0 - self.from.0) * dy - (cell.1 - self.from.1) * dx;
        if apart(wanted, self.along) > TURN || beside.abs() > ASTRAY {
            self.from = cell;
            self.along = wanted;
        }
    }

    /// Whether to ask for the walk now: once a `step`, or when the push turned. Counts as asked
    pub(super) fn due(&mut self, now: Instant, step: Duration) -> bool {
        let due = self
            .sent
            .is_none_or(|(at, push)| now - at >= step || apart(push, self.push) >= HASTE);
        if due {
            self.sent = Some((now, self.push));
        }
        due
    }

    /// The cell `reach` further along the line than `cell` is
    fn target(&self, cell: (u16, u16), reach: f32) -> (i32, i32) {
        let (dx, dy) = heading(self.along);
        let done = (f32::from(cell.0) - self.from.0) * dx + (f32::from(cell.1) - self.from.1) * dy;
        (
            (self.from.0 + dx * (done + reach)).round() as i32,
            (self.from.1 + dy * (done + reach)).round() as i32,
        )
    }

    /// Where to walk from `cell` with the stick tilted by `tilt` (0 to 1): along the line as far as it goes, else
    /// along the wall in the way, never around it. `None` where the way is shut
    pub(super) fn step(&self, gat: &GatFile, cell: (u16, u16), tilt: f32) -> Option<MoveAction> {
        let reach = (REACH * tilt.min(1.0)).max(1.0);
        let shorter =
            || std::iter::once(reach).chain([2.0, 1.0].into_iter().filter(move |&r| r < reach));
        let walk = |(x, y): (i32, i32), reach: f32| {
            try_move_to(gat, cell.0, cell.1, x, y)
                .filter(|step| step.path.len() <= reach.ceil() as usize + 2)
        };
        if let Some(step) = shorter().find_map(|r| walk(self.target(cell, r), r)) {
            return Some(step);
        }
        let mut walls: Vec<(i32, f32)> = (0..8)
            .map(|n| (n, apart(n as f32 * FRAC_PI_4, self.push)))
            .filter(|&(_, off)| off <= SLIDE)
            .collect();
        walls.sort_by(|a, b| a.1.total_cmp(&b.1));
        walls.into_iter().find_map(|(n, _)| {
            let (dx, dy) = heading(n as f32 * FRAC_PI_4);
            let (dx, dy) = (dx.round() as i32, dy.round() as i32);
            shorter().find_map(|r| {
                let cells = r.round() as i32;
                let to = (
                    i32::from(cell.0) + dx * cells,
                    i32::from(cell.1) + dy * cells,
                );
                walk(to, r)
            })
        })
    }
}

/// The direction the player is drawn in while the stick walks: a line over cells is straight and diagonal steps in
/// turn, and facing each of them the picture flips several times a second. Only drawn: the character's own
/// direction stays the server's
#[derive(Default)]
pub(super) struct SteadyFacing {
    pushed: Option<i32>,
    /// The way really walked, while that is shown: along a wall
    walked: Option<i32>,
    /// Where the player was over the last `TRAIL`
    trail: VecDeque<(Instant, (f32, f32))>,
}

/// The eighth `angle` is in, `last` until it is clearly out of it
fn steady(last: Option<i32>, angle: f32) -> i32 {
    last.filter(|&n| apart(angle, n as f32 * FRAC_PI_4) <= FRAC_PI_8 + FACING_SLACK)
        .unwrap_or_else(|| eighth(angle))
}

impl SteadyFacing {
    /// The direction to draw for a push of `push`, the player `at` (cells). `view`: the camera's yaw and the direction
    /// sprites are seen from, where the character is seen from behind: the picture goes by the stick on the screen
    /// then, so that forward always shows the back
    pub(super) fn frame(
        &mut self,
        now: Instant,
        at: (f32, f32),
        push: f32,
        view: Option<(f32, u8)>,
    ) -> u8 {
        let (yaw, seen_from) = view.map_or((0.0, 0), |(yaw, sector)| (yaw, i32::from(sector)));
        let pushed = steady(self.pushed, push - yaw);
        if self.pushed.replace(pushed) != Some(pushed) && self.walked.is_none() {
            // the way walked before the push turned says nothing about a wall
            self.trail.clear();
        }
        self.trail.push_back((now, at));
        while self.trail.get(1).is_some_and(|&(t, _)| now - t >= TRAIL) {
            self.trail.pop_front();
        }
        let limit = if self.walked.is_some() {
            BACK
        } else {
            ELSEWHERE
        };
        let way = self.trail.front().and_then(|&(t, from)| {
            let (dx, dy) = (at.0 - from.0, at.1 - from.1);
            (now - t >= TRAIL && dx.hypot(dy) >= TRAIL_MIN).then(|| (-dx).atan2(dy))
        });
        self.walked = way
            .filter(|&way| apart(way, push) > limit)
            .map(|way| steady(self.walked, way));
        self.walked.unwrap_or(seen_from + pushed).rem_euclid(8) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: Duration = Duration::from_millis(150);
    const FRAME: Duration = Duration::from_micros(16_667);
    const MIDDLE: (u16, u16) = (100, 100);

    /// 200x200 cells, flat, `wall` where it says so
    fn map(wall: impl Fn(i32, i32) -> bool) -> GatFile {
        let mut data = b"GRAT\x01\x02".to_vec();
        data.extend(200i32.to_le_bytes());
        data.extend(200i32.to_le_bytes());
        for y in 0..200 {
            for x in 0..200 {
                data.extend([0u8; 16]);
                data.extend(i32::from(wall(x, y)).to_le_bytes());
            }
        }
        GatFile::parse(&data).unwrap()
    }

    /// The stick `degrees` to the right of straight up, all the way
    fn push(degrees: f32) -> (f32, f32) {
        let a = degrees.to_radians();
        (a.sin(), -a.cos())
    }

    /// A player walked by the stick as the server walks one: a new target counts from the next cell on
    struct Walker {
        gat: GatFile,
        now: Instant,
        cell: (u16, u16),
        path: VecDeque<(u16, u16, Duration)>,
        into: Duration,
        asked: Option<(u16, u16)>,
        line: Option<WalkLine>,
        facing: SteadyFacing,
        requests: usize,
        steps: usize,
        /// Each direction shown, once
        shown: Vec<u8>,
    }

    impl Walker {
        fn on(gat: GatFile) -> Self {
            Self {
                gat,
                now: Instant::now(),
                cell: MIDDLE,
                path: VecDeque::new(),
                into: Duration::ZERO,
                asked: None,
                line: None,
                facing: SteadyFacing::default(),
                requests: 0,
                steps: 0,
                shown: Vec::new(),
            }
        }

        fn at(&self) -> (f32, f32) {
            let (x, y) = (f32::from(self.cell.0), f32::from(self.cell.1));
            self.path.front().map_or((x, y), |&(nx, ny, takes)| {
                let part = self.into.as_secs_f32() / takes.as_secs_f32();
                (
                    x + (f32::from(nx) - x) * part,
                    y + (f32::from(ny) - y) * part,
                )
            })
        }

        fn replan(&mut self) {
            let Some((x, y)) = self.asked.take() else {
                return;
            };
            let to = try_move_to(&self.gat, self.cell.0, self.cell.1, x.into(), y.into());
            self.path = to.map_or_else(VecDeque::new, |to| {
                let takes = |diagonal| if diagonal { STEP * 14 / 10 } else { STEP };
                let node = |n: &nostalre_game::path::PathNode| (n.x, n.y, takes(n.is_diagonal));
                to.path.iter().map(node).collect()
            });
        }

        fn frame(&mut self, stick: (f32, f32), yaw: f32, view: Option<(f32, u8)>) {
            self.now += FRAME;
            let at = self.at();
            let cell = (at.0.round() as u16, at.1.round() as u16);
            let line = self
                .line
                .get_or_insert_with(|| WalkLine::new(cell, stick, yaw));
            line.steer(cell, stick, yaw);
            if line.due(self.now, STEP) {
                self.requests += 1;
                if let Some(to) = line.step(&self.gat, cell, stick.0.hypot(stick.1)) {
                    self.asked = Some((to.dest_x, to.dest_y));
                }
            }
            let shown = self.facing.frame(self.now, at, line.push(), view);
            if self.shown.last() != Some(&shown) {
                self.shown.push(shown);
            }
            if self.path.is_empty() {
                self.replan();
                return;
            }
            self.into += FRAME;
            if let Some(&(x, y, takes)) = self.path.front()
                && self.into >= takes
            {
                self.into -= takes;
                self.cell = (x, y);
                self.steps += 1;
                self.path.pop_front();
                self.replan();
                if self.path.is_empty() {
                    self.into = Duration::ZERO;
                }
            }
        }

        fn walk(&mut self, stick: (f32, f32), yaw: f32, steps: usize) {
            let last = self.steps + steps;
            for _ in 0..steps * 20 {
                if self.steps < last {
                    self.frame(stick, yaw, None);
                }
            }
        }

        /// The way gone from the middle, as the stick's angle: right of straight up
        fn went(&self) -> f32 {
            let (dx, dy) = (
                f32::from(self.cell.0) - f32::from(MIDDLE.0),
                f32::from(self.cell.1) - f32::from(MIDDLE.1),
            );
            dx.atan2(dy).to_degrees()
        }
    }

    #[test]
    fn the_walk_goes_where_the_stick_points() {
        for degrees in [
            5.0, 10.0, 15.0, 22.5, 30.0, 75.0, 100.0, 170.0, -5.0, -60.0, -130.0,
        ] {
            let mut walker = Walker::on(map(|_, _| false));
            walker.walk(push(degrees), 0.0, 60);
            assert_eq!(walker.steps, 60);
            let went = walker.went();
            assert!((went - degrees).abs() < 3.0, "{degrees} went {went}");
        }
    }

    #[test]
    fn the_eight_directions_are_exact_and_so_is_a_push_beside_one() {
        for n in 0..8 {
            let degrees = n as f32 * 45.0;
            let line = WalkLine::new(MIDDLE, push(degrees), 0.0);
            let far = |v: f32| (v * REACH).round() as i32;
            let (dx, dy) = heading(-degrees.to_radians());
            assert_eq!(line.target(MIDDLE, REACH), (100 + far(dx), 100 + far(dy)));
        }
        for degrees in [-3.0, 3.0] {
            let mut walker = Walker::on(map(|_, _| false));
            walker.walk(push(degrees), 0.0, 30);
            assert_eq!(walker.cell, (100, 130));
        }
    }

    #[test]
    fn walk_aims_up_the_screen_at_full_tilt() {
        let gat = map(|_, _| false);
        let to = |stick: (f32, f32), yaw| {
            let line = WalkLine::new(MIDDLE, stick, yaw);
            let step = line.step(&gat, MIDDLE, stick.0.hypot(stick.1)).unwrap();
            (step.dest_x, step.dest_y)
        };
        assert_eq!(to((0.0, -1.0), 0.0), (100, 103));
        assert_eq!(to((1.0, 0.0), 0.0), (103, 100));
        assert_eq!(to((0.0, -0.5), 0.0), (100, 102));
        // the lightest push still walks, and the camera turns the way
        assert_eq!(to((0.0, -0.11), 0.0), (100, 101));
        assert_eq!(to((0.0, -1.0), 90f32.to_radians()), (97, 100));
    }

    #[test]
    fn the_character_does_not_flicker_between_steps() {
        for degrees in [5.0, 15.0, 22.5, 30.0, 67.5, 75.0, 170.0] {
            let mut walker = Walker::on(map(|_, _| false));
            walker.walk(push(degrees), 0.0, 60);
            assert_eq!(walker.shown.len(), 1, "{degrees}: {:?}", walker.shown);
        }
        // a hand that trembles over the border between two directions
        let mut walker = Walker::on(map(|_, _| false));
        for i in 0..600 {
            let tremble = if i / 5 % 2 == 0 { 20.0 } else { 25.0 };
            walker.frame(push(tremble), 0.0, None);
        }
        assert_eq!(walker.shown.len(), 1);
    }

    #[test]
    fn turning_round_shows_at_once() {
        let mut walker = Walker::on(map(|_, _| false));
        walker.walk(push(0.0), 0.0, 5);
        walker.frame(push(180.0), 0.0, None);
        assert_eq!(walker.shown, [0, 4]);
        walker.walk(push(180.0), 0.0, 5);
        assert_eq!(walker.shown, [0, 4], "the way back is not a wall's");
    }

    #[test]
    fn seen_from_behind_forward_always_shows_the_back() {
        // the picture is the direction less the camera's: 0 between them is the back
        for degrees in (0..360).step_by(5) {
            let yaw = (degrees as f32).to_radians();
            let mut camera = nostalre_renderer::Camera::default();
            camera.yaw = yaw;
            let sector = camera.direction_index();
            let mut walker = Walker::on(map(|_, _| false));
            for _ in 0..120 {
                walker.frame(push(0.0), yaw, Some((yaw, sector)));
            }
            assert_eq!(walker.shown, [sector], "yaw {degrees}");
            // right of the back is one eighth less, as the directions turn
            let mut right = SteadyFacing::default();
            let shown = right.frame(walker.now, (0.0, 0.0), yaw - PI / 2.0, Some((yaw, sector)));
            assert_eq!(shown, (sector + 6) % 8);
        }
    }

    #[test]
    fn a_turning_camera_asks_again_but_not_every_frame() {
        let mut line = WalkLine::new(MIDDLE, push(0.0), 0.0);
        let now = Instant::now();
        assert!(line.due(now, STEP));
        assert!(!line.due(now + FRAME, STEP));
        line.steer(MIDDLE, push(0.0), 25f32.to_radians());
        assert!(line.due(now + FRAME * 2, STEP));
        assert!(!line.due(now + FRAME * 3, STEP));
        assert_eq!(line.target(MIDDLE, REACH), (99, 103));

        let mut walker = Walker::on(map(|_, _| false));
        for i in 0..120 {
            walker.frame(push(0.0), i as f32 * 0.02, None);
        }
        assert!(walker.requests <= 16, "{} in 2 s", walker.requests);
    }

    #[test]
    fn a_camera_jump_keeps_the_way_until_the_stick_turns() {
        let mut line = WalkLine::new(MIDDLE, push(10.0), 0.0);
        let before = line.push();
        line.hold(push(10.0));
        line.steer(MIDDLE, push(10.0), 2.0);
        line.steer(MIDDLE, push(28.0), 2.0);
        assert_eq!(line.push(), before);
        line.steer(MIDDLE, push(31.0), 2.0);
        assert!(apart(line.push(), 2.0 - 31f32.to_radians()) < 1e-5);
        // and it stays with the stick from there
        line.steer(MIDDLE, push(10.0), 2.0);
        assert!(apart(line.push(), 2.0 - 10f32.to_radians()) < 1e-5);
    }

    #[test]
    fn a_wall_ahead_is_reached_and_a_slant_push_goes_along_it() {
        let wall = |_: i32, y: i32| y >= 103;
        let mut walker = Walker::on(map(wall));
        for _ in 0..300 {
            walker.frame(push(0.0), 0.0, None);
        }
        assert_eq!(walker.cell, (100, 102), "square on it stops there");

        for degrees in [20.0, 45.0, 70.0] {
            let mut walker = Walker::on(map(wall));
            for _ in 0..300 {
                walker.frame(push(degrees), 0.0, None);
            }
            assert!(walker.cell.0 > 120, "{degrees}: {:?}", walker.cell);
            assert_eq!(walker.cell.1, 102);
        }
    }

    #[test]
    fn along_a_wall_the_real_way_shows() {
        let mut walker = Walker::on(map(|_, y| y >= 103));
        for _ in 0..300 {
            walker.frame(push(20.0), 0.0, None);
        }
        assert_eq!(walker.shown, [0, 6], "up, then along the wall to the east");
    }

    #[test]
    fn a_building_is_not_walked_around_but_a_post_is() {
        let building = |x: i32, y: i32| (90..=110).contains(&x) && (102..=110).contains(&y);
        let mut walker = Walker::on(map(building));
        for _ in 0..600 {
            walker.frame(push(0.0), 0.0, None);
        }
        assert_eq!(walker.cell, (100, 101));

        let mut walker = Walker::on(map(|x, y| (x, y) == (100, 103)));
        for _ in 0..300 {
            walker.frame(push(0.0), 0.0, None);
        }
        assert!(walker.cell.1 > 115 && walker.cell.0.abs_diff(100) <= 2);
    }
}
