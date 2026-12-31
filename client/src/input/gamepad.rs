//! Game controllers, after roBrowser's JoystickUI: left stick walks, right stick turns the camera, A does the obvious
//! thing (`pad_act`), B goes back, X attacks the locked target or else the closest monster, Y picks up the closest
//! item or else talks to the nearest NPC. There is no mouse cursor until M1 or Select+R3 shows one, or something
//! needs it (`pad_cursor`): then the right stick moves it and A/B are the mouse buttons. (In
//! a dialog A goes on and B cancels; in a shop A moves a line across, Start buys). L1, R1 or both held with a face
//! button use a hotbar slot, in one of three sets (Select+L1/R1). The camera is ours (the design canvas,
//! "Camera on controller and touch"): L2/R2 turn it, with Select held they tilt it, Select+Up/Down zooms, R3
//! puts the starting view back. L3 sits down or stands up. Start opens and closes the menu, or is Enter where
//! something waits for one, Select+Start opens the chat line (`start_key`). The D-pad alone is the arrow keys while
//! a window can use them, repeating while held (over a window with no keys of its own they walk the cursor from
//! button to button, `window_arrow`); in the field each direction does what the Controller page puts on
//! it (`PadKeys`), as the back buttons M1 and M2 do: left and right step the target lock (`pad_target`), which B
//! lets go. Select+Left/Right steps it across the players. While the HUD's menu is open, A, B, X, Y, L1 and R1 are its keys (`menu_press`). Select held
//! alone opens the wheel: the right stick picks one of eight entries, letting Select go opens it
//! (`gamepad_wheel`). With auto-fight allowed on the Controller page, Select+X turns it on and off and Select+Y
//! adds the targeted monster's kind to what it hunts (`auto_fight`).
//!
//! Those are the in-game buttons: the Controller page can move them to other physical buttons
//! (`nostalre_game::pad::PadButtons`), the D-pad, the back buttons and the sticks excepted.
//!
//! Buttons arrive as key events carrying the Android keycode; sticks, the D-pad hat and the triggers as
//! DeviceEvent::Motion (vendor/winit). Android only for now.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::{DeviceId, ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, KeyCode, NativeKey, PhysicalKey};
use winit::window::WindowId;

use super::follow::{Follow, Walk};
use super::look::Look;
use super::pad_cursor::{CursorSwitch, StickHold, StickOwner, StickUse};
use super::pad_target::{Quick, QuickPress};
use super::walk_line::{SteadyFacing, WalkLine};
use crate::App;
use crate::game_state::HoverState;
use crate::ui::Windows;
use crate::ui::escape::{escape_would_close, popup_takes_keys, windows_to_walk};
use models::enums::skill_enums::SkillEnum;
use nostalre_game::aim::{
    AimInput, AimTarget, aim_candidate, aim_dir, aim_target, buff_candidate, buff_target,
};
use nostalre_game::app_state::AppState;
use nostalre_game::cursor::PendingSkillTarget;
use nostalre_game::entity::{EntityState, EntityType};
use nostalre_game::entity_collection::TALK_RANGE;
use nostalre_game::hotkey::{PAD_SETS, pad_slot};
use nostalre_game::keybinding::HotkeyAction;
use nostalre_game::pad::{PadAction, PadButton, PadButtons, PadKey, WHEEL_SLOTS, wheel_slot};
use nostalre_game::target_lock::LockKind;
use nostalre_game::targeting::{TargetClass, revives_corpse, skill_target_class};
use nostalre_renderer::camera::CameraControl;
use nostalre_ui::context::UiContext;
use nostalre_ui::frame::WidgetId;
use nostalre_ui::rect::Rect;
use nostalre_ui::spots::{Heading, Spot, next_spot};
use nostalre_ui::state::StateCache;
use nostalre_ui_component::game::hotkey_bar::PadBarView;

/// Stick values within this are rest (roBrowser joyDeadline).
const DEADZONE: f32 = 0.1;
/// Cursor speed at full tilt, logical pixels per second: four times roBrowser's (joySense 25), for a handheld's
/// screen at 150%
const CURSOR_SPEED: f32 = 1000.0;
/// The right stick in the menu at full tilt: rows of text scrolled a second
const SCROLL_ROWS_PER_SEC: f32 = 12.0;
/// A walk request is repeated at least this often while the stick is held (the server walks one cell each
/// `speed` ms, this is its fallback when the speed is unknown).
const WALK_REPEAT_FALLBACK: Duration = Duration::from_millis(150);
/// The stick let go, the walk goes on to its last target: at most this many steps, drawn as it was
const WALK_ENDS: u32 = 4;
/// Standing between two steps this long is still the same walk
const WALK_PAUSE: Duration = Duration::from_millis(200);
/// Search radius, in cells, for A and X (monsters) and A and Y (floor items).
const REACH_CELLS: i32 = 20;
/// The camera at full trigger: degrees turned or tilted a second; a light press goes slower (squared)
const TURN_DEG_PER_SEC: f32 = 120.0;
const TILT_DEG_PER_SEC: f32 = 30.0;
/// Select+Up/Down held: wheel notches a second
const ZOOM_NOTCHES_PER_SEC: f32 = 6.0;
/// A trigger pressed less than this is at rest
const TRIGGER_REST: f32 = 0.05;
/// The camera readout stays this long after the camera stops moving, seconds
const READOUT_LINGER: f32 = 1.0;
/// Select held alone this long opens the wheel; a quicker press with another button stays a chord
const WHEEL_DELAY: Duration = Duration::from_millis(250);
/// A direction of the D-pad held in a window repeats after this long, then each `ARROW_REPEAT`
const ARROW_DELAY: Duration = Duration::from_millis(350);
const ARROW_REPEAT: Duration = Duration::from_millis(80);

/// Android axis ids (MotionEvent.AXIS_*), as vendor/winit reports them.
mod axis {
    pub const X: u32 = 0;
    pub const Y: u32 = 1;
    pub const Z: u32 = 11;
    pub const RZ: u32 = 14;
    pub const HAT_X: u32 = 15;
    pub const HAT_Y: u32 = 16;
    pub const LTRIGGER: u32 = 17;
    pub const RTRIGGER: u32 = 18;
    pub const GAS: u32 = 22;
    pub const BRAKE: u32 = 23;
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Button {
    A,
    B,
    X,
    Y,
    L1,
    R1,
    L2,
    R2,
    L3,
    R3,
    Start,
    Select,
    Up,
    Down,
    Left,
    Right,
    M1,
    M2,
}

impl Button {
    /// The buttons whose job the player picks: always the back ones, the D-pad where nothing takes its arrows
    fn assignable(self) -> Option<PadKey> {
        Some(match self {
            Self::M1 => PadKey::M1,
            Self::M2 => PadKey::M2,
            Self::Up => PadKey::Up,
            Self::Down => PadKey::Down,
            Self::Left => PadKey::Left,
            Self::Right => PadKey::Right,
            _ => return None,
        })
    }

    fn is_dpad(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::Left | Self::Right)
    }
}

/// The back button an Android keycode is. The Retroid's firmware sends BUTTON_C and BUTTON_Z; other handhelds'
/// send BUTTON_1 and BUTTON_2
fn back_button(code: u32) -> Option<Button> {
    match code {
        98 | 188 => Some(Button::M1),
        101 | 189 => Some(Button::M2),
        _ => None,
    }
}

/// KEYCODE_F1 to F12, which some handhelds send for their back buttons
fn is_function_key(code: KeyCode) -> bool {
    use KeyCode as K;
    matches!(
        code,
        K::F1 | K::F2 | K::F3 | K::F4 | K::F5 | K::F6 | K::F7 | K::F8 | K::F9 | K::F10 | K::F11 | K::F12
    )
}

/// The physical button an Android KeyEvent.KEYCODE_BUTTON_* is
fn from_android(code: u32) -> Option<PadButton> {
    Some(match code {
        96 => PadButton::A,
        97 => PadButton::B,
        99 => PadButton::X,
        100 => PadButton::Y,
        102 => PadButton::L1,
        103 => PadButton::R1,
        104 => PadButton::L2,
        105 => PadButton::R2,
        106 => PadButton::L3,
        107 => PadButton::R3,
        108 => PadButton::Start,
        109 => PadButton::Select,
        _ => return None,
    })
}

impl From<PadButton> for Button {
    fn from(button: PadButton) -> Self {
        match button {
            PadButton::A => Self::A,
            PadButton::B => Self::B,
            PadButton::X => Self::X,
            PadButton::Y => Self::Y,
            PadButton::L1 => Self::L1,
            PadButton::R1 => Self::R1,
            PadButton::L2 => Self::L2,
            PadButton::R2 => Self::R2,
            PadButton::L3 => Self::L3,
            PadButton::R3 => Self::R3,
            PadButton::Start => Self::Start,
            PadButton::Select => Self::Select,
        }
    }
}

/// The modifier held with a face button: which hotbar slots the face buttons reach.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Group {
    L1,
    R1,
    L1R1,
}

impl Group {
    /// Its place in a set, as the HUD's row shows the groups
    fn index(self) -> usize {
        match self {
            Group::L1 => 0,
            Group::L1R1 => 1,
            Group::R1 => 2,
        }
    }
}

/// A set's twelve slots, in the order of the HUD: L1's four, L1+R1's, R1's, each Y, X, B, A
fn hotbar_slot(group: Group, face: Button, set: u8) -> Option<usize> {
    let face = match face {
        Button::Y => 0,
        Button::X => 1,
        Button::B => 2,
        Button::A => 3,
        _ => return None,
    };
    Some(pad_slot(set, group.index(), face))
}

/// What Start does in the game
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StartKey {
    /// The line being typed, or the dialog up, takes it
    Enter,
    OpenMenu,
    CloseMenu,
    /// The chat line opens
    Chat,
}

/// `typing`: a text field read the keys last frame. With `select` the chat line, which Start alone was once;
/// dead too, where there is no menu to open and @revive is typed
fn start_key(windows: &Windows, typing: bool, select: bool) -> StartKey {
    if typing || windows.chat_window.is_active() || windows.menu.is_editing_text() {
        return StartKey::Enter;
    }
    if windows.confirm_dialog.state.is_some()
        || windows.npc_dialog.dialog.is_open()
        || windows.npc_shop.shop.is_open()
        || windows.warp_list_window.is_open()
        || windows.item_list_selection_window.is_open()
        || windows.select_package_window.is_open()
        || windows.drop_quantity_dialog.is_some()
        || windows.card_insert_dialog.is_some()
        || windows.guild_expel_dialog.is_some()
        || windows.skill_talkbox_dialog.is_some()
    {
        return StartKey::Enter;
    }
    if windows.system_menu.dead {
        // its "Are you sure?" waits for an answer
        return if windows.system_menu.death_menu_shown() {
            StartKey::Chat
        } else {
            StartKey::Enter
        };
    }
    if select {
        StartKey::Chat
    } else if windows.menu.is_open() || windows.system_menu.open {
        StartKey::CloseMenu
    } else {
        StartKey::OpenMenu
    }
}

/// A button that would act on a game the world map's page covers: the skill bar's, an attack, a job of the back
/// buttons. The D-pad, A, B and Start are the page's
fn acts_unseen(windows: &Windows, button: Button, group: Option<Group>) -> bool {
    windows.hud.is_modern()
        && windows.world_map_window.is_open()
        && match button {
            Button::A | Button::B => group.is_some(),
            Button::Up | Button::Down | Button::Left | Button::Right => false,
            Button::Start | Button::Select => false,
            _ => true,
        }
}

/// The menu, a dialog (`keys`) or a line being typed has the pad's buttons: none acts on the game behind it
fn buttons_taken(windows: &Windows, keys: bool, typing: bool) -> bool {
    windows.menu.is_open() || keys || typing
}

/// Whether a back button's `action` runs now. The cursor's, unlike the others, also while a window's own line is typed
/// in: the D-pad moves in the text then, and nothing else reaches the buttons beside it
fn action_works(action: PadAction, windows: &Windows, keys: bool, typing: bool) -> bool {
    let typing = match action {
        PadAction::ToggleCursor => windows.chat_window.is_active(),
        _ => typing,
    };
    !buttons_taken(windows, keys, typing)
}

/// A stick to walk by, `None` at rest. Off its rest both axes count: one taken for 0 while the other is tilted
/// would turn the walk to it
fn tilted(x: f32, y: f32) -> Option<(f32, f32)> {
    (dead(x) != 0.0 || dead(y) != 0.0).then_some((x, y))
}

fn dead(v: f32) -> f32 {
    if v.abs() <= DEADZONE { 0.0 } else { v }
}

