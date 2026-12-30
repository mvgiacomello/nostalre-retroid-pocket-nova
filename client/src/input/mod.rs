pub(crate) mod auto_fight;
mod follow;
pub(crate) mod gamepad;
mod look;
mod pad_cursor;
mod pad_target;
pub(crate) mod soft_keyboard;
pub(crate) mod touch;
mod walk_line;
mod window_events;

use nostalre_formats::gat::GatFile;
use nostalre_formats::map_coordinates::MapCoordinates;
use nostalre_renderer::Camera;

/// A key, button or finger going down, or the wheel turning: what starts an action. While the loading screen is up
/// these are dropped and the releases still go through, so nothing held stays held.
pub(crate) fn is_press(event: &winit::event::WindowEvent) -> bool {
    use winit::event::{ElementState, TouchPhase, WindowEvent};
    match event {
        WindowEvent::KeyboardInput { event, .. } => event.state == ElementState::Pressed,
        WindowEvent::MouseInput { state, .. } => *state == ElementState::Pressed,
        WindowEvent::MouseWheel { .. } => true,
        WindowEvent::Touch(touch) => touch.phase == TouchPhase::Started,
        _ => false,
    }
}

/// The cursor before anything moved it: far off the screen, over nothing
const NOWHERE: (f64, f64) = (-1e6, -1e6);

/// What the controller is doing this frame, for whether the cursor stays ([`InputState::cursor_rests`])
#[derive(Debug, Clone, Copy, Default)]
pub struct PadUse {
    /// A button, a stick or a trigger was used since the last frame
    pub used: bool,
    /// The right stick moves the cursor, or a mouse button or a finger is down: it stays
    pub holds: bool,
    pub walks: bool,
    /// The menu is open, which reads the buttons and shows its own pick
    pub menu: bool,
    /// Another window is open that the D-pad walks the cursor over
    pub window: bool,
    /// The world map is open: the D-pad starts from the player's map
    pub map: bool,
    /// The D-pad was pressed in a window that marks its own pick
    pub picks: bool,
    /// Such a window is up, whatever was pressed
    pub keys: bool,
    /// The player has the cursor on, or something needs it (`pad_cursor`)
    pub kept: bool,
    /// It was switched off
    pub leaves: bool,
}

pub struct InputState {
    pub right_mouse_down: bool,
    pub right_dragged: bool,
    pub right_press_entity: Option<u32>,
    /// Attackable entity (incl. monsters) under the cursor at right-press, for
    /// Alt+right-click companion attack orders.
    pub right_press_target: Option<u32>,
    pub left_mouse_down: bool,
    /// When and where the last right-press landed, for the world's own
    /// double-click detection (UI widgets have their own on `Response`).
    pub last_right_press: Option<(std::time::Instant, (f64, f64))>,
    pub last_mouse_pos: Option<(f64, f64)>,
    pub mouse_position: (f64, f64),
    /// The controller moved the cursor last, not a mouse or a finger
    pub cursor_by_pad: bool,
    /// The controller was used since a mouse or a finger moved the cursor
    pad_since: bool,
    /// The last frame's
    pad_before: PadUse,
    pub walk_packet_cooldown: f32,
    pub walk_server_acked: bool,
    pub alt_pressed: bool,
    pub shift_pressed: bool,
    pub ctrl_pressed: bool,
    pub ui_hovered: bool,
    pub ui_dragging: bool,
}

impl InputState {
    pub fn new() -> Self {
        Self {
            right_mouse_down: false,
            right_dragged: false,
            right_press_entity: None,
            right_press_target: None,
            left_mouse_down: false,
            last_right_press: None,
            last_mouse_pos: None,
            mouse_position: NOWHERE,
            cursor_by_pad: false,
            pad_since: false,
            pad_before: PadUse::default(),
            walk_packet_cooldown: 0.0,
            walk_server_acked: true,
            alt_pressed: false,
            shift_pressed: false,
            ctrl_pressed: false,
            ui_hovered: false,
            ui_dragging: false,
        }
    }

    /// Where the cursor is; none until a mouse, a finger or a stick moved it: with a controller that may be never,
    /// and it is not drawn in the corner then
    pub fn cursor(&self) -> Option<(f64, f64)> {
        (self.mouse_position != NOWHERE).then_some(self.mouse_position)
    }

