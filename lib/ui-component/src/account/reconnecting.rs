//! The connection was lost in the game and the client goes back in by itself: what it is doing, and the way out.
use super::draw_background;
use crate::game::panel::{self, BAR_GAP, BAR_H, Button, PAD, Press};
use crate::hud::style;
use nostalre_ui::draw::TexturePath;
use nostalre_ui::frame::{UiFrame, WidgetId};
use nostalre_ui::rect::Rect;

const PANEL_ID: WidgetId = WidgetId(7310);
const LEAVE_ID: WidgetId = WidgetId(7311);
const TITLE: &str = "Connection lost";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconnectView {
    /// What happens now
    pub line: String,
    pub note: String,
    /// The Leave button takes a press
    pub can_leave: bool,
}

/// Returns whether the player leaves: the button, Escape (Android's Back) or a controller's B
pub fn draw_reconnecting(
    ui: &mut UiFrame,
    texture: Option<TexturePath>,
    view: &ReconnectView,
) -> bool {
    draw_background(ui, texture);
    let line = style::line(ui);
    let note = style::wrap(ui, &view.note, panel::width(ui) - 2.0 * PAD);
    let text_h = (2 + note.len()) as f32 * line + PAD / 2.0;
    let r = panel::frame(
        ui,
        PANEL_ID,
        panel::at_bottom(ui, text_h + BAR_GAP + BAR_H + 2.0 * PAD),
    );
    // no dialog of the game's: its keys are read here
    ui.ctx.panel_up = false;
    let mut y = r.y;
    let baseline = style::baseline(ui, y);
    style::text_bold(ui, r.x, baseline, TITLE, style::WARN);
    y += line + PAD / 2.0;
    let baseline = style::baseline(ui, y);
    let doing = style::fit(ui, &view.line, r.w);
    style::text(ui, r.x, baseline, &doing, style::TEXT);
    for text in &note {
        y += line;
        let baseline = style::baseline(ui, y);
        style::text(ui, r.x, baseline, text, style::DIM);
    }
    let button = Button {
        off: !view.can_leave,
        ..Button::new(LEAVE_ID, Press::Cancel, "Leave")
    };
    let w = 180.0_f32.min(r.w);
    let place = Rect::new(r.x + r.w - w, r.y + r.h - BAR_H, w, BAR_H);
    let pressed = panel::button(ui, place, &button);
    view.can_leave && (pressed || ui.ctx.key_escape)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::layouts::SCREENS;
    use nostalre_ui::context::UiContext;
    use nostalre_ui::layout_check::{Shot, atlas_at};
    use nostalre_ui::state::StateCache;
    use nostalre_ui::test_support::frame_at;

    fn view() -> ReconnectView {
        ReconnectView {
            line: "Going back in as Celestial Valkyrie Nova…".into(),
            note: "No luck for 12 min. Leave and start again from the first screen: that restarts the servers."
                .into(),
            can_leave: true,
        }
    }

    #[test]
    fn it_fits_and_the_button_leaves() {
        for (w, h, dpi) in SCREENS {
            let atlas = atlas_at(dpi);
            let mut ctx = UiContext::new(w, h);
            ctx.pad_labels = true;
            let mut state = StateCache::new();
            let mut leave = None;
            for _ in 0..2 {
                let mut ui = frame_at(&mut ctx, &mut state, atlas);
                assert!(!draw_reconnecting(&mut ui, None, &view()));
                let shot = Shot::take(ui, atlas);
                shot.check(&format!("reconnecting-{}x{}", w as u32, h as u32));
                leave = shot.widget(LEAVE_ID);
            }
            let leave = leave.expect("the button is drawn");
            assert!(leave.w >= 100.0 && leave.h >= 36.0, "a thumb's size");
            (ctx.mouse_x, ctx.mouse_y) = (leave.x + 10.0, leave.y + 10.0);
            ctx.mouse_clicked = true;
            let mut ui = frame_at(&mut ctx, &mut state, atlas);
            assert!(draw_reconnecting(&mut ui, None, &view()), "{w}x{h}");
        }
    }

    #[test]
    fn back_leaves_once_the_screen_was_seen() {
        let (w, h, dpi) = SCREENS[1];
        let atlas = atlas_at(dpi);
        let mut ctx = UiContext::new(w, h);
        let mut state = StateCache::new();
        ctx.key_escape = true;
        let mut early = view();
        early.can_leave = false;
        let mut ui = frame_at(&mut ctx, &mut state, atlas);
        assert!(!draw_reconnecting(&mut ui, None, &early));
        assert!(!ui.ctx.panel_up, "the game's keys do not go to it");
        assert!(draw_reconnecting(&mut ui, None, &view()));
    }
}
