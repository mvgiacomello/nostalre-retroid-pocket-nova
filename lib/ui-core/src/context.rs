use crate::key_layout::KeyLabels;
use crate::rect::Rect;
use crate::spots::Spot;
use nostalre_renderer::ui_theme::ThemeArt;
use std::sync::Arc;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};

pub use winit::keyboard::KeyCode as PhysicalKeyCode;

pub const DOUBLE_CLICK_THRESHOLD_MS: u128 = 400;
pub const DOUBLE_CLICK_DISTANCE: f32 = 5.0;

/// A finger on a touch screen, in UI units: the on-screen controls read these, several at once
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finger {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    /// Landed since the last frame
    pub landed: bool,
    /// Lifted since the last frame: still seen this frame, so a quick tap is not lost
    pub lifted: bool,
}

/// The controller buttons the hints name, as the player's pad has them: the physical button that does each
/// in-game button's job after the Controller page's remapping. Standard: each its own name
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadCaps {
    pub a: &'static str,
    pub b: &'static str,
    pub x: &'static str,
    pub y: &'static str,
    pub l1: &'static str,
    pub r1: &'static str,
    pub start: &'static str,
    /// Where y, x, b and a are on the controller, each right and down from the middle of the four
    pub places: [(i8, i8); 4],
}

impl Default for PadCaps {
    fn default() -> Self {
        Self {
            a: "A",
            b: "B",
            x: "X",
            y: "Y",
            l1: "L1",
            r1: "R1",
            start: "Start",
            places: [(0, -1), (-1, 0), (1, 0), (0, 1)],
        }
    }
}

/// The pointer while nothing points: off the screen, whose corner has a window (kRO's basic info), however far the
/// on-screen keyboard lifts the UI
const POINTS_NOWHERE: (f32, f32) = (-1e6, -1e6);

/// Between a text field and the on-screen keyboard under it
const KEYBOARD_GAP: f32 = 6.0;

pub struct UiContext {
    pub screen_width: f32,
    pub screen_height: f32,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub mouse_clicked: bool,
    /// A left press happened this frame, whoever acts on it. Never consumed,
    /// unlike [`Self::mouse_clicked`], so a press the world took still dismisses
    /// an open popup.
    pub mouse_pressed: bool,
    pub mouse_double_clicked: bool,
    pub mouse_down: bool,
    pub mouse_right_clicked: bool,
    pub typed_chars: Vec<char>,
    pub pressed_codes: Vec<KeyCode>,
    pub key_labels: KeyLabels,
    last_click_time: std::time::Instant,
    last_click_pos: (f32, f32),
    pub key_backspace: bool,
    pub key_enter: bool,
    pub key_tab: bool,
    pub key_escape: bool,
    pub key_left: bool,
    pub key_right: bool,
    pub key_delete: bool,
    pub key_up: bool,
    pub key_down: bool,
    pub key_f1: bool,
    pub key_f2: bool,
    pub key_f3: bool,
    pub key_f4: bool,
    pub key_f5: bool,
    pub key_f6: bool,
    pub key_f7: bool,
    pub key_f8: bool,
    pub key_f9: bool,
    pub key_f10: bool,
    pub key_f12: bool,
    pub ctrl_pressed: bool,
    pub shift_pressed: bool,
    pub alt_pressed: bool,
    pub scroll_delta: f32,
    pub dpi_scale: f32,
    pub now_ms: u64,
    /// When set, `UiFrame::window_account` locks account-flow windows to a fixed
    /// centered position instead of the draggable default. The game turns this on;
    /// the component dev tool leaves it off so those windows stay draggable.
    pub lock_account_windows: bool,
    /// The last key came from a controller: hints name its buttons (A, B, L1...) instead of the keyboard's
    pub pad_labels: bool,
    /// The HUD is the frameless one: dialogs draw as its large panels, not kRO's small windows
    pub frameless: bool,
    /// The art of the look the frameless HUD's windows have, for those that have one; `None` is the plain look
    pub theme: Option<Arc<ThemeArt>>,
    /// One of those panels was drawn, last frame while this one's keys are read: a controller's buttons are its
    /// keys, and a finger on it is not the touch controls'
    pub panel_up: bool,
    /// Rows the controller's right stick scrolls this frame while the menu is open, down positive: the menu's
    /// text that scrolls takes them (`UiFrame::take_pad_scroll`)
    pub pad_scroll: i32,
    /// The controller asked what the picked line of a dialog's list is, as a right click on it does
    pub pad_info: bool,
    /// What those hints call each button
    pub pad_caps: PadCaps,
    /// The fingers on the screen
    pub fingers: Vec<Finger>,
    /// The widgets the last frame drew, for a controller's D-pad (`UiFrame::spot`)
    pub spots: Vec<Spot>,
    /// The lists the last frame drew that a finger drags (`UiFrame::take_drag`): one landing there waits to
    /// see whether it drags before it presses
    pub scroll_areas: Vec<Rect>,
    /// How far a finger dragged the list under the cursor up, in UI units, and the list has not moved yet
    pub drag_scroll: f32,
    /// The part of the screen's bottom the on-screen keyboard covers, in UI units
    pub keyboard_h: f32,
    /// How far the UI is drawn up so that the field being typed into stands clear of that keyboard. The pointer and the
    /// fingers are where they point in the UI, the lift included
    lift: f32,
}