    /// A mouse, a finger or (`cursor_by_pad`, set after) the controller moved the cursor
    pub fn move_cursor(&mut self, to: (f64, f64)) {
        self.mouse_position = to;
        (self.cursor_by_pad, self.pad_since) = (false, false);
    }

    /// Once per frame: puts the cursor away when the controller has no use for it, and says so. One a mouse or a
    /// finger left goes as soon as the controller is used; the controller's own once the player walks on, the
    /// window it was for closes, or one comes that shows its pick itself; one that is `kept` only for the latter
    pub fn cursor_rests(&mut self, pad: PadUse) -> bool {
        let before = std::mem::replace(&mut self.pad_before, pad);
        self.pad_since |= pad.used;
        if pad.holds {
            // a click acts as it goes down: what it closed or opened counts once the button is up
            self.pad_before.window |= before.window;
            self.pad_before.map &= before.map;
            return false;
        }
        if self.cursor().is_none() {
            return false;
        }
        let rests = if pad.kept {
            // the caller brings it back after them
            pad.menu || pad.keys || pad.map != before.map
        } else if self.cursor_by_pad {
            let opened_map = pad.map && !before.map;
            let left_window = before.window && !pad.window;
            pad.leaves
                || pad.menu
                || pad.picks
                || opened_map
                || left_window
                || (pad.walks && !pad.window)
        } else {
            self.pad_since
        };
        if rests {
            self.mouse_position = NOWHERE;
        }
        rests
    }

    /// Where a stick takes the cursor from: the middle of the `w` by `h` screen, the player, the first time
    pub fn cursor_or_centre(&self, w: f32, h: f32) -> (f32, f32) {
        self.cursor()
            .map_or((w / 2.0, h / 2.0), |(x, y)| (x as f32, y as f32))
    }
}

pub fn position_camera_at(
    camera: &mut Camera,
    gat: Option<&GatFile>,
    coords: &MapCoordinates,
    cell_x: f32,
    cell_y: f32,
) {
    let (wx, _, wz) = coords.cell_to_world(cell_x + 0.5, cell_y + 0.5);
    let wy = gat.map_or(0.0, |gat| gat.get_height(cell_x + 0.5, cell_y + 0.5));
    camera.set_target(wx, wy, wz);
}

/// `seen_through`: whether the ground at a point is not drawn, being in front of the player
/// (`Renderer::is_seen_through`)
pub fn hovered_cell(
    mouse_pos: (f64, f64),
    camera: &Camera,
    surface_w: f32,
    surface_h: f32,
    coords: &MapCoordinates,
    gat: Option<&GatFile>,
    seen_through: impl Fn(Option<glam::Vec3>, glam::Vec3) -> bool,
) -> Option<(i32, i32)> {
    let (mx, my) = mouse_pos;
    let (origin, dir) = camera.screen_to_ray(mx as f32, my as f32, surface_w, surface_h);

    match gat {
        Some(gat) => march_terrain(origin, dir, camera.far, coords, gat, seen_through),
        None => flat_ground_cell(origin, dir, coords),
    }
}

fn flat_ground_cell(
    origin: glam::Vec3,
    dir: glam::Vec3,
    coords: &MapCoordinates,
) -> Option<(i32, i32)> {
    if dir.y.abs() < 1e-6 {
        return None;
    }
    let t = -origin.y / dir.y;
    if t < 0.0 {
        return None;
    }
    let hit = origin + dir * t;
    let (cx, cy) = coords.world_to_cell(hit.x, hit.z);
    coords.is_valid_cell(cx, cy).then_some((cx, cy))
}

