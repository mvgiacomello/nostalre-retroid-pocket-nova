//! Touch screens (Android): one finger drives the mouse the client is built around. Down presses the left
//! button where the finger lands, moving drags the cursor, lifting releases. Other fingers, and a finger that
//! lands on an on-screen control (the HUD's stick and buttons read the fingers themselves), are not the mouse.
//! The press waits one frame after the cursor jumps there: the UI must see the finger over a button (the
//! HUD's menu line) before the press, or the world takes the tap as a walk. What the finger does meanwhile
//! waits behind the press, in order, so the press lands where the finger did.
//! A finger that lands on a list (`UiContext::scroll_areas`) presses nothing until it shows what it wants: moved up
//! or down it drags the list, sideways it is the mouse from where it landed (a slider), lifted in place it is a tap.
//! Android's Back key stands in for Escape.

use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, Touch, TouchPhase, WindowEvent};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};

/// A handheld's screen, or a desktop checking its controls (NOSTALRE_TOUCH_CONTROLS=1)
pub(crate) fn has_screen() -> bool {
    cfg!(target_os = "android") || std::env::var("NOSTALRE_TOUCH_CONTROLS").is_ok_and(|v| v == "1")
}

/// Android's Back (button or gesture) as Escape: it closes windows and opens the game menu, like the original
/// client's Escape. Other events pass through.
pub(crate) fn back_as_escape(event: WindowEvent) -> WindowEvent {
    match event {
        WindowEvent::KeyboardInput {
            device_id,
            mut event,
            is_synthetic,
        } if event.logical_key == Key::Named(NamedKey::BrowserBack) => {
            event.logical_key = Key::Named(NamedKey::Escape);
            event.physical_key = PhysicalKey::Code(KeyCode::Escape);
            WindowEvent::KeyboardInput {
                device_id,
                event,
                is_synthetic,
            }
        }
        other => other,
    }
}

/// What a finger landed on
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Landed {
    /// An on-screen control, which reads the finger itself
    Control,
    /// A list that scrolls
    List,
    Elsewhere,
}

/// The finger on a list, before it is the mouse's
struct OnList {
    from: PhysicalPosition<f64>,
    /// Where it last dragged the list from; none until it has moved enough to drag
    dragged: Option<f64>,
}

#[derive(Default)]
pub(crate) struct TouchMouse {
    finger: Option<u64>,
    list: Option<OnList>,
    /// How far up the list was dragged and nobody took yet, in pixels
    scrolled: f64,
    /// The press (and a release right behind it) of a finger that just landed, held for a frame
    waiting: Vec<WindowEvent>,
    /// What waited a frame: sent at the next frame's start
    ready: Vec<WindowEvent>,
}

impl TouchMouse {
    /// `landed`: what is under the finger, which counts as it lands; `slop`: the pixels a finger on a list moves
    /// before it is a drag, not a tap
    pub(crate) fn translate(
        &mut self,
        touch: Touch,
        landed: Landed,
        slop: f64,
    ) -> Vec<WindowEvent> {
        let Touch {
            device_id,
            phase,
            location: position,
            id,
            ..
        } = touch;
        let moved = WindowEvent::CursorMoved {
            device_id,
            position,
        };
        let button = |state| WindowEvent::MouseInput {
            device_id,
            state,
            button: MouseButton::Left,
        };
        match phase {
            TouchPhase::Started if self.finger.is_none() && landed != Landed::Control => {
                self.finger = Some(id);
                if landed == Landed::List {
                    self.list = Some(OnList {
                        from: position,
                        dragged: None,
                    });
                    return vec![moved];
                }
                self.waiting.push(button(ElementState::Pressed));
                vec![moved]
            }
            TouchPhase::Moved if self.finger == Some(id) && self.list.is_some() => {
                let list = self.list.as_mut().expect("just checked");
                let (dx, dy) = (position.x - list.from.x, position.y - list.from.y);
                if let Some(last) = &mut list.dragged {
                    self.scrolled += *last - position.y;
                    *last = position.y;
                } else if dy.abs() > slop && dy.abs() >= dx.abs() {
                    // from here on, so the list does not jump by the slop
                    list.dragged = Some(position.y);
                } else if dx.abs() > slop {
                    self.list = None;
                    self.waiting.push(button(ElementState::Pressed));
                    return self.behind_press(vec![moved]);
                }
                Vec::new()
            }
            TouchPhase::Moved if self.finger == Some(id) => self.behind_press(vec![moved]),
            TouchPhase::Ended | TouchPhase::Cancelled if self.finger == Some(id) => {
                self.finger = None;
                if let Some(list) = self.list.take() {
                    if list.dragged.is_none() && phase == TouchPhase::Ended {
                        self.waiting.extend([
                            button(ElementState::Pressed),
                            button(ElementState::Released),
                        ]);
                    }
                    return Vec::new();
                }
                self.behind_press(vec![moved, button(ElementState::Released)])
            }
            _ => Vec::new(),
        }
    }