impl UiContext {
    pub fn new(screen_width: f32, screen_height: f32) -> Self {
        Self {
            screen_width,
            screen_height,
            // until something moves it
            mouse_x: POINTS_NOWHERE.0,
            mouse_y: POINTS_NOWHERE.1,
            mouse_clicked: false,
            mouse_pressed: false,
            mouse_double_clicked: false,
            mouse_down: false,
            mouse_right_clicked: false,
            typed_chars: Vec::new(),
            pressed_codes: Vec::new(),
            key_labels: KeyLabels::resolve(),
            last_click_time: std::time::Instant::now(),
            last_click_pos: (0.0, 0.0),
            now_ms: 0,
            key_backspace: false,
            key_enter: false,
            key_tab: false,
            key_escape: false,
            key_left: false,
            key_right: false,
            key_delete: false,
            key_up: false,
            key_down: false,
            key_f1: false,
            key_f2: false,
            key_f3: false,
            key_f4: false,
            key_f5: false,
            key_f6: false,
            key_f7: false,
            key_f8: false,
            key_f9: false,
            key_f10: false,
            key_f12: false,
            ctrl_pressed: false,
            shift_pressed: false,
            alt_pressed: false,
            scroll_delta: 0.0,
            dpi_scale: 1.0,
            lock_account_windows: false,
            pad_labels: false,
            frameless: false,
            theme: None,
            panel_up: false,
            pad_scroll: 0,
            pad_info: false,
            pad_caps: PadCaps::default(),
            fingers: Vec::new(),
            spots: Vec::new(),
            scroll_areas: Vec::new(),
            drag_scroll: 0.0,
            keyboard_h: 0.0,
            lift: 0.0,
        }
    }

    pub fn lift(&self) -> f32 {
        self.lift
    }

    /// What is typed is to end above this
    pub fn typing_bottom(&self) -> f32 {
        if self.keyboard_h > 0.0 {
            self.screen_height - self.keyboard_h - KEYBOARD_GAP
        } else {
            self.screen_height
        }
    }

    /// Lifts the UI for `field`, where the player types; without one it stands as ever
    pub(crate) fn lift_for(&mut self, field: Option<Rect>) {
        let lift = field.map_or(0.0, |f| {
            // never the field's own top off the screen
            let most = self.keyboard_h.min(f.y).max(0.0);
            (f.y + f.h - self.typing_bottom()).clamp(0.0, most)
        });
        let by = lift - std::mem::replace(&mut self.lift, lift);
        self.mouse_y += by;
        for finger in &mut self.fingers {
            finger.y += by;
        }
    }