/// Walks the GAT grid cell by cell from the camera outwards and returns the first
/// cell whose surface the ray meets — either by crossing its top quad or by
/// entering it already underneath, which is what a cliff face is. Cells seen through are passed.
fn march_terrain(
    origin: glam::Vec3,
    dir: glam::Vec3,
    far: f32,
    coords: &MapCoordinates,
    gat: &GatFile,
    seen_through: impl Fn(Option<glam::Vec3>, glam::Vec3) -> bool,
) -> Option<(i32, i32)> {
    let (ox, oy) = coords.world_to_cell_f(origin.x, origin.z);
    let (dx, dy) = coords.world_to_cell_f(dir.x, dir.z);
    let (mut t, t_end) = clip_to_grid(
        (ox, oy),
        (dx, dy),
        (gat.width as f32, gat.height as f32),
        far,
    )?;

    let mut cx = ((ox + dx * t).floor() as i32).clamp(0, gat.width - 1);
    let mut cy = ((oy + dy * t).floor() as i32).clamp(0, gat.height - 1);

    let mut next_x = boundary_t(t, ox + dx * t, dx, cx);
    let mut next_y = boundary_t(t, oy + dy * t, dy, cy);
    let step_t_x = if dx == 0.0 {
        f32::INFINITY
    } else {
        1.0 / dx.abs()
    };
    let step_t_y = if dy == 0.0 {
        f32::INFINITY
    } else {
        1.0 / dy.abs()
    };

    let under = |t: f32, cx: i32, cy: i32| {
        let fx = (ox + dx * t - cx as f32).clamp(0.0, 1.0);
        let fy = (oy + dy * t - cy as f32).clamp(0.0, 1.0);
        let cell = &gat.cells[(cy * gat.width + cx) as usize];
        origin.y + dir.y * t >= cell.interpolate_height(fx, fy)
    };

    let mut before = None;
    for _ in 0..(gat.width + gat.height + 2) {
        let cell_end = next_x.min(next_y).min(t_end);
        let by_side = under(t, cx, cy);
        let here = origin + dir * ((t + cell_end) / 2.0);
        if (by_side || under(cell_end, cx, cy)) && !seen_through(before.filter(|_| by_side), here) {
            return Some((cx, cy));
        }
        before = Some(here);
        if cell_end >= t_end {
            return None;
        }
        if next_x < next_y {
            cx += if dx > 0.0 { 1 } else { -1 };
            t = next_x;
            next_x += step_t_x;
        } else {
            cy += if dy > 0.0 { 1 } else { -1 };
            t = next_y;
            next_y += step_t_y;
        }
        if cx < 0 || cy < 0 || cx >= gat.width || cy >= gat.height {
            return None;
        }
    }
    None
}

fn boundary_t(t: f32, pos: f32, d: f32, cell: i32) -> f32 {
    if d > 0.0 {
        t + ((cell + 1) as f32 - pos) / d
    } else if d < 0.0 {
        t + (cell as f32 - pos) / d
    } else {
        f32::INFINITY
    }
}