#[derive(Default)]
pub(crate) struct Gamepad {
    /// Which in-game button each physical one is
    buttons: PadButtons,
    /// The in-game button each physical button held went down as: its release lets go of that one, also
    /// when the layout changed in between
    down: HashMap<PadButton, Button>,
    /// The Controller page waits for a button: the next press is its, not the game's
    capturing: bool,
    /// The press it waited for, handed over next frame
    captured: Option<PadButton>,
    /// Pressed for the Controller page and not let go yet: no in-game press until it is (a trigger's axis
    /// keeps reporting)
    swallowed: HashSet<PadButton>,
    /// When Select went down with no other button; `None` once another joins it (a chord) or it is let go
    select_alone: Option<Instant>,
    /// The wheel is open, with the entry the right stick last pointed at
    wheel: Option<Option<usize>>,
    /// The wheel's icons were loaded (the first time Select went down alone)
    wheel_icons: bool,
    /// The wheel was open as this frame began: a button pressed with Select now backs out of it
    wheel_was_open: bool,
    held: HashSet<Button>,
    /// Pressed since the last frame, in order.
    fresh: Vec<Button>,
    released: Vec<Button>,
    axes: [f32; 24],
    /// Each stick's and trigger's value when it last counted as use, 0 at rest
    noted: [f32; 24],
    /// A stick or trigger was moved since the last frame
    moved: bool,
    /// Hotbar set (Select+L1/R1): 0 to `PAD_SETS - 1`.
    set: u8,
    /// Seconds the camera readout still shows
    readout: f32,
    /// How far the camera was when the zoom held now began
    zoom_from: Option<f32>,
    /// R3 was pressed: the starting view, next frame
    reset: bool,
    /// The walk while the left stick is held
    walk: Option<WalkLine>,
    /// The walk that led into a warp, until the map is there
    warped: Option<WalkLine>,
    /// The way it is drawn, a little longer than the stick is held: the push, when it was let go
    walk_drawn: Option<(f32, Option<Instant>)>,
    facing: SteadyFacing,
    /// When the player was last seen walking by it
    walked: Option<Instant>,
    last_frame: Option<Instant>,
    /// The pad drives the cursor from here (logical px), seeded from the mouse position.
    cursor: Option<(f32, f32)>,
    /// Whether the player has a cursor to drive
    pub(super) mouse: CursorSwitch,
    stick_hold: StickHold,
    look: Look,
    follow: Follow,
    /// Where the player was on the last frame, in cells, while something walks them
    walks_from: Option<(f32, f32)>,
    /// When a dialog, a shop, the menu or a typed line last had the buttons: the press that ends a talk must not start it again
    pub(super) keys_at: Option<Instant>,
    /// The part of a row the right stick has scrolled the menu's text by, not handed over yet
    scroll_carry: f32,
    /// Pressed while the menu was open: the menu's keys, so their release is not a click.
    menu_presses: HashSet<Button>,
    /// A hotbar press from the pad may have armed a skill: aim it with the right stick once it waits
    aim_armed: bool,
    /// The waiting skill the pad armed; one armed some other way (a keyboard hotkey) is not aimed
    aim_for: Option<PendingSkillTarget>,
    /// Aim mode's target this frame; `None` when not aiming
    aim: Option<AimTarget>,
    /// The last way the right stick aimed, kept while it rests
    aim_dir: Option<(f32, f32)>,
    /// Reused each frame for the aimable actors
    aim_candidates: Vec<(u32, (f32, f32))>,
    /// The party member (or the player) buffs aimed from the pad go to; kept across casts, cleared on a map change
    buff_lock: Option<u32>,
    /// The waiting skill aims at the lock: until the stick or Y takes the aim
    aim_lock: bool,
    /// The press that armed the waiting skill, while it may still be a quick cast
    quick: Option<QuickPress>,
    /// The D-pad's directions do what the player put on them: no window, menu or typing takes the arrows
    field_dpad: bool,
    /// The direction held in a window, and when it next repeats
    arrow_repeat: Option<(Button, Instant)>,
    /// Keys the client knows no button for, each logged once
    unknown_keys: HashSet<String>,
    /// Select+X: fight on its own (`auto_fight`)
    pub(crate) auto_fight: super::auto_fight::AutoFight,
}

impl Gamepad {
    pub(crate) fn new(buttons: PadButtons) -> Self {
        Self {
            buttons,
            ..Self::default()
        }
    }

    /// The Controller page moved a button: presses from now on go by `buttons`
    pub(crate) fn set_buttons(&mut self, buttons: PadButtons) {
        self.buttons = buttons;
    }

    pub(crate) fn buttons(&self) -> PadButtons {
        self.buttons
    }

    /// A controller button: noted for the next frame. False for anything else (keyboards keep their keys).
    pub(crate) fn key(&mut self, event: &KeyEvent) -> bool {
        let button = match (&event.logical_key, event.physical_key) {
            (Key::Unidentified(NativeKey::Android(code)), _) => {
                if let Some(button) = back_button(*code) {
                    // while the Controller page waits for a button these are not ones it can take
                    self.set_held(button, event.state == ElementState::Pressed && !self.capturing);
                    return true;
                }
                let Some(physical) = from_android(*code) else {
                    self.note_unknown_key(format!("Android keycode {code}"));
                    return false;
                };
                match event.state {
                    ElementState::Pressed if !event.repeat => self.press_physical(physical),
                    ElementState::Pressed => {}
                    ElementState::Released => self.release_physical(physical),
                }
                return true;
            }
            (_, PhysicalKey::Code(code)) => {
                if cfg!(target_os = "android") && is_function_key(code) {
                    self.note_unknown_key(format!("{code:?}"));
                }
                self.arrow(code, event.state)
            }
            _ => None,
        };
        let Some(button) = button else {
            return false;
        };
        match event.state {
            ElementState::Pressed if !event.repeat => self.press(button),
            ElementState::Pressed => {}
            ElementState::Released => self.release(button),
        }
        true
    }

    /// The game left the screen: what is held is let go elsewhere, and its release does nothing here
    pub(crate) fn let_go(&mut self) {
        self.down.clear();
        self.swallowed.clear();
        self.held.clear();
        self.fresh.clear();
        self.released.clear();
        self.menu_presses.clear();
        self.axes = Default::default();
        self.noted = Default::default();
        self.moved = false;
        self.select_alone = None;
        self.wheel = None;
        self.arrow_repeat = None;
        self.quick = None;
        self.walk = None;
        self.warped = None;
    }

    /// Says once in the log which key a button sent that is none of the controller's: how to learn what a
    /// handheld's extra buttons are
    fn note_unknown_key(&mut self, key: String) -> bool {
        if self.unknown_keys.contains(&key) {
            return false;
        }
        tracing::info!("gamepad: no button for {key}");
        self.unknown_keys.insert(key)
    }

    /// Controllers that send their D-pad as arrow keys: the pad's own with Select held (zoom) and, on a
    /// handheld, out in the field; plain arrow keys otherwise. A release is the pad's while its button is held, also when Select was let go first.
    fn arrow(&self, code: KeyCode, state: ElementState) -> Option<Button> {
        let button = match code {
            KeyCode::ArrowUp => Button::Up,
            KeyCode::ArrowDown => Button::Down,
            KeyCode::ArrowLeft => Button::Left,
            KeyCode::ArrowRight => Button::Right,
            _ => return None,
        };
        let held = |b| self.held.contains(&b);
        let field = cfg!(target_os = "android") && self.field_dpad;
        (held(Button::Select) || field || (state == ElementState::Released && held(button)))
            .then_some(button)
    }

    pub(crate) fn axis(&mut self, id: u32, value: f64) {
        let Some(slot) = self.axes.get_mut(id as usize) else {
            return;
        };
        *slot = value as f32;
        self.note_moved(id);
        match id {
            axis::HAT_X => {
                self.set_held(Button::Left, value < -0.5);
                self.set_held(Button::Right, value > 0.5);
            }
            axis::HAT_Y => {
                self.set_held(Button::Up, value < -0.5);
                self.set_held(Button::Down, value > 0.5);
            }
            // triggers that only report an axis still work as L2/R2
            axis::LTRIGGER | axis::BRAKE => {
                let down = self.analog(PadButton::L2) > 0.5;
                self.set_physical(PadButton::L2, down);
            }
            axis::RTRIGGER | axis::GAS => {
                let down = self.analog(PadButton::R2) > 0.5;
                self.set_physical(PadButton::R2, down);
            }
            _ => {}
        }
    }

    /// A stick or trigger leaving its rest, or moving on from where it last counted, is the player's hand. One that
    /// stays where it is (worn, or held while a finger taps) is not, or the on-screen controls would never show
    fn note_moved(&mut self, id: u32) {
        let rest = match id {
            axis::X | axis::Y | axis::Z | axis::RZ => DEADZONE,
            axis::LTRIGGER | axis::RTRIGGER | axis::GAS | axis::BRAKE => TRIGGER_REST,
            _ => return,
        };
        let (value, noted) = (self.axes[id as usize], &mut self.noted[id as usize]);
        if value.abs() <= rest {
            *noted = 0.0;
        } else if *noted == 0.0 || (value - *noted).abs() > DEADZONE {
            *noted = value;
            self.moved = true;
        }
    }

    /// A physical button went down: the in-game button it is, or the Controller page's press
    fn press_physical(&mut self, physical: PadButton) {
        if self.swallowed.contains(&physical) || self.down.contains_key(&physical) {
            return;
        }
        if self.capturing {
            self.swallowed.insert(physical);
            self.captured = Some(physical);
            return;
        }
        let button = Button::from(self.buttons.logical(physical));
        self.down.insert(physical, button);
        self.press(button);
    }

    fn release_physical(&mut self, physical: PadButton) {
        self.swallowed.remove(&physical);
        if let Some(button) = self.down.remove(&physical) {
            self.release(button);
        }
    }

    fn set_physical(&mut self, physical: PadButton, down: bool) {
        if down {
            self.press_physical(physical)
        } else {
            self.release_physical(physical)
        }
    }

    /// How far a physical trigger is pressed by its axes, 0 for a button that has none
    fn analog(&self, physical: PadButton) -> f32 {
        let (a, b) = match physical {
            PadButton::L2 => (axis::LTRIGGER, axis::BRAKE),
            PadButton::R2 => (axis::RTRIGGER, axis::GAS),
            _ => return 0.0,
        };
        self.axes[a as usize].max(self.axes[b as usize])
    }

    /// The wheel this frame: Select held alone for `WHEEL_DELAY` opens it while `allowed`, the right stick
    /// picks an entry (kept when the stick goes back to the middle). Another button pressed with Select is a
    /// chord as before and closes it unused, so B backs out. Returns the entry picked when Select is let go
    fn wheel_frame(&mut self, now: Instant, allowed: bool) -> Option<usize> {
        for &button in &self.fresh {
            if button == Button::Select {
                self.select_alone = (self.held.len() == 1).then_some(now);
            } else {
                self.select_alone = None;
                self.wheel = None;
            }
        }
        if self.released.contains(&Button::Select) || !self.held.contains(&Button::Select) {
            self.select_alone = None;
            return self.wheel.take().flatten().filter(|_| allowed);
        }
        if !allowed {
            self.wheel = None;
        } else if self.wheel.is_none()
            && self.held.len() == 1
            && self
                .select_alone
                .is_some_and(|at| now.duration_since(at) >= WHEEL_DELAY)
        {
            self.wheel = Some(None);
        }
        let (x, y) = self.stick(axis::Z, axis::RZ);
        if let Some(picked) = &mut self.wheel
            && let Some(slot) = wheel_slot(x, y)
        {
            *picked = Some(slot);
        }
        None
    }

    /// The Controller page waits for a button (`Menu::is_capturing_pad`), set each frame
    pub(crate) fn set_capturing(&mut self, capturing: bool) {
        self.capturing = capturing;
    }

    /// The press the Controller page waited for, once
    pub(crate) fn take_captured(&mut self) -> Option<PadButton> {
        self.captured.take()
    }

    fn press(&mut self, button: Button) {
        if self.held.insert(button) {
            self.fresh.push(button);
        }
    }

    fn release(&mut self, button: Button) {
        if self.held.remove(&button) {
            self.released.push(button);
        }
    }

    fn set_held(&mut self, button: Button, down: bool) {
        if down {
            self.press(button)
        } else {
            self.release(button)
        }
    }

    /// Under the loading screen in third person: the view comes round behind the player, and a stick held back would
    /// walk into the warp again, to and fro. `stick`: as it is now, `None` once let go
    fn carry_walk(&mut self, stick: Option<(f32, f32)>) {
        let walk = self.walk.take();
        let Some(stick) = stick else {
            self.warped = None;
            return;
        };
        if let Some(mut walk) = walk {
            walk.hold(stick);
            self.warped = Some(walk);
        }
    }

    /// Under the loading screen: the presses since the last frame are dropped, and so is their release (no
    /// click let go that never went down); the releases wait for `take_releases`. The wheel closes unused, and
    /// Select still held after the warp does not open it: that takes a new press
    fn cover(&mut self) {
        self.walk = None;
        self.wheel = None;
        self.select_alone = None;
        self.quick = None;
        self.arrow_repeat = None;
        self.menu_presses.extend(self.fresh.drain(..));
    }

    /// The direction held in a window, when it is due again; `windowed`: the arrows go to one. Out in the field
    /// a direction acts once a press
    fn arrow_due(&mut self, now: Instant, windowed: bool) -> Option<Button> {
        let pressed = self.fresh.iter().rev().find(|b| b.is_dpad()).copied();
        if !windowed || self.select_down() {
            self.arrow_repeat = None;
        } else if let Some(button) = pressed {
            self.arrow_repeat = Some((button, now + ARROW_DELAY));
        }
        let (button, due) = self.arrow_repeat?;
        if !self.held.contains(&button) {
            self.arrow_repeat = None;
            return None;
        }
        if now < due {
            return None;
        }
        self.arrow_repeat = Some((button, now + ARROW_REPEAT));
        Some(button)
    }