    /// A finger landed, moved or lifted; returns where, in UI units
    pub fn handle_touch(&mut self, touch: &Touch) -> (f32, f32) {
        let (x, y) = (
            touch.location.x as f32 / self.dpi_scale,
            touch.location.y as f32 / self.dpi_scale + self.lift,
        );
        let landed = Finger {
            id: touch.id,
            x,
            y,
            landed: true,
            lifted: false,
        };
        let known = self.fingers.iter_mut().find(|f| f.id == touch.id);
        match (touch.phase, known) {
            (TouchPhase::Started, None) => self.fingers.push(landed),
            // the id came back within the frame: a new finger, not the lifted one
            (TouchPhase::Started, Some(f)) => *f = landed,
            (TouchPhase::Moved, Some(f)) => (f.x, f.y) = (x, y),
            (TouchPhase::Ended | TouchPhase::Cancelled, Some(f)) => {
                (f.x, f.y) = (x, y);
                f.lifted = true;
            }
            _ => {}
        }
        (x, y)
    }

    /// Nothing is pointed at until the pointer moves again: a controller took over from it
    pub fn put_pointer_away(&mut self) {
        (self.mouse_x, self.mouse_y) = POINTS_NOWHERE;
    }

    /// The window lost focus or the app was put away: no finger stays down
    pub fn clear_fingers(&mut self) {
        self.fingers.clear();
    }

    /// A key press was taken by something outside the UI (a key being rebound): the rest of the frame sees no
    /// key, no character
    pub fn forget_key_press(&mut self) {
        self.typed_chars.clear();
        self.pressed_codes.clear();
        self.key_backspace = false;
        self.key_enter = false;
        self.key_tab = false;
        self.key_escape = false;
        self.key_left = false;
        self.key_right = false;
        self.key_delete = false;
        self.key_up = false;
        self.key_down = false;
    }

    pub fn begin_frame(&mut self) {
        self.fingers.retain(|f| !f.lifted);
        for finger in &mut self.fingers {
            finger.landed = false;
        }
        self.mouse_clicked = false;
        self.mouse_pressed = false;
        self.mouse_double_clicked = false;
        self.mouse_right_clicked = false;
        self.pad_info = false;
        self.typed_chars.clear();
        self.pressed_codes.clear();
        self.key_backspace = false;
        self.key_enter = false;
        self.key_tab = false;
        self.key_escape = false;
        self.key_left = false;
        self.key_right = false;
        self.key_delete = false;
        self.key_up = false;
        self.key_down = false;
        self.key_f1 = false;
        self.key_f2 = false;
        self.key_f3 = false;
        self.key_f4 = false;
        self.key_f5 = false;
        self.key_f6 = false;
        self.key_f7 = false;
        self.key_f8 = false;
        self.key_f9 = false;
        self.key_f10 = false;
        self.key_f12 = false;
        self.scroll_delta = 0.0;
    }

    fn is_paste_chord(&self, event: &winit::event::KeyEvent) -> bool {
        let ctrl_v =
            self.ctrl_pressed && matches!(event.physical_key, PhysicalKey::Code(KeyCode::KeyV));
        let shift_insert =
            self.shift_pressed && matches!(event.physical_key, PhysicalKey::Code(KeyCode::Insert));
        ctrl_v || shift_insert
    }

    #[cfg(target_os = "android")]
    fn paste_from_clipboard(&mut self) {}

    #[cfg(not(target_os = "android"))]
    fn paste_from_clipboard(&mut self) {
        if let Ok(mut clipboard) = arboard::Clipboard::new()
            && let Ok(text) = clipboard.get_text()
        {
            self.inject_pasted_text(&text);
        }
    }

    pub fn inject_pasted_text(&mut self, text: &str) {
        for ch in text.chars() {
            if !ch.is_control() {
                self.typed_chars.push(ch);
            }
        }
    }