/// The `[enter, exit]` span over which the ray is inside the grid, clamped to the
/// camera's far plane. `None` when the ray never crosses the grid ahead of it.
fn clip_to_grid(
    origin: (f32, f32),
    dir: (f32, f32),
    size: (f32, f32),
    far: f32,
) -> Option<(f32, f32)> {
    let mut enter = 0.0f32;
    let mut exit = far;
    for (o, d, max) in [(origin.0, dir.0, size.0), (origin.1, dir.1, size.1)] {
        if d.abs() < 1e-9 {
            if o < 0.0 || o > max {
                return None;
            }
            continue;
        }
        let (a, b) = ((-o) / d, (max - o) / d);
        enter = enter.max(a.min(b));
        exit = exit.min(a.max(b));
    }
    (enter <= exit).then_some((enter, exit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostalre_formats::gat::GatCell;

    #[test]
    fn the_cursor_is_nowhere_until_something_moves_it() {
        let mut input = InputState::new();
        assert_eq!(input.cursor(), None);
        assert_eq!(input.cursor_or_centre(853.0, 640.0), (426.5, 320.0));
        // the corner itself is a place like any other
        input.mouse_position = (0.0, 0.0);
        assert_eq!(input.cursor(), Some((0.0, 0.0)));
        assert_eq!(input.cursor_or_centre(853.0, 640.0), (0.0, 0.0));
    }

    /// A finger's place, or the mouse's, is not pointed at while the controller plays; the next move brings it back
    #[test]
    fn the_controller_puts_away_the_cursor_a_finger_left() {
        let idle = PadUse::default();
        let used = PadUse { used: true, ..idle };
        let mut input = InputState::new();
        input.move_cursor((400.0, 600.0));
        assert!(!input.cursor_rests(idle), "nobody took over");
        // a finger still down keeps it, and it goes once that lifts
        assert!(!input.cursor_rests(PadUse {
            holds: true,
            ..used
        }));
        assert!(input.cursor_rests(idle));
        assert_eq!(input.cursor(), None);
        assert_eq!(input.cursor_or_centre(853.0, 640.0), (426.5, 320.0));
        input.move_cursor((10.0, 20.0));
        assert!(!input.cursor_rests(idle));
        assert_eq!(input.cursor(), Some((10.0, 20.0)));
    }

    /// The right stick's cursor, and the D-pad's in a window, stay to be clicked with, and go when they are done with
    #[test]
    fn the_controllers_own_cursor_stays_while_it_is_of_use() {
        let used = PadUse {
            used: true,
            ..PadUse::default()
        };
        let window = PadUse {
            window: true,
            ..used
        };
        let rests = |frames: &[PadUse]| {
            let mut input = InputState::new();
            input.move_cursor((400.0, 300.0));
            input.cursor_by_pad = true;
            frames.iter().map(|&f| input.cursor_rests(f)).last()
        };
        let walks = PadUse {
            walks: true,
            ..used
        };
        assert_eq!(rests(&[used, used]), Some(false));
        assert_eq!(rests(&[walks]), Some(true));
        assert_eq!(rests(&[window, window]), Some(false));
        assert_eq!(rests(&[window, used]), Some(true), "its window closed");
        assert_eq!(rests(&[PadUse { menu: true, ..used }]), Some(true));
        assert_eq!(
            rests(&[PadUse {
                picks: true,
                ..used
            }]),
            Some(true)
        );
        // the click that closes it is still held on the next frames
        let click = PadUse {
            holds: true,
            ..used
        };
        assert_eq!(rests(&[window, click, click, used]), Some(true));
        assert_eq!(rests(&[window, click, window]), Some(false));
        let map = PadUse {
            map: true,
            ..window
        };
        assert_eq!(rests(&[window, map]), Some(true), "it starts from the map");
        let opens = PadUse { holds: true, ..map };
        assert_eq!(rests(&[window, opens, map]), Some(true));
        let mut input = InputState::new();
        assert!(!input.cursor_rests(map));
        input.move_cursor((400.0, 300.0));
        input.cursor_by_pad = true;
        assert!(!input.cursor_rests(map), "the D-pad's place on the map");
    }

    /// M1's cursor goes only for what drives itself, and is back after it; switched off it waits for a held button
    #[test]
    fn a_kept_cursor_survives_walking_and_a_closing_window() {
        let kept = PadUse {
            used: true,
            kept: true,
            ..PadUse::default()
        };
        let mut input = InputState::new();
        input.move_cursor((400.0, 300.0));
        input.cursor_by_pad = true;
        let window = PadUse {
            window: true,
            ..kept
        };
        let walks = PadUse {
            walks: true,
            picks: false,
            ..kept
        };
        for frame in [window, kept, walks] {
            assert!(!input.cursor_rests(frame), "{frame:?}");
        }
        for frame in [PadUse { menu: true, ..kept }, PadUse { keys: true, ..kept }] {
            assert!(input.cursor_rests(frame), "{frame:?}");
            input.move_cursor((400.0, 300.0));
            input.cursor_by_pad = true;
        }

        let off = PadUse {
            leaves: true,
            ..PadUse::default()
        };
        assert!(!input.cursor_rests(PadUse { holds: true, ..off }));
        assert!(input.cursor_rests(off));
        assert_eq!(input.cursor(), None);
    }

    const GAT_DIM: i32 = 24;
    const SCREEN: (f32, f32) = (800.0, 600.0);

    fn map(height_of: impl Fn(i32) -> f32) -> (GatFile, MapCoordinates) {
        let cells = (0..GAT_DIM * GAT_DIM)
            .map(|i| {
                let h = height_of(i / GAT_DIM);
                GatCell {
                    height_sw: h,
                    height_se: h,
                    height_nw: h,
                    height_ne: h,
                    cell_flags: 0,
                }
            })
            .collect();
        (
            GatFile {
                version: (1, 2),
                width: GAT_DIM,
                height: GAT_DIM,
                cells,
            },
            MapCoordinates::new(10.0, GAT_DIM, GAT_DIM, GAT_DIM / 2, GAT_DIM / 2),
        )
    }

    fn camera_over(coords: &MapCoordinates, gat: &GatFile, cell_x: f32, cell_y: f32) -> Camera {
        let mut camera = Camera::default();
        let (wx, _, wz) = coords.cell_to_world(cell_x, cell_y);
        camera.target = glam::Vec3::new(wx, gat.get_height(cell_x, cell_y), wz);
        camera.aspect = SCREEN.0 / SCREEN.1;
        camera
    }

    fn pick_at_surface(
        camera: &Camera,
        coords: &MapCoordinates,
        gat: &GatFile,
        cell_x: f32,
        cell_y: f32,
    ) -> Option<(i32, i32)> {
        let (wx, _, wz) = coords.cell_to_world(cell_x, cell_y);
        let wy = gat.get_height(cell_x, cell_y);
        let (sx, sy) = camera.world_to_screen(wx, wy, wz, SCREEN.0, SCREEN.1)?;
        hovered_cell(
            (sx as f64, sy as f64),
            camera,
            SCREEN.0,
            SCREEN.1,
            coords,
            Some(gat),
            |_, _| false,
        )
    }

    #[test]
    fn each_stair_tread_picks_the_cell_under_the_cursor() {
        let (gat, coords) = map(|cy| -5.0 * (cy - 6).clamp(0, 8) as f32);
        let camera = camera_over(&coords, &gat, 12.5, 4.5);

        for cy in 3..14 {
            assert_eq!(
                pick_at_surface(&camera, &coords, &gat, 12.5, cy as f32 + 0.5),
                Some((12, cy)),
                "tread {cy}"
            );
        }
    }

    #[test]
    fn a_cliff_face_captures_the_pointer_instead_of_the_floor_it_hides() {
        let (gat, coords) = map(|cy| if (10..14).contains(&cy) { -60.0 } else { 0.0 });
        let camera = camera_over(&coords, &gat, 12.5, 4.5);

        assert_eq!(
            pick_at_surface(&camera, &coords, &gat, 12.5, 15.5),
            Some((12, 10))
        );
    }

    #[test]
    fn a_tap_passes_the_black_that_is_not_drawn() {
        // from the front the eye looks at the side of what is 60 high, from close by into its top
        let (gat, coords) = map(|cy| if (10..14).contains(&cy) { -60.0 } else { 0.0 });
        let camera = camera_over(&coords, &gat, 12.5, 4.5);
        let (wx, _, wz) = coords.cell_to_world(12.5, 15.5);
        let (sx, sy) = camera
            .world_to_screen(wx, 0.0, wz, SCREEN.0, SCREEN.1)
            .unwrap();
        let pick = |seen_through: &dyn Fn(Option<glam::Vec3>, glam::Vec3) -> bool| {
            let at = (sx.into(), sy.into());
            hovered_cell(
                at,
                &camera,
                SCREEN.0,
                SCREEN.1,
                &coords,
                Some(&gat),
                seen_through,
            )
        };
        let black = |z: f32| (50.0..70.0).contains(&z);
        assert_eq!(pick(&|_, at| black(at.z)), Some((12, 15)));
        // it is told where the look came in from, and only for a side
        let from = std::cell::RefCell::new(Vec::new());
        pick(&|side, at| {
            from.borrow_mut().push(side.map(|side| (side.z, at.z)));
            true
        });
        let first = from.borrow()[0].expect("in by the side");
        assert!(first.0 < 50.0 && first.1 > 50.0, "{first:?}");
    }
}

pub use nostalre_renderer::sprite_projection::cell_world_pos;
pub use nostalre_renderer::sprite_projection::entity_ground_gradient;
pub use nostalre_renderer::sprite_projection::project_entity_screen as entity_screen_params;
pub use nostalre_renderer::sprite_projection::project_world_screen;