    /// The buttons let go since the last frame whose release is a click's: not the menu's keys
    fn take_releases(&mut self) -> Vec<Button> {
        let mut released = std::mem::take(&mut self.released);
        released.retain(|button| !self.menu_presses.remove(button));
        released
    }

    /// Select held this frame: still down, or let go since the last one (a quick Select+D-pad press can start
    /// and end between two frames).
    fn select_down(&self) -> bool {
        self.held.contains(&Button::Select) || self.released.contains(&Button::Select)
    }

    /// The press of a hotbar slot, before the skill it arms waits. A tap can end in the frame it began in, whose
    /// releases are gone by the next one
    fn quick_press(&self, button: Button, now: Instant) -> QuickPress {
        QuickPress::new(button, now, !self.held.contains(&button))
    }

    /// The view the zoom held now began in is gone
    pub(crate) fn zoom_ends(&mut self) {
        self.zoom_from = None;
    }

    pub(crate) fn aim_target(&self) -> Option<AimTarget> {
        self.aim
    }

    /// Another map: who was aimed at and what waited for a click stay behind
    pub(crate) fn map_changes(&mut self) {
        self.buff_lock = None;
        self.mouse.map_changes();
    }

    fn stick(&self, x: u32, y: u32) -> (f32, f32) {
        (dead(self.axes[x as usize]), dead(self.axes[y as usize]))
    }

    /// The group a face button is read in. A shoulder pressed in the same frame as the face button does
    /// not count (roBrowser reads only held modifiers).
    fn group(&self) -> Option<Group> {
        let held = |b: Button| self.held.contains(&b) && !self.fresh.contains(&b);
        match (held(Button::L1), held(Button::R1)) {
            (true, true) => Some(Group::L1R1),
            (true, false) => Some(Group::L1),
            (false, true) => Some(Group::R1),
            (false, false) => None,
        }
    }

    /// How far the in-game L2 or R2 is pressed, 0 to 1: the axis of the trigger it is on, or all the way for
    /// one that only sends a button (also a trigger moved onto a shoulder or a face button)
    fn trigger(&self, button: Button) -> f32 {
        let logical = match button {
            Button::L2 => PadButton::L2,
            _ => PadButton::R2,
        };
        let analog = self.analog(self.buttons.physical(logical));
        if analog > TRIGGER_REST {
            analog.min(1.0)
        } else if self.held.contains(&button) {
            1.0
        } else {
            0.0
        }
    }

    /// Whole rows the right stick's `y` scrolls the menu's text by over `dt`, by the tilt squared like the
    /// cursor; what is left of a row is kept for the next frame
    fn menu_scroll(&mut self, y: f32, dt: f32) -> i32 {
        if y == 0.0 {
            self.scroll_carry = 0.0;
            return 0;
        }
        self.scroll_carry += y * y.abs() * SCROLL_ROWS_PER_SEC * dt;
        let rows = self.scroll_carry.trunc();
        self.scroll_carry -= rows;
        rows as i32
    }

    /// R2 minus L2, a light press counting less (squared): -1 to 1
    fn trigger_turn(&self) -> f32 {
        let curve = |v: f32| v * v;
        curve(self.trigger(Button::R2)) - curve(self.trigger(Button::L2))
    }
}

/// The places the D-pad can put the cursor: an open popup's rows, else what shows of the `walked` windows
fn walkable(spots: &[Spot], walked: &[WidgetId], drawn: &StateCache) -> Vec<Rect> {
    let popup = spots.iter().any(|s| s.popup);
    spots
        .iter()
        .filter(|s| {
            if popup {
                return s.popup;
            }
            let r = &s.rect;
            s.window.is_some_and(|w| {
                walked.contains(&w)
                    && drawn.front_window_at(r.x + r.w / 2.0, r.y + r.h / 2.0) == Some(w)
            })
        })
        .map(|s| s.rect)
        .collect()
}

/// Where the D-pad goes from what is `pointed` at; with nothing, from the world map's `home`, or without one to the
/// first spot from the top left
fn first_spot(
    spots: &[Rect],
    pointed: Option<(f32, f32)>,
    home: Option<(f32, f32)>,
    heading: Heading,
) -> Option<(f32, f32)> {
    next_spot(spots, pointed.or(home).unwrap_or((-1.0, -1.0)), heading)
}

/// Nothing is under a cursor put away. What the last frame found there goes too, or the press that put it away would
/// still act on it: B opened the menu of a player a finger had been on, off the screen. A skill the pad aims keeps
/// its target, which is no cursor's
fn put_cursor_away(ui: Option<&mut UiContext>, hover: &mut HoverState, aims: bool) {
    if let Some(ui) = ui {
        ui.put_pointer_away();
    }
    if !aims {
        *hover = HoverState::default();
    }
}

impl App {
    /// Once per frame, before the UI is built: what the pad did since the last one.
    pub(crate) fn gamepad_frame(&mut self, event_loop: &ActiveEventLoop, window: WindowId) {
        let now = Instant::now();
        let dt = self
            .gamepad
            .last_frame
            .map_or(0.0, |t| now.duration_since(t).as_secs_f32().min(0.1));
        self.gamepad.last_frame = Some(now);
        let moved = std::mem::take(&mut self.gamepad.moved);
        if moved {
            self.with_ui(|ui| ui.pad_labels = true);
        }
        self.rest_cursor(moved);
        if self.transition.state.blocks_input() {
            // under the loading screen: no walking, and no button acts on the map left behind or the one loading;
            // a button let go still lets go of its click, or A pressed before a warp walks on by itself after it
            let turns = self.renderer.as_ref().is_some_and(|r| r.camera.third_person);
            let stick = self.walk_stick().filter(|_| turns);
            self.gamepad.carry_walk(stick);
            self.gamepad.cover();
            self.windows.hud.input.wheel = None;
            self.gamepad_releases(event_loop, window);
            return;
        }

        self.gamepad_capture();
        self.check_lock();
        self.gamepad_aim(now);
        self.keep_cursor(event_loop, window, now);
        self.gamepad.wheel_was_open = self.gamepad.wheel.is_some();
        self.gamepad_wheel(now);
        let look = self.gamepad_stick(event_loop, window, dt);
        self.gamepad_walk(now);
        let walks = self.walk_facing(now);
        self.gamepad_camera(look, walks, dt);
        self.gamepad_bar();
        self.touch_actions();

        let select = self.gamepad.select_down();
        let field = self.dpad_in_field();
        self.gamepad.field_dpad = field;
        if let Some(button) = self.gamepad.arrow_due(now, !field) {
            self.window_arrow(event_loop, window, button);
        }
        let fresh = std::mem::take(&mut self.gamepad.fresh);
        let group = self.gamepad.group();
        for &button in &fresh {
            self.gamepad_press(event_loop, window, button, select, group);
        }
        self.auto_fight_frame(now);
        self.gamepad_releases(event_loop, window);
    }

    /// The cursor is put away while the controller plays without it ([`super::InputState::cursor_rests`])
    fn rest_cursor(&mut self, moved: bool) {
        let clicking = self
            .ui_context
            .as_ref()
            .is_some_and(|ui| ui.mouse_down || ui.mouse_pressed);
        let fresh = &self.gamepad.fresh;
        let (used, dpad) = (
            moved || !fresh.is_empty(),
            fresh.iter().any(|b| b.is_dpad()),
        );
        let keys = self.keys_drive();
        let in_game = self.game.session.app_state == AppState::InGame;
        self.gamepad.mouse.plays(in_game);
        let pad = super::PadUse {
            used,
            holds: clicking
                || self.input.left_mouse_down
                || self.input.right_mouse_down
                || self.touch_mouse.is_busy()
                || self.gamepad.cursor.is_some(),
            walks: self.gamepad.walk.is_some(),
            menu: self.windows.menu.is_open(),
            // only a cursor there is can rest
            window: self.input.cursor().is_some()
                && (self.windows.context_menu.is_open()
                    || !windows_to_walk(&mut self.windows, &mut self.game).is_empty()),
            map: self.windows.world_map_window.is_open(),
            picks: dpad && keys,
            keys,
            kept: self.gamepad.mouse.kept(),
            leaves: self.gamepad.mouse.leaves,
        };
        self.gamepad.mouse.leaves &= pad.holds;
        if self.input.cursor_rests(pad) {
            let aims = self.gamepad.aim.is_some();
            put_cursor_away(self.ui_context.as_mut(), &mut self.game.hover, aims);
        }
    }

    /// A dialog, a popup or a shop is up, whose buttons the pad's are
    pub(super) fn keys_drive(&mut self) -> bool {
        self.windows.npc_shop.shop.is_open() || self.keys_window_open()
    }

    /// The world map's page, which covers the game: the D-pad goes from map to map on it
    fn map_page_up(&self) -> bool {
        self.windows.hud.is_modern() && self.windows.world_map_window.is_open()
    }

    /// The cursor comes by itself where only one will do, and one the player keeps comes back after what hid it.
    /// After the aim: a skill the pad just armed has none before
    fn keep_cursor(&mut self, event_loop: &ActiveEventLoop, window: WindowId, now: Instant) {
        let needed = self.game.session.app_state == AppState::InGame
            && self.ui_context.as_ref().is_some_and(|ui| ui.pad_labels)
            && (self.click_waits() || self.drag_window_open());
        self.gamepad.mouse.need(needed);
        let keys = self.windows.menu.is_open() || self.keys_drive();
        if buttons_taken(&self.windows, keys, self.typing()) {
            self.gamepad.keys_at = Some(now);
        }
        let playing = self.game.session.app_state == AppState::InGame;
        if !playing || !self.gamepad.mouse.kept() || keys || self.map_page_up() {
            return;
        }
        if self.input.cursor().is_none() {
            let (w, h) = self.screen_size();
            let at = self.gamepad.mouse.at.unwrap_or((w / 2.0, h / 2.0));
            self.move_cursor(event_loop, window, at);
        }
        self.gamepad.mouse.at = self.input.cursor().map(|(x, y)| (x as f32, y as f32));
    }

    /// Something waits for a click on the world which the right stick does not aim: a trap to pick, a companion's
    /// skill or patrol, a monster to catch, someone to marry, a skill armed from elsewhere than the pad
    pub(super) fn click_waits(&self) -> bool {
        let pending = &self.game.pending_casts;
        self.gamepad.aim.is_none()
            && (pending.pending_skill_target.is_some()
                || pending.pending_companion_skill.is_some()
                || pending.pending_companion_patrol.is_some()
                || pending.marriage_targeting
                || self.game.companions.capture_targeting)
    }

    /// A window whose items are dragged from one side to the other
    fn drag_window_open(&self) -> bool {
        self.game.character.trade.is_active()
            || self.game.character.mail.window_open
            || self.windows.vending_setup_window.is_open()
            || self.windows.vending_shop_window.is_open()
    }

    /// M1 and Select+R3: the mouse cursor there or gone
    pub(super) fn toggle_cursor(&mut self) {
        // the stick aims, and A casts
        if self.gamepad.aim.is_none() {
            self.gamepad.mouse.toggle();
        }
    }

    /// The back buttons do what the player put on them: they wait while a window has the pad's
    fn back_button_works(&mut self, action: PadAction) -> bool {
        let keys = self.keys_drive();
        self.game.session.app_state == AppState::InGame
            && action_works(action, &self.windows, keys, self.typing())
    }

    /// The buttons let go since the last frame: A and B let go of their mouse button
    fn gamepad_releases(&mut self, event_loop: &ActiveEventLoop, window: WindowId) {
        for button in self.gamepad.take_releases() {
            match button {
                Button::A => self.gamepad_click(
                    event_loop,
                    window,
                    MouseButton::Left,
                    ElementState::Released,
                ),
                Button::B => self.gamepad_click(
                    event_loop,
                    window,
                    MouseButton::Right,
                    ElementState::Released,
                ),
                _ => {}
            }
        }
    }