    pub fn handle_event(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_x = position.x as f32 / self.dpi_scale;
                self.mouse_y = position.y as f32 / self.dpi_scale + self.lift;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *button == MouseButton::Left {
                    match state {
                        ElementState::Pressed => {
                            let now = std::time::Instant::now();
                            let elapsed = now.duration_since(self.last_click_time).as_millis();
                            let dx = self.mouse_x - self.last_click_pos.0;
                            let dy = self.mouse_y - self.last_click_pos.1;
                            let dist = (dx * dx + dy * dy).sqrt();

                            self.mouse_clicked = true;
                            self.mouse_pressed = true;
                            self.mouse_down = true;

                            if elapsed < DOUBLE_CLICK_THRESHOLD_MS && dist < DOUBLE_CLICK_DISTANCE {
                                self.mouse_double_clicked = true;
                                // Reset so a third click doesn't count as another double
                                self.last_click_time = now - std::time::Duration::from_secs(1);
                            } else {
                                self.last_click_time = now;
                            }
                            self.last_click_pos = (self.mouse_x, self.mouse_y);
                        }
                        ElementState::Released => {
                            self.mouse_down = false;
                        }
                    }
                }
                if *button == MouseButton::Right && *state == ElementState::Pressed {
                    self.mouse_right_clicked = true;
                }
            }
            // a modifier let go while another window has focus never reports its release
            WindowEvent::Focused(false) => {
                self.fingers.clear();
                self.ctrl_pressed = false;
                self.shift_pressed = false;
                self.alt_pressed = false;
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.ctrl_pressed = modifiers.state().control_key();
                self.shift_pressed = modifiers.state().shift_key();
                self.alt_pressed = modifiers.state().alt_key();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if self.is_paste_chord(event) {
                        self.paste_from_clipboard();
                        return;
                    }
                    // Function keys are matched on the physical scancode, not the
                    // logical key: some keyboards/layouts deliver an Fn-remapped
                    // logical key for the upper F-row, which a NamedKey match
                    // silently misses.
                    if let PhysicalKey::Code(code) = event.physical_key {
                        self.pressed_codes.push(code);
                        match code {
                            KeyCode::F1 => self.key_f1 = true,
                            KeyCode::F2 => self.key_f2 = true,
                            KeyCode::F3 => self.key_f3 = true,
                            KeyCode::F4 => self.key_f4 = true,
                            KeyCode::F5 => self.key_f5 = true,
                            KeyCode::F6 => self.key_f6 = true,
                            KeyCode::F7 => self.key_f7 = true,
                            KeyCode::F8 => self.key_f8 = true,
                            KeyCode::F9 => self.key_f9 = true,
                            KeyCode::F10 => self.key_f10 = true,
                            KeyCode::F12 => self.key_f12 = true,
                            _ => {}
                        }
                    }
                    self.press_key(&event.logical_key, event.text.as_deref(), event.repeat);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.scroll_delta += match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(pos) => pos.y as f32 / 40.0,
                };
            }
            WindowEvent::Resized(size) => {
                self.screen_width = size.width as f32 / self.dpi_scale;
                self.screen_height = size.height as f32 / self.dpi_scale;
            }
            _ => {}
        }
    }

    /// A key went down, or repeats while held: what it does in the UI, and what it types
    fn press_key(&mut self, key: &Key, text: Option<&str>, repeat: bool) {
        match key {
            Key::Named(NamedKey::Backspace) => self.key_backspace = true,
            Key::Named(NamedKey::Enter) => self.key_enter = true,
            Key::Named(NamedKey::Tab) => self.key_tab = true,
            // a held Escape (Android's Back) closes one thing or opens the menu: its repeats would shut that again
            Key::Named(NamedKey::Escape) => self.key_escape |= !repeat,
            Key::Named(NamedKey::ArrowLeft) => self.key_left = true,
            Key::Named(NamedKey::ArrowRight) => self.key_right = true,
            Key::Named(NamedKey::Delete) => self.key_delete = true,
            Key::Named(NamedKey::ArrowUp) => self.key_up = true,
            Key::Named(NamedKey::ArrowDown) => self.key_down = true,
            Key::Named(NamedKey::Space) => self.typed_chars.push(' '),
            // Android maps Enter to a newline character, not the named key
            Key::Character(character) if matches!(character.as_str(), "\n" | "\r") => {
                self.key_enter = true
            }
            Key::Character(character) => {
                // Android's winit leaves `text` empty: the key's character is what was typed
                if let Some(text) = text.or(Some(character.as_str())) {
                    for ch in text.chars() {
                        if !ch.is_control() {
                            self.typed_chars.push(ch);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_input::TextInput;

    fn touch(id: u64, phase: TouchPhase, x: f64) -> Touch {
        Touch {
            device_id: winit::event::DeviceId::dummy(),
            phase,
            location: winit::dpi::PhysicalPosition::new(x, 10.0),
            force: None,
            id,
        }
    }

    #[test]
    fn a_tap_within_one_frame_is_seen_that_frame() {
        let mut ctx = UiContext::new(800.0, 600.0);
        ctx.dpi_scale = 2.0;
        assert_eq!(
            ctx.handle_touch(&touch(1, TouchPhase::Started, 40.0)),
            (20.0, 5.0)
        );
        ctx.handle_touch(&touch(1, TouchPhase::Ended, 40.0));
        assert!(matches!(ctx.fingers.as_slice(), [f] if f.landed && f.lifted));
        ctx.begin_frame();
        assert!(ctx.fingers.is_empty());
    }

    #[test]
    fn a_finger_stays_down_until_lifted_and_landed_once() {
        let mut ctx = UiContext::new(800.0, 600.0);
        ctx.handle_touch(&touch(1, TouchPhase::Started, 4.0));
        ctx.begin_frame();
        ctx.handle_touch(&touch(1, TouchPhase::Moved, 9.0));
        assert!(matches!(ctx.fingers.as_slice(), [f] if !f.landed && f.x == 9.0));
        ctx.handle_event(&WindowEvent::Focused(false));
        assert!(ctx.fingers.is_empty());
    }

    #[test]
    fn an_id_back_within_the_frame_is_a_new_finger() {
        let mut ctx = UiContext::new(800.0, 600.0);
        ctx.handle_touch(&touch(1, TouchPhase::Started, 4.0));
        ctx.handle_touch(&touch(1, TouchPhase::Ended, 4.0));
        ctx.handle_touch(&touch(1, TouchPhase::Started, 7.0));
        ctx.begin_frame();
        assert!(matches!(ctx.fingers.as_slice(), [f] if f.x == 7.0 && !f.lifted));
    }

    #[test]
    fn a_held_escape_is_one_press_and_a_held_backspace_goes_on() {
        let mut ctx = UiContext::new(800.0, 600.0);
        let escape = Key::Named(NamedKey::Escape);
        let backspace = Key::Named(NamedKey::Backspace);
        ctx.press_key(&escape, None, false);
        ctx.press_key(&escape, None, true);
        assert!(ctx.key_escape, "a repeat in the same frame keeps the press");
        ctx.begin_frame();
        ctx.press_key(&escape, None, true);
        ctx.press_key(&backspace, None, true);
        assert!(!ctx.key_escape);
        assert!(ctx.key_backspace);
    }

    #[test]
    fn a_forgotten_press_reaches_nothing() {
        let mut ctx = UiContext::new(800.0, 600.0);
        ctx.key_delete = true;
        ctx.key_tab = true;
        ctx.pressed_codes.push(KeyCode::PageDown);
        ctx.typed_chars.push('a');
        ctx.forget_key_press();
        assert!(!ctx.key_delete && !ctx.key_tab);
        assert!(ctx.pressed_codes.is_empty() && ctx.typed_chars.is_empty());
    }

    #[test]
    fn losing_focus_lets_go_of_the_modifiers() {
        let mut ctx = UiContext::new(800.0, 600.0);
        ctx.ctrl_pressed = true;
        ctx.alt_pressed = true;
        ctx.handle_event(&WindowEvent::Focused(false));
        assert!(!ctx.ctrl_pressed && !ctx.alt_pressed && !ctx.shift_pressed);
    }

    #[test]
    fn pasted_text_fills_focused_input_and_drops_newlines() {
        let mut ctx = UiContext::new(800.0, 600.0);
        ctx.inject_pasted_text("hello\nworld");

        let mut input = TextInput::new(100, false);
        input.process_keys(&ctx);

        assert_eq!(input.text, "helloworld");
        assert_eq!(input.cursor_pos, 10);
    }
}