    /// A finger is the mouse, or what it did still waits to be sent
    pub(crate) fn is_busy(&self) -> bool {
        self.finger.is_some() || !self.waiting.is_empty() || !self.ready.is_empty()
    }

    /// How far up the finger dragged the list since last asked, in pixels
    pub(crate) fn take_scrolled(&mut self) -> f64 {
        std::mem::take(&mut self.scrolled)
    }

    /// `events` now, or queued behind a press still waiting
    fn behind_press(&mut self, events: Vec<WindowEvent>) -> Vec<WindowEvent> {
        if self.waiting.is_empty() && self.ready.is_empty() {
            events
        } else {
            self.waiting.extend(events);
            Vec::new()
        }
    }

    /// At a frame's start: the presses that have waited a frame
    pub(crate) fn frame(&mut self) -> Vec<WindowEvent> {
        let due = std::mem::take(&mut self.ready);
        self.ready = std::mem::take(&mut self.waiting);
        due
    }
}

#[cfg(test)]
mod tests {
    use super::{Landed, TouchMouse};
    use winit::dpi::PhysicalPosition;
    use winit::event::{DeviceId, ElementState, Force, Touch, TouchPhase, WindowEvent};

    fn touch(id: u64, phase: TouchPhase, x: f64) -> Touch {
        let device_id = DeviceId::dummy();
        Touch {
            device_id,
            phase,
            location: PhysicalPosition::new(x, 10.0),
            force: None::<Force>,
            id,
        }
    }