    fn gamepad_press(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: WindowId,
        button: Button,
        select: bool,
        group: Option<Group>,
    ) {
        let in_game = self.game.session.app_state == AppState::InGame;
        let playing = in_game && !self.windows.menu.is_open();
        self.with_ui(|ui| ui.pad_labels = true);
        // before the menu's keys and the windows': in the game Start is the menu's, whatever is held with it. A
        // shop's own is Buy (`shop_press`)
        if in_game && button == Button::Start && !(self.windows.npc_shop.shop.is_open() && !select) {
            self.start_pressed(select);
            return;
        }
        if in_game && !self.keys_window_open() && acts_unseen(&self.windows, button, group) {
            self.gamepad.menu_presses.insert(button);
            return;
        }
        if self.reconnect.is_some() && button == Button::B {
            self.gamepad.menu_presses.insert(button);
            self.with_ui(|ui| ui.key_escape = true);
            return;
        }
        if select {
            match button {
                Button::Start => self.with_ui(|ui| ui.key_escape = true),
                Button::L1 if playing => {
                    self.gamepad.set = (self.gamepad.set + PAD_SETS - 1) % PAD_SETS;
                }
                Button::R1 if playing => self.gamepad.set = (self.gamepad.set + 1) % PAD_SETS,
                Button::Left if playing => self.step_target(LockKind::Players, false),
                Button::Right if playing => self.step_target(LockKind::Players, true),
                // B's right-click while B itself backs out of a window: item info over a window's item. With no
                // cursor the same of a list's pick, or of the locked player
                Button::B
                    if in_game
                        && !self.gamepad.wheel_was_open
                        && self.input.cursor().is_some() =>
                {
                    self.gamepad_click(
                        event_loop,
                        window,
                        MouseButton::Right,
                        ElementState::Pressed,
                    )
                }
                // backing out of the wheel: its release is no click either
                Button::B => {
                    self.gamepad.menu_presses.insert(button);
                    if in_game && !self.gamepad.wheel_was_open {
                        if self.keys_drive() {
                            self.with_ui(|ui| ui.pad_info = true);
                        } else if playing {
                            self.open_locked_menu();
                        }
                    }
                }
                Button::R3 if self.back_button_works(PadAction::ToggleCursor) => self.toggle_cursor(),
                Button::X if playing => self.toggle_auto_fight(),
                Button::Y if playing => self.auto_fight_mark_target(),
                _ => {}
            }
            return;
        }
        if in_game && self.windows.menu.is_open() && self.menu_press(button) {
            self.gamepad.menu_presses.insert(button);
            return;
        }
        if in_game && group.is_none() && self.keys_window_open() && self.keys_press(button) {
            self.gamepad.menu_presses.insert(button);
            return;
        }
        if in_game
            && group.is_none()
            && self.windows.npc_shop.shop.is_open()
            && self.shop_press(button)
        {
            self.gamepad.menu_presses.insert(button);
            return;
        }
        match button {
            Button::Start => self.with_ui(|ui| ui.key_enter = true),
            Button::Up | Button::Down | Button::Left | Button::Right
                if !self.gamepad.field_dpad =>
            {
                self.window_arrow(event_loop, window, button)
            }
            _ if button.assignable().is_some() => {
                // the back buttons wait too while a window has the pad's
                if let Some(key) = button.assignable() {
                    let action = self.config.pad_keys.get(key);
                    if self.back_button_works(action) {
                        self.run_pad_action(action, button);
                    }
                }
            }
            Button::A | Button::B | Button::X | Button::Y if group.is_some() => {
                if let Some(slot) = group.and_then(|g| hotbar_slot(g, button, self.gamepad.set)) {
                    self.press_hotbar_slot(slot, button);
                }
            }
            // aiming: A casts at the aimed target, whatever the frozen cursor is over; with none the skill
            // stays armed to aim again
            Button::A if in_game && self.gamepad.aim.is_some() => {
                self.gamepad.menu_presses.insert(button);
                if self.gamepad.aim != Some(AimTarget::Nothing) {
                    self.handle_left_click();
                }
            }
            // a message over the account screens: its marked button, wherever the cursor is
            Button::A if !in_game && self.account_dialog.asks() => {
                self.gamepad.menu_presses.insert(button);
                self.with_ui(|ui| ui.key_enter = true);
            }
            Button::B if !in_game && self.account_dialog.asks() => {
                self.gamepad.menu_presses.insert(button);
                self.with_ui(|ui| ui.key_escape = true);
            }
            Button::A if in_game && self.input.cursor().is_none() => {
                self.gamepad.menu_presses.insert(button);
                self.pad_act(event_loop, window);
            }
            Button::A => {
                self.gamepad_click(event_loop, window, MouseButton::Left, ElementState::Pressed)
            }
            // B is Escape while Escape has something to close (a window, a dialog, a skill waiting for its
            // target); the right-click otherwise, where there is a cursor. Select+B is the right-click always
            Button::B if in_game && escape_would_close(&mut self.windows, &mut self.game) => {
                self.gamepad.menu_presses.insert(button);
                self.with_ui(|ui| ui.key_escape = true);
            }
            Button::B if in_game && self.game.combat.locked_target.is_some() => {
                self.gamepad.menu_presses.insert(button);
                self.clear_lock();
            }
            // nothing to click on: a press would drop a skill or, twice, turn the camera
            Button::B if in_game && self.input.cursor().is_none() => {
                self.gamepad.menu_presses.insert(button);
            }
            Button::B => self.gamepad_click(
                event_loop,
                window,
                MouseButton::Right,
                ElementState::Pressed,
            ),
            Button::X if in_game => self.pad_attack(),
            Button::Y if in_game => self.pick_up_or_talk(),
            Button::L3 if in_game => self.run_action(HotkeyAction::SitStand),
            Button::R3 if in_game => self.gamepad.reset = true,
            _ => {}
        }
    }

    /// The D-pad with a window open: its arrows, or for windows that read none (the world map, a refiner's forge,
    /// a context menu) the cursor goes to their next button that way, for A to click
    fn window_arrow(&mut self, event_loop: &ActiveEventLoop, window: WindowId, button: Button) {
        match self.next_spot(button) {
            Some(at) => {
                self.gamepad.cursor = None;
                self.move_cursor(event_loop, window, at);
            }
            None => self.press_arrow(button),
        }
    }

    /// A in an open window with the cursor nowhere yet: onto the player's map, or the window's first button
    pub(super) fn cursor_to_window(&mut self, event_loop: &ActiveEventLoop, window: WindowId) {
        let map = &self.windows.world_map_window;
        let home = map.home().filter(|_| !self.windows.context_menu.is_open());
        if let Some(at) = home.or_else(|| self.next_spot(Button::Down)) {
            self.move_cursor(event_loop, window, at);
        }
    }

    fn next_spot(&mut self, button: Button) -> Option<(f32, f32)> {
        let heading = match button {
            Button::Up => Heading::Up,
            Button::Down => Heading::Down,
            Button::Left => Heading::Left,
            Button::Right => Heading::Right,
            _ => return None,
        };
        if self.game.session.app_state != AppState::InGame
            || self.windows.menu.is_open()
            || self.windows.npc_shop.shop.is_open()
            || self.gamepad.aim.is_some()
            || self.typing()
            || self.keys_window_open()
        {
            return None;
        }
        let walked = windows_to_walk(&mut self.windows, &mut self.game);
        let ui = self.ui_context.as_ref()?;
        let spots = walkable(&ui.spots, &walked, &self.ui_state_cache);
        let pointed = self
            .input
            .cursor()
            .is_some()
            .then_some((ui.mouse_x, ui.mouse_y));
        first_spot(&spots, pointed, self.windows.world_map_window.home(), heading)
    }

    fn press_arrow(&mut self, button: Button) {
        self.with_ui(|ui| match button {
            Button::Up => ui.key_up = true,
            Button::Down => ui.key_down = true,
            Button::Left => ui.key_left = true,
            Button::Right => ui.key_right = true,
            _ => {}
        });
    }

    /// A line is being typed: in the chat, the menu, a window
    fn typing(&self) -> bool {
        self.soft_keyboard.is_typing()
            || self.windows.chat_window.is_active()
            || self.windows.menu.is_editing_text()
    }

    /// The D-pad does what the player put on it: in the game with nothing open that could take its arrows, or
    /// that B would close
    pub(super) fn dpad_in_field(&mut self) -> bool {
        self.game.session.app_state == AppState::InGame
            && !self.windows.menu.is_open()
            && !self.windows.npc_shop.shop.is_open()
            && !self.typing()
            && !self.keys_window_open()
            && !escape_would_close(&mut self.windows, &mut self.game)
    }

    pub(super) fn pick_up_or_talk(&mut self) {
        if !self.pick_up_closest_item() {
            self.talk_to_nearest_npc();
        }
    }

    /// A hotbar slot from the pad: a skill it arms is aimed with the right stick, or with quick cast on goes at
    /// the lock when `button` is let go at once
    pub(super) fn press_hotbar_slot(&mut self, slot: usize, button: Button) {
        self.gamepad.aim_armed = true;
        self.gamepad.quick = self
            .config
            .pad_combat
            .quick_cast
            .then(|| self.gamepad.quick_press(button, Instant::now()));
        self.use_hotbar_slot(slot);
        self.windows.hotkey_bar.pad_pressed(slot);
    }

    fn start_pressed(&mut self, select: bool) {
        // a panel's answer is Start's too, as a typed line's
        let answers = self.soft_keyboard.is_typing() || self.panel_up();
        let windows = &mut self.windows;
        match start_key(windows, answers, select) {
            StartKey::Enter => self.with_ui(|ui| ui.key_enter = true),
            StartKey::OpenMenu if windows.hud.is_modern() => windows.menu.open(),
            StartKey::OpenMenu => windows.system_menu.open = true,
            StartKey::CloseMenu if windows.menu.is_open() => windows.menu.close(),
            // the classic menu's own way out, by way of its "Are you sure?"
            StartKey::CloseMenu => self.with_ui(|ui| ui.key_escape = true),
            StartKey::Chat => {
                windows.menu.close();
                if windows.hud.is_modern() {
                    // its page covers the chat
                    windows.world_map_window.close();
                }
                windows.system_menu.open &= windows.system_menu.dead;
                windows.chat_window.open();
            }
        }
    }

    /// The menu's keys (`docs/nostalre-menu.md`): A opens, B goes back, L1 and R1 turn the tabs, Y takes
    /// off or drops, X puts on the skill bar; false for a button the menu leaves alone
    fn menu_press(&mut self, button: Button) -> bool {
        match button {
            Button::A => self.with_ui(|ui| ui.key_enter = true),
            Button::B => self.with_ui(|ui| ui.key_escape = true),
            Button::Y => self.with_ui(|ui| ui.key_delete = true),
            Button::X => self.with_ui(|ui| ui.pressed_codes.push(KeyCode::KeyS)),
            Button::L1 => self.with_ui(|ui| ui.pressed_codes.push(KeyCode::PageUp)),
            Button::R1 => self.with_ui(|ui| ui.pressed_codes.push(KeyCode::PageDown)),
            _ => return false,
        }
        true
    }

    /// A window the keys answer, over the game: an NPC's dialog, the Escape menu and the one the player dies
    /// into (return to the save point...), a popup (`popup_takes_keys`), a panel
    fn keys_window_open(&mut self) -> bool {
        self.windows.npc_dialog.dialog.is_open()
            || self.windows.system_menu.open
            || self.panel_up()
            || popup_takes_keys(&mut self.windows, &mut self.game)
    }

    /// One of the frameless HUD's dialogs (a talk, a shop, the storage, an amount) was on the last frame
    fn panel_up(&self) -> bool {
        self.ui_context.as_ref().is_some_and(|ui| ui.panel_up)
    }

    /// Such a window's buttons: the D-pad picks (arrow keys), A takes the pick or goes on (Enter), B backs
    /// out (Escape); X and Y wait, so a press meant for the window attacks or picks up nothing. False for a
    /// button left to the game (the D-pad's arrows go out as for any window)
    fn keys_press(&mut self, button: Button) -> bool {
        match button {
            Button::A => self.with_ui(|ui| ui.key_enter = true),
            Button::B => self.with_ui(|ui| ui.key_escape = true),
            // the storage's panel: its other side, its kinds of item
            Button::X if self.panel_up() => self.with_ui(|ui| ui.pressed_codes.push(KeyCode::KeyX)),
            Button::L1 if self.panel_up() => {
                self.with_ui(|ui| ui.pressed_codes.push(KeyCode::PageUp))
            }
            Button::R1 if self.panel_up() => {
                self.with_ui(|ui| ui.pressed_codes.push(KeyCode::PageDown))
            }
            Button::X | Button::Y => {}
            _ => return false,
        }
        true
    }

    /// A shop (buy, sell, a market, a barter): the D-pad (arrow keys) walks the list, the basket and, down off
    /// the basket, its Buy and Cancel; A moves the picked line across, presses the button or answers the amount
    /// (where Left/Right step it by ten), B closes the amount or the shop, Start buys or sells; X and Y wait
    fn shop_press(&mut self, button: Button) -> bool {
        if button == Button::Start {
            self.with_ui(|ui| ui.pressed_codes.push(KeyCode::Space));
            return true;
        }
        self.keys_press(button)
    }

    fn with_ui(&mut self, set: impl FnOnce(&mut nostalre_ui::context::UiContext)) {
        if let Some(ui) = &mut self.ui_context {
            set(ui);
        }
    }