    fn summary(events: &[WindowEvent]) -> Vec<String> {
        events
            .iter()
            .map(|e| match e {
                WindowEvent::CursorMoved { position, .. } => format!("move {}", position.x),
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    ..
                } => "press".into(),
                WindowEvent::MouseInput {
                    state: ElementState::Released,
                    ..
                } => "release".into(),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn one_finger_is_the_left_button_pressed_a_frame_after_it_lands() {
        let mut mouse = TouchMouse::default();
        assert_eq!(
            summary(&mouse.translate(touch(1, TouchPhase::Started, 5.0), Landed::Elsewhere, 10.0)),
            ["move 5"]
        );
        // the frame that sees the cursor there, then the press
        assert!(mouse.frame().is_empty());
        assert_eq!(summary(&mouse.frame()), ["press"]);
        assert_eq!(
            summary(&mouse.translate(touch(1, TouchPhase::Moved, 7.0), Landed::Elsewhere, 10.0)),
            ["move 7"]
        );
        assert_eq!(
            summary(&mouse.translate(touch(1, TouchPhase::Ended, 8.0), Landed::Elsewhere, 10.0)),
            ["move 8", "release"]
        );
    }

    #[test]
    fn a_quick_tap_releases_after_its_press() {
        let mut mouse = TouchMouse::default();
        mouse.translate(touch(1, TouchPhase::Started, 5.0), Landed::Elsewhere, 10.0);
        assert!(
            mouse
                .translate(touch(1, TouchPhase::Ended, 5.0), Landed::Elsewhere, 10.0)
                .is_empty()
        );
        assert!(mouse.frame().is_empty());
        assert_eq!(summary(&mouse.frame()), ["press", "move 5", "release"]);
    }

    #[test]
    fn a_finger_moving_before_its_press_presses_where_it_landed() {
        let mut mouse = TouchMouse::default();
        assert_eq!(
            summary(&mouse.translate(touch(1, TouchPhase::Started, 5.0), Landed::Elsewhere, 10.0)),
            ["move 5"]
        );
        assert!(
            mouse
                .translate(touch(1, TouchPhase::Moved, 9.0), Landed::Elsewhere, 10.0)
                .is_empty()
        );
        assert!(mouse.frame().is_empty());
        mouse.translate(touch(1, TouchPhase::Moved, 12.0), Landed::Elsewhere, 10.0);
        // the press, then the moves in order
        assert_eq!(summary(&mouse.frame()), ["press", "move 9"]);
        assert_eq!(summary(&mouse.frame()), ["move 12"]);
        assert_eq!(
            summary(&mouse.translate(touch(1, TouchPhase::Moved, 14.0), Landed::Elsewhere, 10.0)),
            ["move 14"]
        );
    }

    #[test]
    fn a_finger_on_a_control_is_not_the_mouse() {
        let mut mouse = TouchMouse::default();
        assert!(
            mouse
                .translate(touch(1, TouchPhase::Started, 5.0), Landed::Control, 10.0)
                .is_empty()
        );
        assert!(
            mouse
                .translate(touch(1, TouchPhase::Moved, 9.0), Landed::Elsewhere, 10.0)
                .is_empty()
        );
        // a finger elsewhere meanwhile still is
        assert!(
            !mouse
                .translate(touch(2, TouchPhase::Started, 50.0), Landed::Elsewhere, 10.0)
                .is_empty()
        );
        assert!(
            mouse
                .translate(touch(1, TouchPhase::Ended, 9.0), Landed::Elsewhere, 10.0)
                .is_empty()
        );
    }

    #[test]
    fn a_second_finger_is_ignored() {
        let mut mouse = TouchMouse::default();
        mouse.translate(touch(1, TouchPhase::Started, 5.0), Landed::Elsewhere, 10.0);
        mouse.frame();
        mouse.frame();
        assert!(
            mouse
                .translate(touch(2, TouchPhase::Started, 50.0), Landed::Elsewhere, 10.0)
                .is_empty()
        );
        assert!(
            mouse
                .translate(touch(2, TouchPhase::Ended, 50.0), Landed::Elsewhere, 10.0)
                .is_empty()
        );
        assert_eq!(
            summary(&mouse.translate(touch(1, TouchPhase::Ended, 6.0), Landed::Elsewhere, 10.0)),
            ["move 6", "release"]
        );
    }

    fn on_list(mouse: &mut TouchMouse, phase: TouchPhase, x: f64, y: f64) -> Vec<String> {
        let mut touch = touch(1, phase, x);
        touch.location.y = y;
        summary(&mouse.translate(touch, Landed::List, 10.0))
    }

    #[test]
    fn a_finger_drags_a_list_and_presses_nothing() {
        let mut mouse = TouchMouse::default();
        assert_eq!(
            on_list(&mut mouse, TouchPhase::Started, 50.0, 200.0),
            ["move 50"]
        );
        // a finger is never still: no drag yet
        assert!(on_list(&mut mouse, TouchPhase::Moved, 52.0, 194.0).is_empty());
        assert_eq!(mouse.take_scrolled(), 0.0);
        on_list(&mut mouse, TouchPhase::Moved, 52.0, 188.0);
        on_list(&mut mouse, TouchPhase::Moved, 90.0, 150.0);
        assert_eq!(mouse.take_scrolled(), 38.0);
        // and back down past where it began
        on_list(&mut mouse, TouchPhase::Moved, 90.0, 250.0);
        assert_eq!(mouse.take_scrolled(), -100.0);
        assert!(on_list(&mut mouse, TouchPhase::Ended, 90.0, 250.0).is_empty());
        for _ in 0..3 {
            assert!(mouse.frame().is_empty());
        }
    }

    #[test]
    fn a_tap_on_a_list_presses_when_it_lifts() {
        let mut mouse = TouchMouse::default();
        on_list(&mut mouse, TouchPhase::Started, 50.0, 200.0);
        assert!(mouse.frame().is_empty());
        assert!(mouse.frame().is_empty());
        on_list(&mut mouse, TouchPhase::Ended, 53.0, 204.0);
        assert!(mouse.frame().is_empty());
        assert_eq!(summary(&mouse.frame()), ["press", "release"]);
    }

    #[test]
    fn a_finger_going_sideways_on_a_list_is_the_mouse_from_where_it_landed() {
        let mut mouse = TouchMouse::default();
        on_list(&mut mouse, TouchPhase::Started, 50.0, 200.0);
        assert!(on_list(&mut mouse, TouchPhase::Moved, 70.0, 205.0).is_empty());
        assert!(mouse.frame().is_empty());
        assert_eq!(summary(&mouse.frame()), ["press", "move 70"]);
        assert_eq!(
            on_list(&mut mouse, TouchPhase::Moved, 80.0, 260.0),
            ["move 80"]
        );
        assert_eq!(mouse.take_scrolled(), 0.0);
        assert_eq!(
            on_list(&mut mouse, TouchPhase::Ended, 80.0, 260.0),
            ["move 80", "release"]
        );
    }

    /// Android takes the finger away (a system gesture): no tap where it was
    #[test]
    fn a_cancelled_finger_on_a_list_is_no_tap() {
        let mut mouse = TouchMouse::default();
        on_list(&mut mouse, TouchPhase::Started, 50.0, 200.0);
        on_list(&mut mouse, TouchPhase::Cancelled, 50.0, 200.0);
        mouse.frame();
        assert!(mouse.frame().is_empty());
    }
}