    /// The camera: the right stick's `look`, the walk it follows while the player `walks`, and while buttons are held
    /// L2/R2 or the touch turn buttons turn it (tilt with Select), Select+Up/Down or the touch zoom buttons zoom. Not
    /// while the menu is open. The HUD's readout shows while the buttons move it and a moment after
    fn gamepad_camera(&mut self, look: Option<(f32, f32)>, walks: bool, dt: f32) {
        self.gamepad.readout = (self.gamepad.readout - dt).max(0.0);
        let playing =
            self.game.session.app_state == AppState::InGame && !self.windows.menu.is_open();
        let touch = self.windows.hud.touch_input();
        let pad = &self.gamepad;
        let select = pad.select_down();
        let turn = (pad.trigger_turn() + touch.turn).clamp(-1.0, 1.0);
        let zoom = match (
            pad.held.contains(&Button::Up),
            pad.held.contains(&Button::Down),
        ) {
            (true, false) if select => 1.0,
            (false, true) if select => -1.0,
            _ => touch.zoom,
        };
        let reset = std::mem::take(&mut self.gamepad.reset) || touch.reset;
        let moving = playing && (turn != 0.0 || zoom != 0.0 || reset);
        if moving {
            self.gamepad.readout = READOUT_LINGER;
        }
        if moving && reset {
            self.hold_walk();
        }
        let (look_turn, look_tilt) = match look {
            Some(stick) => self.gamepad.look.frame(stick, &self.config.camera, dt),
            None => {
                self.gamepad.look = Look::default();
                (0.0, 0.0)
            }
        };
        let hand = turn != 0.0
            || look.is_some_and(|stick| stick != (0.0, 0.0))
            || (self.input.right_mouse_down && self.input.right_dragged);
        let follow_turn = self.camera_follow(hand, walks, dt);
        let control = self.camera_control();
        let map_zoom = self.game.session.map_coords.as_ref().map(|c| c.zoom());
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let screen_h = renderer.device.surface_config.height as f32;
        let camera = &mut renderer.camera;
        // the readout stays away: with the stick it would never go
        camera.look_by(look_turn + follow_turn, look_tilt, control);
        if zoom != 0.0 && playing {
            self.gamepad.zoom_from.get_or_insert(camera.dest_distance);
        } else if let Some(from) = self.gamepad.zoom_from.take()
            && let Some(map_zoom) = map_zoom
            && self.config.custom.filtering.zoom_snap
            && !reset
        {
            camera.settle_zoom(from, screen_h, map_zoom, control);
        }
        self.windows.hud.input.camera = (playing && self.gamepad.readout > 0.0).then(|| {
            nostalre_ui_component::hud::CameraReadout {
                turn_deg: camera.yaw.to_degrees().rem_euclid(360.0),
                tilt_deg: camera.pitch.to_degrees(),
                distance: camera.distance,
            }
        });
        if !moving {
            return;
        }
        if reset {
            camera.reset_view(control);
        }
        // each only when asked: a call by 0 still pulls the view into its band (a Ctrl-lifted zoom)
        if turn != 0.0 && select {
            // the whole band, as kRO's Ctrl+Shift drag: 45° is below the band without it
            let tilt = CameraControl {
                ctrl: true,
                ..control
            };
            camera.tilt_by(turn * TILT_DEG_PER_SEC * dt, tilt);
        } else if turn != 0.0 {
            camera.rotate_by(turn * TURN_DEG_PER_SEC * dt, control);
        }
        if zoom != 0.0 {
            // no Ctrl here: it would lift the zoom's limits
            camera.apply_wheel(zoom * ZOOM_NOTCHES_PER_SEC * dt, control);
        }
    }

    /// The HUD's controller row: the set, the shoulders held (the group they lift), Select
    fn gamepad_bar(&mut self) {
        let held = |b: Button| self.gamepad.held.contains(&b);
        let group = match (held(Button::L1), held(Button::R1)) {
            (true, true) => Some(Group::L1R1),
            (true, false) => Some(Group::L1),
            (false, true) => Some(Group::R1),
            (false, false) => None,
        };
        self.windows.hotkey_bar.pad = Some(PadBarView {
            set: self.gamepad.set,
            group: group.map(Group::index),
            select: held(Button::Select),
            display: self.config.pad_hotbar,
        });
    }

    /// The on-screen controls' taps: Attack as X, a slot button as its hotbar slot, the set button as
    /// Select+R1. The stick walks in `gamepad_walk`, the camera buttons work in `gamepad_camera`
    fn touch_actions(&mut self) {
        self.windows.hud.input.touch_slots.set = self.gamepad.set;
        if self.game.session.app_state != AppState::InGame {
            // out of the game no control is drawn, and none keeps a finger or a press
            self.windows.hud.hidden();
            return;
        }
        if self.windows.menu.is_open() {
            return;
        }
        // Talk shows the NPC it would talk to; none while a dialog or a shop is up
        let talk = (!self.windows.npc_dialog.dialog.is_open()
            && !self.windows.npc_shop.shop.is_open())
        .then(|| self.talkable_npc())
        .flatten()
        .map(|(_, name)| name.unwrap_or_default().to_string());
        self.windows.hud.input.touch_slots.talk = talk;
        self.windows.hud.input.touch_slots.sit = self.sit_state();
        let touch = self.windows.hud.touch_input();
        if touch.attack {
            self.pad_attack();
        }
        if touch.talk {
            self.talk_to_nearest_npc();
        }
        if touch.sit {
            self.run_action(HotkeyAction::SitStand);
        }
        if touch.chat {
            self.windows.chat_window.open();
        }
        if let Some(i) = touch.slot {
            let slot = self.windows.hud.input.touch_slots.slot(i);
            self.use_hotbar_slot(slot);
        }
        if touch.next_set {
            self.gamepad.set = (self.gamepad.set + 1) % PAD_SETS;
        }
    }

    /// Whether the player sits now, while the server would let them sit or stand: Basic Skill 3, alive, not
    /// hidden (rAthena's `pc_checkskill(sd, NV_BASIC) < 3` refusal)
    fn sit_state(&self) -> Option<bool> {
        let basic = self.game.character.skills.get_skill(SkillEnum::NvBasic);
        if basic.is_none_or(|s| s.level < 3)
            || self.game.session.player_dead
            || self.player_hidden()
        {
            return None;
        }
        let player = self.game.world.entities.player()?;
        match player.state() {
            EntityState::Dead => None,
            state => Some(state == EntityState::Sitting),
        }
    }

    /// Aim mode (`nostalre_game::aim`): while an offensive or ground skill armed from the pad waits for its
    /// target, the right stick aims a cone from the player instead of moving the cursor (the enemy most on aim,
    /// held until clearly off), and Y steps a melee
    /// skill to the next enemy. With a target locked the aim starts on it, out of reach too (the cast walks
    /// there), and the D-pad's left and right move the lock. A buff goes to the locked party member, Y steps the
    /// lock. A casts (`gamepad_press`), B cancels as a right click does.
    fn gamepad_aim(&mut self, now: Instant) {
        let pending = self.game.pending_casts.pending_skill_target;
        // the press was last frame; the skill it armed waits now
        let armed = std::mem::take(&mut self.gamepad.aim_armed);
        if armed {
            self.gamepad.aim_for = pending;
            self.gamepad.aim = None;
            self.gamepad.aim_dir = None;
            self.gamepad.aim_lock = true;
        }
        // one thing has the stick (`StickUse`)
        let taken = self.windows.menu.is_open() || self.keys_drive();
        let class = match pending {
            Some(PendingSkillTarget::Ground { .. }) => Some(TargetClass::Ground),
            Some(PendingSkillTarget::Entity { skill, .. }) => self
                .game
                .resolve_cast_skill(skill)
                .map(|(target_type, _)| skill_target_class(target_type))
                .filter(|&class| matches!(class, TargetClass::Offensive | TargetClass::Supportive)),
            _ => None,
        };
        let (Some(class), Some(pending)) =
            (class, pending.filter(|&p| self.gamepad.aim_for == Some(p)))
        else {
            self.gamepad.aim_for = None;
            self.gamepad.aim = None;
            self.gamepad.aim_dir = None;
            self.gamepad.quick = None;
            return;
        };
        if class != TargetClass::Supportive {
            // a caster's own swings would hold the cast up
            if armed {
                self.stop_attacking();
            }
            self.aim_steps_lock();
        }
        let lock = self.locked_enemy();
        if let Some(quick) = &mut self.gamepad.quick {
            let quick = quick.frame(now, &self.gamepad.released);
            match (quick, lock.filter(|_| class == TargetClass::Offensive)) {
                (Quick::Cast, Some(target)) => {
                    self.gamepad.quick = None;
                    self.gamepad.aim = None;
                    self.gamepad.aim_for = None;
                    self.quick_cast(target);
                    return;
                }
                (Quick::Wait, Some(_)) => {}
                _ => self.gamepad.quick = None,
            }
        }
        let entities = &self.game.world.entities;
        let Some(player) = entities.player() else {
            return;
        };
        let origin = player.movement.cell_position();
        let stick = match taken {
            true => (0.0, 0.0),
            false => self.gamepad.stick(axis::Z, axis::RZ),
        };
        let stick_tilted = stick != (0.0, 0.0);
        let yaw = self.renderer.as_ref().map_or(0.0, |r| r.camera.yaw);
        let dir = aim_dir(stick, yaw, self.gamepad.aim_dir, player.direction);
        if stick_tilted {
            self.gamepad.aim_dir = Some(dir);
        }
        // a bare Y steps the target; with a shoulder it is still a hotbar slot, in the menu a menu key
        let cycle = self.gamepad.group().is_none()
            && !self.windows.menu.is_open()
            && self.gamepad.fresh.contains(&Button::Y);
        if cycle {
            self.gamepad.fresh.retain(|&b| b != Button::Y);
        }
        let range = self
            .game
            .resolve_cast_skill(pending.skill())
            .map_or(1, |(_, range)| range as i32);
        let player_id = entities.player_id();

        if class == TargetClass::Supportive {
            // buffs take the locked party member while in reach, else the caster (Resurrection the nearest
            // corpse); Y moves the lock
            let party = self.game.party.as_ref();
            let revives = revives_corpse(pending.skill());
            let in_party = |id| {
                let aid = entities.account_id_of(id);
                party.is_some_and(|p| p.members.iter().any(|m| m.aid == aid))
            };
            let allies: Vec<(u32, i32)> = entities
                .iter()
                .filter(|e| {
                    Some(e.id) != player_id
                        && buff_candidate(e, in_party(e.id), origin, range, revives)
                })
                .map(|e| (e.id, cell_distance(origin, e.movement.cell_position())))
                .collect();
            let caster = (!revives).then_some(player.id);
            let target = buff_target(caster, self.gamepad.buff_lock, cycle, &allies);
            if cycle {
                self.gamepad.buff_lock = target;
            }
            self.gamepad.aim = Some(target.map_or(AimTarget::Nothing, AimTarget::Ally));
            return;
        }

        if stick_tilted || cycle {
            self.gamepad.aim_lock = false;
        }
        if self.gamepad.aim_lock
            && let Some(target) = lock.and_then(|id| entities.get(id))
        {
            let (x, y) = target.movement.cell_position();
            self.gamepad.aim = Some(match class {
                TargetClass::Ground => AimTarget::Cell((i32::from(x), i32::from(y))),
                _ => AimTarget::Entity(target.id),
            });
            return;
        }

        let map = &self.game.session.map_properties;
        let mut candidates = std::mem::take(&mut self.gamepad.aim_candidates);
        candidates.clear();
        candidates.extend(
            entities
                .iter()
                .filter(|e| aim_candidate(e, class, map, player_id))
                .map(|e| (e.id, e.movement.position())),
        );
        let current = match self.gamepad.aim {
            Some(AimTarget::Entity(id)) => Some(id),
            _ => None,
        };
        let input = AimInput {
            origin: player.movement.position(),
            dir,
            range,
            stick_tilted,
            cycle,
            current,
            candidates: &candidates,
        };
        let gat = self.game.session.gat.as_ref();
        let blocked = |x, y| gat.is_some_and(|g| !g.is_shootable(x, y));
        self.gamepad.aim = Some(aim_target(class, &input, blocked));
        self.gamepad.aim_candidates = candidates;
    }

    /// While a skill is aimed the D-pad's left and right move the lock and the aim with it, whatever the player
    /// put on them
    fn aim_steps_lock(&mut self) {
        if self.gamepad.select_down() || self.windows.menu.is_open() {
            return;
        }
        for (button, forward) in [(Button::Left, false), (Button::Right, true)] {
            if self.gamepad.fresh.contains(&button) {
                self.gamepad.fresh.retain(|&b| b != button);
                self.step_target(LockKind::Enemies, forward);
                self.gamepad.aim_lock = true;
                self.gamepad.aim_dir = None;
            }
        }
    }

    /// The Controller page waits for a button: the press it gets is the physical button, not the game's
    fn gamepad_capture(&mut self) {
        self.gamepad
            .set_capturing(self.windows.menu.is_capturing_pad());
        if let Some(physical) = self.gamepad.take_captured() {
            self.with_ui(|ui| ui.pad_labels = true);
            if let Some(event) = self.windows.menu.capture_pad(physical) {
                self.pending_events.push(event);
            }
        }
    }

    /// The wheel (`Gamepad::wheel_frame`); letting Select go opens the picked entry's window
    fn gamepad_wheel(&mut self, now: Instant) {
        let allowed = self.wheel_allowed();
        let opened = self.gamepad.wheel_frame(now, allowed);
        if self.gamepad.select_alone.is_some() && !self.gamepad.wheel_icons {
            self.load_wheel_icons();
        }
        let wheel = self.gamepad.wheel;
        self.windows.hud.input.wheel = wheel.map(|picked| self.wheel_view(picked));
        if opened.is_some() {
            self.windows.hud.input.wheel_chosen = opened;
        }
        if let Some(action) = opened.and_then(|slot| self.config.pad_wheel.slots[slot]) {
            self.dispatch_action(action);
        }
    }

    /// The wheel can open: in the game, nothing else taking the pad's buttons or the right stick
    fn wheel_allowed(&self) -> bool {
        self.game.session.app_state == AppState::InGame
            && !self.windows.menu.is_open()
            && !self.windows.npc_dialog.dialog.is_open()
            && !self.windows.npc_shop.shop.is_open()
            && !self.windows.chat_window.is_active()
            && self.gamepad.aim.is_none()
    }

    /// The wheel's icons, the Renewal menu's and an emote, from the game's files: loaded once, before the wheel
    /// first opens (Select is held `WHEEL_DELAY` first)
    fn load_wheel_icons(&mut self) {
        let (Some(grf), Some(renderer)) = (&self.grf, &mut self.renderer) else {
            return;
        };
        renderer.preload_textures(&nostalre_ui_component::hud::wheel_textures(), grf);
        self.gamepad.wheel_icons = true;
    }

    fn wheel_view(&self, picked: Option<usize>) -> nostalre_ui_component::hud::WheelView {
        let entry = |slot: usize| {
            self.config.pad_wheel.slots[slot].map(|action| nostalre_ui_component::hud::WheelEntry {
                action,
                available: self.wheel_entry_works(action),
                icon: self.wheel_icon_loaded(action),
            })
        };
        nostalre_ui_component::hud::WheelView {
            entries: std::array::from_fn::<_, WHEEL_SLOTS, _>(entry),
            picked,
            stick: self.gamepad.stick(axis::Z, axis::RZ),
            release: self.gamepad.buttons().physical(PadButton::Select).name(),
        }
    }

    /// All three of an entry's icons are in the game's files (older ones lack the Renewal menu's)
    fn wheel_icon_loaded(&self, action: HotkeyAction) -> bool {
        let (Some(renderer), Some(paths)) = (
            &self.renderer,
            nostalre_ui_component::hud::icon_textures(action),
        ) else {
            return false;
        };
        paths
            .iter()
            .all(|path| renderer.texture_cache.texture_size(path).is_some())
    }

    /// An entry that would only say it cannot open shows dimmed
    fn wheel_entry_works(&self, action: HotkeyAction) -> bool {
        match action {
            HotkeyAction::ToggleGuild => self.game.guild.is_some(),
            HotkeyAction::ToggleCart => self
                .game
                .world
                .entities
                .player()
                .is_some_and(|p| p.cart_type.is_some()),
            _ => true,
        }
    }

    /// The right stick to the one thing that has it (`StickUse`): the text shown in the menu (an item's description, a
    /// quest's, a skill's) or a long talk scrolls, the cursor moves. The wheel and the aim read it themselves; returned
    /// where it is the camera's
    fn gamepad_stick(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: WindowId,
        dt: f32,
    ) -> Option<(f32, f32)> {
        let stick = self.gamepad.stick(axis::Z, axis::RZ);
        let keys = self.keys_drive() || self.map_page_up();
        let owner = StickUse {
            in_game: self.game.session.app_state == AppState::InGame,
            menu: self.windows.menu.is_open(),
            long_text: self.panel_up()
                && (self.windows.npc_dialog.text_scrolls()
                    || self.windows.item_info_window.text_scrolls()),
            keys,
            aims: self.gamepad.aim.is_some(),
            wheel: self.gamepad.wheel.is_some() || self.gamepad.select_alone.is_some(),
            cursor: self.gamepad.mouse.kept(),
        }
        .owner();
        let owner = self.gamepad.stick_hold.frame(owner, stick != (0.0, 0.0));
        if owner == StickOwner::Scroll {
            let rows = self.gamepad.menu_scroll(stick.1, dt);
            self.with_ui(|ui| ui.pad_scroll = rows);
        } else {
            self.gamepad.scroll_carry = 0.0;
        }
        if owner == StickOwner::Cursor && stick != (0.0, 0.0) {
            self.stick_moves_cursor(event_loop, window, stick, dt);
        } else {
            self.gamepad.cursor = None;
        }
        (owner == StickOwner::Camera).then_some(stick)
    }

    /// In logical pixels
    pub(super) fn screen_size(&self) -> (f32, f32) {
        let dpi = self.renderer.as_ref().map_or(1.0, |r| r.dpi_scale);
        let size = self.window.as_ref().map(|w| w.inner_size());
        size.map_or((1.0, 1.0), |s| {
            (s.width as f32 / dpi, s.height as f32 / dpi)
        })
    }

    /// The cursor, as if the mouse moved (the UI and the world both see it)
    fn stick_moves_cursor(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: WindowId,
        (x, y): (f32, f32),
        dt: f32,
    ) {
        let (w, h) = self.screen_size();
        let (cx, cy) = self
            .gamepad
            .cursor
            .unwrap_or_else(|| self.input.cursor_or_centre(w, h));
        // speed by the tilt squared: a light push stays fine enough for a small button, a full one crosses
        // the screen in about a second
        let gain = CURSOR_SPEED * (x * x + y * y).sqrt().min(1.0) * dt;
        let next = (
            (cx + x * gain).clamp(0.0, w - 1.0),
            (cy + y * gain).clamp(0.0, h - 1.0),
        );
        self.gamepad.cursor = Some(next);
        self.move_cursor(event_loop, window, next);
    }

    /// The cursor to `at` (logical px), as if the mouse moved there
    fn move_cursor(&mut self, event_loop: &ActiveEventLoop, window: WindowId, at: (f32, f32)) {
        let dpi = self.renderer.as_ref().map_or(1.0, |r| r.dpi_scale);
        let position = winit::dpi::PhysicalPosition::new((at.0 * dpi) as f64, (at.1 * dpi) as f64);
        self.window_event(
            event_loop,
            window,
            WindowEvent::CursorMoved {
                device_id: pad(),
                position,
            },
        );
        self.input.cursor_by_pad = true;
    }

    fn gamepad_click(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: WindowId,
        button: MouseButton,
        state: ElementState,
    ) {
        let event = WindowEvent::MouseInput {
            device_id: pad(),
            state,
            button,
        };
        self.window_event(event_loop, window, event);
    }

    /// The left stick, or the one on the screen
    fn walk_stick(&self) -> Option<(f32, f32)> {
        let axes = &self.gamepad.axes;
        tilted(axes[axis::X as usize], axes[axis::Y as usize]).or_else(|| {
            let (x, y) = self.windows.hud.touch_input().stick;
            tilted(x, y)
        })
    }

    /// Left stick: walk where it points, relative to the camera (`WalkLine`). A request goes out when the way
    /// turns, else once per cell walked.
    fn gamepad_walk(&mut self, now: Instant) {
        let stick = self
            .walk_stick()
            .filter(|_| self.game.session.app_state == AppState::InGame);
        let Some(stick) = stick else {
            self.gamepad.walk = None;
            self.gamepad.warped = None;
            return;
        };
        // taking the stick takes the player back
        self.stop_auto_fight(super::auto_fight::Stop::Player);
        let Some(player) = self.game.world.entities.player() else {
            return;
        };
        let cell = player.movement.cell_position();
        let step = walk_step(player.speed);
        let yaw = self.renderer.as_ref().map_or(0.0, |r| r.camera.yaw);
        let warped = self.gamepad.warped.take();
        let walk = self.gamepad.walk.get_or_insert_with(|| {
            warped.map_or_else(
                || WalkLine::new(cell, stick, yaw),
                |walk| walk.on_from(cell),
            )
        });
        walk.steer(cell, stick, yaw);
        if !walk.due(now, step) {
            return;
        }
        let gat = self.game.session.gat.as_ref();
        let to = gat.and_then(|gat| walk.step(gat, cell, stick.0.hypot(stick.1)));
        self.stop_attacking();
        if let Some(to) = to {
            self.channel
                .send_packet(nostalre_network::build_request_move_packet(
                    to.dest_x,
                    to.dest_y,
                    self.active_packetver,
                ));
        }
    }

    /// The camera jumps: the walk goes on the way it goes until the stick turns
    pub(crate) fn hold_walk(&mut self) {
        let stick = self.walk_stick();
        if let Some(stick) = stick
            && let Some(walk) = &mut self.gamepad.walk
        {
            walk.hold(stick);
        }
    }

    /// The direction the stick's walk is drawn in (`SteadyFacing`), to the end of the walk. Whether the player walks
    fn walk_facing(&mut self, now: Instant) -> bool {
        let camera = self.renderer.as_mut().map(|r| &mut r.camera);
        let view = camera.filter(|c| c.third_person).map(|c| {
            // first: the player is drawn by the same one as everyone else this frame
            c.settle_sector();
            (c.yaw, c.direction_index())
        });
        let pad = &mut self.gamepad;
        if let Some(walk) = &pad.walk {
            pad.walk_drawn = Some((walk.push(), None));
        } else if let Some((_, let_go @ None)) = &mut pad.walk_drawn {
            *let_go = Some(now);
        }
        let Some(player) = self.game.world.entities.player_mut() else {
            return false;
        };
        if player.state() == EntityState::Moving {
            pad.walked = Some(now);
        }
        let walks = player.state() == EntityState::Moving
            || player.state() == EntityState::Standing
                && pad.walked.is_some_and(|at| now - at < WALK_PAUSE);
        let ends = walk_step(player.speed) * WALK_ENDS;
        let push = pad
            .walk_drawn
            .filter(|&(_, let_go)| walks && let_go.is_none_or(|at| now - at < ends));
        player.walk_facing = push.map(|(push, _)| {
            pad.facing
                .frame(now, player.movement.position(), push, view)
        });
        if push.is_none() {
            pad.facing = SteadyFacing::default();
            pad.walk_drawn = pad.walk_drawn.filter(|(_, let_go)| let_go.is_none());
        }
        walks
    }

    /// The walk the third-person view turns with; `None` in a fight, where the view would swing about
    fn followed_walk(&mut self, walks: bool) -> Option<Walk> {
        let fights = self.game.combat.attack_target_id.is_some() || self.gamepad.auto_fight.on;
        let player = self.game.world.entities.player();
        let at = player.filter(|_| walks).map(|p| p.movement.position());
        let from = std::mem::replace(&mut self.gamepad.walks_from, at);
        if fights {
            return None;
        }
        let (at, from) = (at?, from?);
        let stick = self.walk_stick();
        Some(match (&self.gamepad.walk, stick) {
            (Some(walk), Some((x, y))) => Walk::Stick {
                push: walk.push(),
                tilt: x.hypot(y),
            },
            _ => Walk::Way(at.0 - from.0, at.1 - from.1),
        })
    }

    /// Degrees the view turns with the walk (`Follow`); `hand`: the player turns it
    fn camera_follow(&mut self, hand: bool, walks: bool, dt: f32) -> f32 {
        let walk = self.followed_walk(walks);
        let camera = self.renderer.as_ref().map(|r| &r.camera);
        let off = !self.config.camera.follow
            || self.gamepad.aim.is_some()
            || self.windows.menu.is_open()
            || self.game.session.app_state != AppState::InGame;
        let follow = &mut self.gamepad.follow;
        let Some(camera) = camera.filter(|c| c.third_person && !off) else {
            follow.stop();
            return 0.0;
        };
        if hand {
            follow.hand();
        }
        follow.frame(camera.yaw, walk, dt)
    }

    /// The monster X takes with nothing locked, and how many cells off it is
    pub(super) fn closest_monster(&self) -> Option<(u32, i32)> {
        let player = self.game.world.entities.player()?;
        let (px, py) = player.movement.cell_position();
        self.game
            .world
            .entities
            .iter()
            .filter(|e| e.entity_type == EntityType::Monster && !e.is_pet && e.is_alive())
            .map(|e| (e.id, cell_distance((px, py), e.movement.cell_position())))
            .filter(|&(_, d)| d <= REACH_CELLS)
            .min_by_key(|&(_, d)| d)
    }

    /// The item on the floor Y takes, and how many cells off it is
    pub(super) fn closest_item(&self) -> Option<(u32, i32)> {
        let player = self.game.world.entities.player()?;
        let (px, py) = player.movement.cell_position();
        self.game
            .world
            .floor_items
            .values()
            .map(|item| {
                (
                    item.id,
                    cell_distance((px, py), (item.x as u16, item.y as u16)),
                )
            })
            .filter(|&(_, d)| d <= REACH_CELLS)
            .min_by_key(|&(_, d)| d)
    }

    /// False when no item lies within reach
    pub(super) fn pick_up_closest_item(&mut self) -> bool {
        let Some((id, _)) = self.closest_item() else {
            return false;
        };
        self.game.combat.attack_target_id = None;
        self.game.pending_casts.pending_pickup_item_id = Some(id);
        self.check_pending_pickup();
        true
    }

    /// The NPC the player can talk to now (`nearest_talkable_npc`): its id and name
    pub(crate) fn talkable_npc(&self) -> Option<(u32, Option<&str>)> {
        let entities = &self.game.world.entities;
        let from = entities.player()?.movement.cell_position();
        entities
            .nearest_talkable_npc(from, TALK_RANGE)
            .map(|npc| (npc.id, npc.name.as_deref()))
    }

    /// Talks to the nearest NPC in reach, as a click on it does; false when none is
    pub(crate) fn talk_to_nearest_npc(&mut self) -> bool {
        let Some((id, _)) = self.talkable_npc() else {
            return false;
        };
        self.stop_attacking();
        self.contact_npc(id);
        true
    }

    fn use_hotbar_slot(&mut self, slot: usize) {
        let mut events = Vec::new();
        self.windows.hotkey_bar.execute_slot(
            slot,
            &self.game.character,
            self.game.data_table.skill_use_level.as_ref(),
            &mut events,
        );
        self.pending_events.extend(events);
    }
}

/// How long the player takes for a cell
fn walk_step(speed: u16) -> Duration {
    match speed {
        0 => WALK_REPEAT_FALLBACK,
        ms => Duration::from_millis(ms.into()),
    }
}

/// Chebyshev distance in cells, how RO measures range.
pub(super) fn cell_distance(a: (u16, u16), b: (u16, u16)) -> i32 {
    (a.0 as i32 - b.0 as i32)
        .abs()
        .max((a.1 as i32 - b.1 as i32).abs())
}

/// The device the pad's mouse events claim to come from.
fn pad() -> DeviceId {
    DeviceId::dummy()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostalre_game::pad::PadPreset;

    #[test]
    fn start_opens_and_closes_the_menu_and_answers_what_waits_for_enter() {
        use nostalre_ui_component::hud::HudLayout;
        for layout in [HudLayout::Modern, HudLayout::Classic] {
            let mut windows = Windows::new();
            windows.hud.layout = layout;
            assert_eq!(start_key(&windows, false, false), StartKey::OpenMenu);
            assert_eq!(start_key(&windows, true, false), StartKey::Enter, "typing");
            if windows.hud.is_modern() {
                windows.menu.open();
            } else {
                windows.system_menu.open = true;
            }
            assert_eq!(start_key(&windows, false, false), StartKey::CloseMenu);
        }

        let mut windows = Windows::new();
        windows.confirm_dialog.show_message("Weight exceeded");
        assert_eq!(start_key(&windows, false, false), StartKey::Enter);
        assert_eq!(start_key(&windows, false, true), StartKey::Enter);
    }

    #[test]
    fn select_and_start_open_the_chat_line_and_start_sends_it() {
        let mut windows = Windows::new();
        assert_eq!(start_key(&windows, false, true), StartKey::Chat);
        windows.menu.open();
        assert_eq!(start_key(&windows, false, true), StartKey::Chat);
        windows.menu.close();
        windows.chat_window.open();
        assert_eq!(start_key(&windows, false, false), StartKey::Enter);
        assert_eq!(start_key(&windows, false, true), StartKey::Enter);
    }

    #[test]
    fn dead_start_opens_the_chat_line_not_a_menu() {
        let mut windows = Windows::new();
        windows.system_menu.open_dead();
        assert_eq!(start_key(&windows, false, false), StartKey::Chat);
        windows.chat_window.open();
        assert_eq!(start_key(&windows, false, false), StartKey::Enter);
    }

    #[test]
    fn nothing_fights_under_the_world_maps_page() {
        let mut windows = Windows::new();
        let group = Some(Group::L1);
        assert!(!acts_unseen(&windows, Button::X, None));
        windows.world_map_window.open();
        for button in [Button::X, Button::Y, Button::L3] {
            assert!(acts_unseen(&windows, button, None));
        }
        assert!(acts_unseen(&windows, Button::A, group) && acts_unseen(&windows, Button::B, group));
        for button in [
            Button::A,
            Button::B,
            Button::Up,
            Button::Left,
            Button::Start,
        ] {
            assert!(!acts_unseen(&windows, button, None), "the page's own");
        }
    }

    #[test]
    fn a_typed_line_a_dialog_and_the_menu_have_the_buttons() {
        let mut windows = Windows::new();
        assert!(!buttons_taken(&windows, false, false));
        assert!(buttons_taken(&windows, true, false));
        assert!(buttons_taken(&windows, false, true));
        // but the cursor comes to a window whose line is typed in, not to the chat's
        let cursor = PadAction::ToggleCursor;
        assert!(action_works(cursor, &windows, false, true));
        assert!(!action_works(PadAction::SwitchCamera, &windows, false, true));
        assert!(!action_works(cursor, &windows, true, false), "a dialog");
        windows.chat_window.open();
        assert!(!action_works(cursor, &windows, false, true));
        windows.chat_window.cancel_input();
        windows.menu.open();
        assert!(buttons_taken(&windows, false, false));
        assert!(!action_works(cursor, &windows, false, false));
    }

    #[test]
    fn three_sets_of_twelve_cover_the_four_rows() {
        assert_eq!(hotbar_slot(Group::L1, Button::Y, 0), Some(0));
        assert_eq!(hotbar_slot(Group::L1R1, Button::Y, 0), Some(4));
        assert_eq!(hotbar_slot(Group::R1, Button::A, 0), Some(11));
        assert_eq!(hotbar_slot(Group::L1, Button::X, 1), Some(13));
        assert_eq!(hotbar_slot(Group::R1, Button::A, 2), Some(35));
        assert_eq!(hotbar_slot(Group::L1, Button::Start, 0), None);
    }

    #[test]
    fn triggers_are_no_hotbar_group() {
        let mut pad = Gamepad::default();
        pad.press(Button::L2);
        pad.fresh.clear();
        assert_eq!(pad.group(), None);
    }

    #[test]
    fn the_right_stick_scrolls_the_menu_by_whole_rows() {
        let mut pad = Gamepad::default();
        // full tilt down: 12 rows a second, a part of a row kept for the next frame
        assert_eq!(pad.menu_scroll(1.0, 0.05), 0);
        assert_eq!(pad.menu_scroll(1.0, 0.05), 1);
        assert_eq!(pad.menu_scroll(-1.0, 0.25), -2);
        // letting go drops what was left; half a tilt goes a quarter as fast
        assert_eq!(pad.menu_scroll(0.0, 0.1), 0);
        assert_eq!(pad.scroll_carry, 0.0);
        assert_eq!(pad.menu_scroll(0.5, 1.0), 3);
    }

    #[test]
    fn a_trigger_turns_by_how_far_it_is_pressed() {
        let mut pad = Gamepad::default();
        assert_eq!(pad.trigger_turn(), 0.0);
        pad.axis(axis::RTRIGGER, 0.5);
        assert!((pad.trigger_turn() - 0.25).abs() < 1e-6);
        pad.axis(axis::LTRIGGER, 1.0);
        assert!((pad.trigger_turn() + 0.75).abs() < 1e-6);
        // a trigger that only sends a button is all the way in
        let mut digital = Gamepad::default();
        digital.press(Button::L2);
        assert_eq!(digital.trigger_turn(), -1.0);
    }

    #[test]
    fn what_was_held_when_the_game_left_the_screen_is_let_go() {
        let mut pad = Gamepad::default();
        pad.axis(axis::RTRIGGER, 1.0);
        pad.press_physical(PadButton::L1);
        pad.press(Button::Select);
        assert!(pad.trigger_turn() > 0.0 && !pad.held.is_empty());
        pad.let_go();
        assert_eq!(pad.trigger_turn(), 0.0);
        assert!(pad.held.is_empty() && pad.fresh.is_empty() && pad.released.is_empty());
        // the same button works at once when the player is back
        pad.press_physical(PadButton::L1);
        assert!(!pad.fresh.is_empty());
    }

    #[test]
    fn a_shoulder_pressed_with_the_face_button_is_no_modifier() {
        let mut pad = Gamepad::default();
        pad.press(Button::L1);
        assert_eq!(pad.group(), None);
        pad.fresh.clear();
        assert_eq!(pad.group(), Some(Group::L1));
        pad.press(Button::R1);
        pad.fresh.clear();
        assert_eq!(pad.group(), Some(Group::L1R1));
    }

    #[test]
    fn an_arrow_released_after_select_still_releases() {
        let mut pad = Gamepad::default();
        assert_eq!(pad.arrow(KeyCode::ArrowUp, ElementState::Pressed), None);
        pad.press(Button::Select);
        let up = pad.arrow(KeyCode::ArrowUp, ElementState::Pressed);
        assert_eq!(up, Some(Button::Up));
        pad.press(Button::Up);
        pad.release(Button::Select);
        assert_eq!(
            pad.arrow(KeyCode::ArrowUp, ElementState::Released),
            Some(Button::Up)
        );
        pad.release(Button::Up);
        assert_eq!(pad.arrow(KeyCode::ArrowUp, ElementState::Released), None);
    }

    #[test]
    fn select_let_go_within_the_frame_still_counts() {
        let mut pad = Gamepad::default();
        assert!(!pad.select_down());
        pad.press(Button::Select);
        pad.press(Button::Down);
        pad.release(Button::Select);
        pad.release(Button::Down);
        assert!(pad.select_down());
    }

    #[test]
    fn the_hat_is_the_dpad() {
        let mut pad = Gamepad::default();
        pad.axis(axis::HAT_X, -1.0);
        assert_eq!(pad.fresh, [Button::Left]);
        pad.axis(axis::HAT_X, 0.0);
        assert_eq!(pad.released, [Button::Left]);
    }

    #[test]
    fn analog_triggers_are_l2_r2() {
        let mut pad = Gamepad::default();
        pad.axis(axis::GAS, 0.9);
        assert!(pad.held.contains(&Button::R2));
        pad.axis(axis::GAS, 0.1);
        assert!(!pad.held.contains(&Button::R2));
    }

    /// One frame of the wheel: what it opened, then the frame's presses are spent as `gamepad_frame` spends them
    fn wheel_frame(pad: &mut Gamepad, at: Instant, allowed: bool) -> Option<usize> {
        let opened = pad.wheel_frame(at, allowed);
        pad.fresh.clear();
        pad.released.clear();
        opened
    }

    #[test]
    fn a_physical_button_presses_the_in_game_button_it_was_moved_to() {
        let mut pad = Gamepad::new(PadPreset::Nintendo.buttons());
        pad.press_physical(PadButton::A);
        assert!(pad.held.contains(&Button::B));
        assert!(!pad.held.contains(&Button::A));
    }

    #[test]
    fn a_stick_or_trigger_past_its_rest_is_the_controller_in_use() {
        for id in [axis::X, axis::Y, axis::Z, axis::RZ, axis::LTRIGGER, axis::GAS] {
            let mut pad = Gamepad::default();
            pad.axis(id, 0.04);
            assert!(!pad.moved, "axis {id} at rest");
            pad.axis(id, 0.3);
            assert!(std::mem::take(&mut pad.moved), "axis {id}");
            // held still, or trembling: a finger's tap in between is not undone
            pad.axis(id, 0.34);
            assert!(!pad.moved);
            pad.axis(id, 0.6);
            assert!(std::mem::take(&mut pad.moved));
            // back at rest it is let go, and the next push counts again
            pad.axis(id, 0.0);
            assert!(!pad.moved);
            pad.axis(id, 0.6);
            assert!(pad.moved);
        }
    }

    #[test]
    fn a_release_lets_go_of_what_the_press_went_down_as() {
        let mut pad = Gamepad::default();
        pad.press_physical(PadButton::A);
        pad.set_buttons(PadPreset::Nintendo.buttons());
        pad.release_physical(PadButton::A);
        assert!(pad.held.is_empty());
        assert_eq!(pad.released, [Button::A]);
    }

    #[test]
    fn the_camera_turns_by_the_trigger_l2_was_moved_to() {
        let mut buttons = PadButtons::default();
        // the left trigger is L1 now, the left shoulder L2
        buttons.assign(PadButton::L1, PadButton::L2);
        let mut pad = Gamepad::new(buttons);
        pad.axis(axis::LTRIGGER, 0.9);
        assert!(pad.held.contains(&Button::L1));
        assert_eq!(pad.trigger_turn(), 0.0);
        pad.axis(axis::LTRIGGER, 0.0);
        pad.press_physical(PadButton::L1);
        assert_eq!(pad.trigger_turn(), -1.0);
    }

    #[test]
    fn a_press_for_the_controller_page_is_not_the_games() {
        let mut pad = Gamepad::default();
        pad.set_capturing(true);
        pad.press_physical(PadButton::B);
        assert_eq!(pad.take_captured(), Some(PadButton::B));
        assert!(pad.held.is_empty() && pad.fresh.is_empty());
        // a trigger taken for the page stays quiet until it is let go, though its axis keeps reporting
        pad.axis(axis::RTRIGGER, 0.9);
        assert_eq!(pad.take_captured(), Some(PadButton::R2));
        pad.set_capturing(false);
        pad.axis(axis::RTRIGGER, 0.95);
        assert!(!pad.held.contains(&Button::R2));
        pad.axis(axis::RTRIGGER, 0.0);
        pad.axis(axis::RTRIGGER, 0.9);
        assert!(pad.held.contains(&Button::R2));
    }

    #[test]
    fn select_held_alone_opens_the_wheel_and_letting_go_opens_the_pick() {
        let t = Instant::now();
        let mut pad = Gamepad::default();
        pad.press(Button::Select);
        assert_eq!(wheel_frame(&mut pad, t, true), None);
        assert_eq!(pad.wheel, None);
        wheel_frame(&mut pad, t + WHEEL_DELAY, true);
        assert_eq!(pad.wheel, Some(None));
        pad.axis(axis::Z, 1.0);
        wheel_frame(&mut pad, t + WHEEL_DELAY, true);
        assert_eq!(pad.wheel, Some(Some(2)));
        // the stick back in the middle keeps the pick
        pad.axis(axis::Z, 0.0);
        wheel_frame(&mut pad, t + WHEEL_DELAY, true);
        pad.release(Button::Select);
        assert_eq!(wheel_frame(&mut pad, t + WHEEL_DELAY, true), Some(2));
        assert_eq!(pad.wheel, None);
    }

    #[test]
    fn a_chord_with_select_never_opens_the_wheel() {
        let t = Instant::now();
        let mut pad = Gamepad::default();
        pad.press(Button::Select);
        wheel_frame(&mut pad, t, true);
        pad.press(Button::L1);
        wheel_frame(&mut pad, t, true);
        pad.release(Button::L1);
        wheel_frame(&mut pad, t + WHEEL_DELAY * 2, true);
        assert_eq!(pad.wheel, None);
    }

    #[test]
    fn b_backs_out_of_the_open_wheel() {
        let t = Instant::now();
        let mut pad = Gamepad::default();
        pad.press(Button::Select);
        wheel_frame(&mut pad, t, true);
        pad.axis(axis::RZ, -1.0);
        wheel_frame(&mut pad, t + WHEEL_DELAY, true);
        assert_eq!(pad.wheel, Some(Some(0)));
        pad.press(Button::B);
        wheel_frame(&mut pad, t + WHEEL_DELAY, true);
        assert_eq!(pad.wheel, None);
        pad.release(Button::Select);
        assert_eq!(wheel_frame(&mut pad, t + WHEEL_DELAY, true), None);
    }

    #[test]
    fn the_wheel_stays_shut_where_it_is_not_allowed() {
        let t = Instant::now();
        let mut pad = Gamepad::default();
        pad.press(Button::Select);
        wheel_frame(&mut pad, t, false);
        wheel_frame(&mut pad, t + WHEEL_DELAY, false);
        assert_eq!(pad.wheel, None);
    }

    #[test]
    fn a_stick_held_back_through_a_warp_does_not_lead_into_it_again() {
        use std::f32::consts::PI;
        let back = (0.0, 1.0);
        // south out of a town, the view to the north; beyond the gate the view is to the south, behind the player
        let warp = |under_way: &[Option<(f32, f32)>]| {
            let mut pad = Gamepad {
                walk: Some(WalkLine::new((156, 23), back, 0.0)),
                ..Default::default()
            };
            for &stick in under_way {
                pad.carry_walk(stick);
                pad.cover();
            }
            pad.warped.map(|walk| walk.on_from((170, 375)))
        };
        let south = |push: f32| push.cos() < -0.999;

        let mut walk = warp(&[Some(back); 3]).unwrap();
        walk.steer((170, 375), back, PI);
        assert!(south(walk.push()));
        // until the stick turns
        walk.steer((170, 375), (1.0, 0.0), PI);
        assert!(!south(walk.push()));
        // let go on the way, or a view that stays: a walk as any other
        assert!(warp(&[Some(back), None, Some(back)]).is_none());
        assert!(warp(&[None]).is_none());
    }

    #[test]
    fn a_warp_closes_the_wheel_and_a_held_select_does_not_reopen_it() {
        let t = Instant::now();
        let mut pad = Gamepad::default();
        pad.press(Button::Select);
        wheel_frame(&mut pad, t, true);
        pad.axis(axis::Z, 1.0);
        wheel_frame(&mut pad, t + WHEEL_DELAY, true);
        assert_eq!(pad.wheel, Some(Some(2)));

        pad.cover();
        assert_eq!(pad.wheel, None);
        // the new map shows, Select still down: no wheel, and letting go opens nothing
        assert_eq!(wheel_frame(&mut pad, t + WHEEL_DELAY * 4, true), None);
        assert_eq!(pad.wheel, None);
        pad.release(Button::Select);
        assert_eq!(wheel_frame(&mut pad, t + WHEEL_DELAY * 5, true), None);

        // Select pressed as the warp arrives is not timed across it either
        pad.press(Button::Select);
        wheel_frame(&mut pad, t, true);
        pad.cover();
        wheel_frame(&mut pad, t + WHEEL_DELAY * 4, true);
        assert_eq!(pad.wheel, None);
    }

    #[test]
    fn a_button_let_go_under_the_loading_screen_still_lets_go_of_its_click() {
        let mut pad = Gamepad::default();
        // A held to walk into a warp: its press went out before the loading screen
        pad.press(Button::A);
        pad.fresh.clear();
        pad.release(Button::A);
        pad.cover();
        assert_eq!(pad.take_releases(), [Button::A]);
    }

    #[test]
    fn a_press_under_the_loading_screen_has_no_release_either() {
        let mut pad = Gamepad::default();
        pad.press(Button::A);
        pad.cover();
        assert!(pad.fresh.is_empty());
        pad.release(Button::A);
        assert!(pad.take_releases().is_empty());
        // the next press is a click again
        pad.press(Button::A);
        pad.fresh.clear();
        pad.release(Button::A);
        assert_eq!(pad.take_releases(), [Button::A]);
    }

    #[test]
    fn a_dialog_press_let_go_under_the_loading_screen_leaves_the_next_click_alone() {
        let mut pad = Gamepad::default();
        // A picks a warper's destination: the dialog's key, its release no click
        pad.press(Button::A);
        pad.fresh.clear();
        pad.menu_presses.insert(Button::A);
        pad.release(Button::A);
        pad.cover();
        assert!(pad.take_releases().is_empty());
        // on the new map A's click lets go when A does
        pad.press(Button::A);
        pad.fresh.clear();
        pad.release(Button::A);
        assert_eq!(pad.take_releases(), [Button::A]);
    }

    #[test]
    fn the_back_buttons_are_the_codes_the_handhelds_send() {
        assert_eq!(back_button(98), Some(Button::M1));
        assert_eq!(back_button(101), Some(Button::M2));
        assert_eq!(back_button(188), Some(Button::M1));
        assert_eq!(back_button(189), Some(Button::M2));
        // no code is both a back button and one of the twelve
        for code in 0..400 {
            assert!(back_button(code).is_none() || from_android(code).is_none());
        }
    }

    #[test]
    fn an_unknown_key_is_noted_once() {
        let mut pad = Gamepad::default();
        assert!(pad.note_unknown_key("Android keycode 190".into()));
        assert!(!pad.note_unknown_key("Android keycode 190".into()));
        assert!(pad.note_unknown_key("F5".into()));
    }

    /// One frame of the D-pad's repeat, the presses spent as `gamepad_frame` spends them
    fn arrow_frame(pad: &mut Gamepad, at: Instant, windowed: bool) -> Option<Button> {
        let due = pad.arrow_due(at, windowed);
        pad.fresh.clear();
        pad.released.clear();
        due
    }

    #[test]
    fn a_direction_held_in_a_window_repeats_until_it_is_let_go() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut pad = Gamepad::default();
        pad.press(Button::Down);
        assert_eq!(arrow_frame(&mut pad, t, true), None);
        assert_eq!(arrow_frame(&mut pad, at(349), true), None);
        assert_eq!(arrow_frame(&mut pad, at(350), true), Some(Button::Down));
        assert_eq!(arrow_frame(&mut pad, at(400), true), None);
        assert_eq!(arrow_frame(&mut pad, at(430), true), Some(Button::Down));
        pad.release(Button::Down);
        assert_eq!(arrow_frame(&mut pad, at(600), true), None);
    }

    #[test]
    fn a_direction_does_not_repeat_in_the_field_nor_with_select() {
        let t = Instant::now();
        let mut pad = Gamepad::default();
        pad.press(Button::Right);
        arrow_frame(&mut pad, t, false);
        // a window opens under the held direction: its first press was not the window's
        assert_eq!(arrow_frame(&mut pad, t + ARROW_DELAY * 2, true), None);

        let mut pad = Gamepad::default();
        pad.press(Button::Select);
        pad.press(Button::Up);
        arrow_frame(&mut pad, t, true);
        assert_eq!(arrow_frame(&mut pad, t + ARROW_DELAY * 2, true), None);
    }

    #[test]
    fn a_tap_within_one_frame_is_a_quick_press() {
        let t = Instant::now();
        let next = t + Duration::from_millis(33);
        let mut pad = Gamepad::default();
        pad.press(Button::A);
        assert_eq!(pad.quick_press(Button::A, t).frame(next, &[]), Quick::Wait);
        pad.release(Button::A);
        let mut quick = pad.quick_press(Button::A, t);
        pad.take_releases();
        assert_eq!(quick.frame(next, &pad.released), Quick::Cast);
    }

    #[test]
    fn the_loading_screen_drops_a_quick_press_and_a_repeat() {
        let t = Instant::now();
        let mut pad = Gamepad::default();
        pad.quick = Some(QuickPress::new(Button::A, t, false));
        pad.press(Button::Down);
        arrow_frame(&mut pad, t, true);
        pad.cover();
        assert!(pad.quick.is_none());
        assert_eq!(arrow_frame(&mut pad, t + ARROW_DELAY * 2, true), None);
    }

    #[test]
    fn a_tilted_stick_keeps_its_angle_and_a_worn_one_rests() {
        assert_eq!(tilted(0.09, -0.09), None);
        assert_eq!(tilted(0.09, -1.0), Some((0.09, -1.0)));
    }

    #[test]
    fn deadzone_is_rest() {
        assert_eq!(dead(0.05), 0.0);
        assert_eq!(dead(-0.3), -0.3);
    }

    /// The press that puts the cursor away is not one on what was under it
    #[test]
    fn nothing_is_under_a_cursor_put_away() {
        let under = || HoverState {
            hovered_entity_id: Some(7),
            hovered_player_id: Some(7),
            ..HoverState::default()
        };
        let mut ui = UiContext::new(853.0, 640.0);
        (ui.mouse_x, ui.mouse_y) = (400.0, 300.0);
        let mut hover = under();
        put_cursor_away(Some(&mut ui), &mut hover, false);
        assert!(ui.mouse_x < 0.0 && ui.mouse_y < 0.0);
        assert_eq!((hover.target_id(), hover.hovered_player_id), (None, None));
        let mut aimed = under();
        put_cursor_away(Some(&mut ui), &mut aimed, true);
        assert_eq!(aimed.target_id(), Some(7), "A still casts at it");
    }

    /// Three maps side by side and one below, the player in the middle one: the first press goes to its neighbour,
    /// wherever a finger was
    #[test]
    fn the_dpad_starts_from_the_players_map() {
        let map = |x, y| Rect::new(x, y, 40.0, 40.0);
        let spots = [map(0.0, 0.0), map(50.0, 0.0), map(100.0, 0.0), map(50.0, 200.0)];
        let home = Some((70.0, 20.0));
        let go = |pointed, heading| first_spot(&spots, pointed, home, heading);
        assert_eq!(go(None, Heading::Right), Some((120.0, 20.0)));
        assert_eq!(go(None, Heading::Left), Some((20.0, 20.0)));
        assert_eq!(go(Some((120.0, 20.0)), Heading::Left), Some((70.0, 20.0)));
        assert_eq!(
            first_spot(&spots, None, None, Heading::Down),
            Some((20.0, 20.0)),
            "another window's first"
        );
    }

    /// Two windows, the second over part of the first: the D-pad stops only at what shows of the ones B would
    /// close, and at an open list's rows alone
    #[test]
    fn the_dpad_stops_at_what_shows_of_the_open_windows() {
        use nostalre_ui::context::UiContext;
        use nostalre_ui::test_support::test_frame;
        let (under, over, hotbar) = (WidgetId(100), WidgetId(200), WidgetId(300));
        let mut state = StateCache::new();
        let mut ctx = UiContext::new(800.0, 600.0);
        let mut ui = test_frame(&mut ctx, &mut state);
        ui.window_at(under, 200.0, 200.0, 10.0, 0.0, 0.0);
        ui.interact(under, Rect::new(0.0, 0.0, 200.0, 200.0));
        ui.interact(WidgetId(101), Rect::new(10.0, 10.0, 20.0, 20.0));
        ui.interact(WidgetId(102), Rect::new(150.0, 150.0, 20.0, 20.0));
        ui.window_at(over, 200.0, 200.0, 10.0, 120.0, 120.0);
        ui.interact(WidgetId(201), Rect::new(130.0, 200.0, 20.0, 20.0));
        ui.window_at(hotbar, 200.0, 50.0, 10.0, 0.0, 500.0);
        ui.interact(WidgetId(301), Rect::new(0.0, 500.0, 20.0, 20.0));
        drop(ui);
        let xs = |ctx: &UiContext, state: &StateCache| -> Vec<f32> {
            let spots = walkable(&ctx.spots, &[under, over], state);
            spots.iter().map(|r| r.x).collect()
        };
        assert_eq!(xs(&ctx, &state), [10.0, 130.0]);

        let mut ui = test_frame(&mut ctx, &mut state);
        ui.window_at(under, 200.0, 200.0, 10.0, 0.0, 0.0);
        ui.interact(WidgetId(101), Rect::new(10.0, 10.0, 20.0, 20.0));
        ui.begin_popup_layer(Rect::new(40.0, 10.0, 50.0, 50.0));
        ui.interact(WidgetId(103), Rect::new(40.0, 10.0, 50.0, 20.0));
        ui.end_popup_layer();
        drop(ui);
        assert_eq!(xs(&ctx, &state), [40.0]);

        // the level-up buttons float over the windows and hold nothing
        let mut ui = test_frame(&mut ctx, &mut state);
        ui.window_at(under, 200.0, 200.0, 10.0, 0.0, 0.0);
        ui.interact(WidgetId(101), Rect::new(10.0, 10.0, 20.0, 20.0));
        ui.window_at(hotbar, 200.0, 50.0, 10.0, 0.0, 500.0);
        ui.begin_floating_layer(Rect::new(300.0, 10.0, 50.0, 50.0));
        ui.interact(WidgetId(104), Rect::new(300.0, 10.0, 50.0, 50.0));
        ui.end_popup_layer();
        drop(ui);
        assert_eq!(xs(&ctx, &state), [10.0]);
    }
}
