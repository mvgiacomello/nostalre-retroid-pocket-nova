//! The dialogs of the frameless HUD: large dark panels a thumb can press and a controller can read, in place of
//! kRO's small windows. NPC talk, shops, the storage and the amount questions draw with these pieces while
//! `UiContext::frameless` is set.
use crate::helper::format::format_thousands;
use crate::helper::key_pick::KeyPick;
use crate::hud::{forge, style};
use nostalre_ui::draw::{self, DrawCall, TextureRef};
use nostalre_ui::frame::{Response, UiFrame, WidgetId, WindowOrder};
use nostalre_ui::rect::Rect;
use std::borrow::Cow;

/// A row to press: a choice, an item. The menu's own height
pub(crate) const ROW_H: f32 = 36.0;
pub(crate) const PAD: f32 = 16.0;
/// The buttons along a panel's bottom, and the room above them
pub(crate) const BAR_H: f32 = 40.0;
pub(crate) const BAR_GAP: f32 = 10.0;
/// Between a panel and the screen's edge
pub(crate) const EDGE: f32 = 12.0;
const ICON: f32 = 24.0;
/// An item row's icon and name, from its left: the highlight's caret stands before them
const ICON_X: f32 = 22.0;
pub(crate) const NAME_X: f32 = 52.0;
/// The arrows beside a list or a text that goes on
pub(crate) const ARROWS_W: f32 = 40.0;
const MAX_W: f32 = 860.0;
const CHOICES_W: f32 = 320.0;
const BACK: [f32; 4] = style::shade(0.96);
const RING: [f32; 4] = style::faded(style::ACCENT, 0.3);
const RADIUS: f32 = 10.0;
const BUTTON_GAP: f32 = 10.0;
const CAP_GAP: f32 = 8.0;

/// What the player presses for a button, besides the button itself
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Press {
    /// Enter, a controller's A
    Confirm,
    /// Escape, a controller's B
    Cancel,
    /// A controller's Start
    Start,
    /// Page Up and Page Down, L1 and R1
    Tabs,
    /// X, on a keyboard too
    Swap,
}

impl Press {
    /// As the player's hands know it; `None` when this one has no key without a controller
    pub fn cap(self, ui: &UiFrame) -> Option<Cow<'static, str>> {
        let pad = &ui.ctx.pad_caps;
        Some(match (self, ui.ctx.pad_labels) {
            (Self::Confirm, true) => pad.a.into(),
            (Self::Cancel, true) => pad.b.into(),
            (Self::Start, true) => pad.start.into(),
            (Self::Swap, true) => pad.x.into(),
            (Self::Swap, false) => "X".into(),
            (Self::Tabs, true) => format!("{} {}", pad.l1, pad.r1).into(),
            (Self::Confirm, false) => "Enter".into(),
            (Self::Cancel, false) if crate::menu::HANDHELD => "Back".into(),
            (Self::Cancel, false) => "Esc".into(),
            (Self::Tabs, false) => "PgUp PgDn".into(),
            (Self::Start, false) => return None,
        })
    }
}

pub(crate) struct Button<'a> {
    pub id: WidgetId,
    pub press: Option<Press>,
    pub label: &'a str,
    /// Where the keys are
    pub picked: bool,
    /// Drawn faint, and not to be pressed
    pub off: bool,
}

impl<'a> Button<'a> {
    pub fn new(id: WidgetId, press: Press, label: &'a str) -> Self {
        Self {
            id,
            press: Some(press),
            label,
            picked: false,
            off: false,
        }
    }
}

/// A panel's width on this screen
pub(crate) fn width(ui: &UiFrame) -> f32 {
    (ui.ctx.screen_width * 0.9).min(MAX_W).floor()
}

/// A panel at the bottom of the screen, `h` high
pub(crate) fn at_bottom(ui: &UiFrame, h: f32) -> Rect {
    let w = width(ui);
    let x = ((ui.ctx.screen_width - w) / 2.0).floor();
    Rect::new(x, ui.ctx.screen_height - EDGE - h, w, h)
}

/// The panel itself, over every window; returns the room inside its edges
pub(crate) fn frame(ui: &mut UiFrame, id: WidgetId, r: Rect) -> Rect {
    ui.ctx.panel_up = true;
    ui.ensure_in_z_order_with(id, WindowOrder::Foreground);
    // the hotbar it covers may have been pressed since it was last open: its taps would be the hotbar's
    if ui.window_opens(id) {
        ui.bring_to_front(id);
    }
    ui.window_fixed(id, r.w, r.h, r.x, r.y);
    ui.interact(id, r);
    if forge::chosen(ui) {
        forge::panel(ui, r);
    } else {
        style::push_white(ui, draw::rounded_rect(r.x, r.y, r.w, r.h, RADIUS, RING));
        let back = draw::rounded_rect(
            r.x + 1.0,
            r.y + 1.0,
            r.w - 2.0,
            r.h - 2.0,
            RADIUS - 1.0,
            BACK,
        );
        style::push_white(ui, back);
    }
    Rect::new(r.x + PAD, r.y + PAD, r.w - 2.0 * PAD, r.h - 2.0 * PAD)
}

/// One button: its key's cap, its label. Returns whether it was pressed
pub(crate) fn button(ui: &mut UiFrame, r: Rect, b: &Button) -> bool {
    let resp = ui.interact(b.id, r);
    if resp.hovered() && !b.off {
        ui.any_interactive_hovered = true;
    }
    let forged = forge::chosen(ui);
    if forged {
        let hot = b.picked || resp.hovered() && !b.off;
        forge::button_ground(ui, r, hot, b.off);
    } else if b.picked {
        let ring = draw::rounded_rect(
            r.x - 2.0,
            r.y - 2.0,
            r.w + 4.0,
            r.h + 4.0,
            7.0,
            style::ACCENT,
        );
        style::push_white(ui, ring);
    }
    if !forged {
        style::slot(ui, r, resp.hovered() && !b.off);
    }
    let cap = b.press.and_then(|p| p.cap(ui));
    let cap_w = cap
        .as_ref()
        .map_or(0.0, |cap| style::key_cap_width(ui, cap) + CAP_GAP);
    let label = style::fit(ui, b.label, r.w - cap_w - 12.0);
    let w = cap_w + style::measure(ui, &label);
    let x = r.x + ((r.w - w) / 2.0).floor();
    let top = r.y + ((r.h - style::line(ui)) / 2.0).floor();
    if let Some(cap) = &cap {
        style::key_cap(ui, x, top, cap);
    }
    let color = if b.off { style::DIM_MORE } else { style::TEXT };
    style::text(ui, x + cap_w, style::baseline(ui, top), &label, color);
    resp.clicked() && !b.off
}

/// Buttons side by side over the whole of `r`; returns the one pressed
pub(crate) fn bar(ui: &mut UiFrame, r: Rect, buttons: &[Button]) -> Option<usize> {
    let n = buttons.len() as f32;
    let w = ((r.w - (n - 1.0) * BUTTON_GAP) / n).floor();
    let mut pressed = None;
    for (i, b) in buttons.iter().enumerate() {
        let rect = Rect::new(r.x + i as f32 * (w + BUTTON_GAP), r.y, w, r.h);
        if button(ui, rect, b) {
            pressed = Some(i);
        }
    }
    pressed
}

/// A row of a list, lit where the keys are
pub(crate) fn row(ui: &mut UiFrame, id: WidgetId, r: Rect, picked: bool) -> Response {
    let resp = ui.interact(id, r);
    if resp.hovered() {
        ui.any_interactive_hovered = true;
    }
    if picked {
        style::highlight(ui, r);
    }
    resp
}

/// A short list of choices in the middle of the screen: what it is about, a row for each and, with a controller, the
/// buttons that press them. The D-pad moves `pick`, A or a tap takes a choice; returns the one taken
pub(crate) fn choices(
    ui: &mut UiFrame,
    id: WidgetId,
    (title, about): (&str, Option<&str>),
    rows: &[(WidgetId, &str)],
    pick: &mut KeyPick,
    hints: &[(&str, &str)],
) -> Option<usize> {
    const HINT_GAP: f32 = 10.0;
    let line = style::line(ui);
    let w = CHOICES_W.min(width(ui));
    let about = about.map_or(Vec::new(), |t| style::wrap(ui, t, w - 2.0 * PAD));
    let hints = if ui.ctx.pad_labels { hints } else { &[] };
    let hints_h = if hints.is_empty() {
        0.0
    } else {
        BAR_GAP + line
    };
    let top_h = line * (1 + about.len()) as f32 + BAR_GAP;
    let h = 2.0 * PAD + top_h + rows.len() as f32 * ROW_H + hints_h;
    let x = ((ui.ctx.screen_width - w) / 2.0).floor();
    let y = ((ui.ctx.screen_height - h) / 2.0).floor();
    let mut taken = pick.keys(ui, rows.len(), 0);
    let inner = frame(ui, id, Rect::new(x, y, w, h));

    let baseline = style::baseline(ui, inner.y);
    style::text_bold(ui, inner.x, baseline, title, style::TEXT);
    for (i, text) in about.iter().enumerate() {
        let baseline = style::baseline(ui, inner.y + (i + 1) as f32 * line);
        style::text(ui, inner.x, baseline, text, style::DIM);
    }
    let shown = pick.at().filter(|_| pick.shows(ui));
    for (i, &(row_id, label)) in rows.iter().enumerate() {
        let r = Rect::new(inner.x, inner.y + top_h + i as f32 * ROW_H, inner.w, ROW_H);
        if row(ui, row_id, r, shown == Some(i)).clicked() {
            taken = Some(i);
        }
        let baseline = row_baseline(ui, r);
        style::text(ui, r.x + ICON_X, baseline, label, style::TEXT);
    }
    let mut hint_x = inner.x;
    let hint_y = inner.y + inner.h - line;
    for (cap, what) in hints {
        style::key_cap(ui, hint_x, hint_y, cap);
        hint_x += style::key_cap_width(ui, cap) + CAP_GAP;
        let baseline = style::baseline(ui, hint_y);
        style::text(ui, hint_x, baseline, what, style::DIM);
        hint_x += style::measure(ui, what) + HINT_GAP;
    }
    taken
}

/// The baseline of a line of text in the middle of a row
pub(crate) fn row_baseline(ui: &UiFrame, r: Rect) -> f32 {
    style::baseline(ui, r.y + ((r.h - style::line(ui)) / 2.0).floor())
}

/// The arrows down the side `r` of what does not fit: each pressed moves it that way. Returns the step
pub(crate) fn arrows(
    ui: &mut UiFrame,
    r: Rect,
    (up_id, down_id): (WidgetId, WidgetId),
    (up, down): (bool, bool),
) -> isize {
    if !up && !down {
        return 0;
    }
    let half = (r.h / 2.0).floor();
    let h = half.min(ROW_H + 8.0);
    let mut step = 0;
    for (id, on, y, points_up, by) in [
        (up_id, up, r.y, true, -1),
        (down_id, down, r.y + r.h - h, false, 1),
    ] {
        let rect = Rect::new(r.x, y, r.w, h);
        let resp = ui.interact(id, rect);
        let color = if on { style::ACCENT } else { style::DIM_MORE };
        let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        style::arrow(ui, cx, cy, 12.0, points_up, color);
        if on && resp.clicked() {
            step = by;
        }
    }
    step
}

/// Scrolls a column by `wheel` and by its arrows, `total` lines with `rows` in sight; returns the width its rows
/// have beside them
pub(crate) fn scrolled(
    ui: &mut UiFrame,
    r: Rect,
    ids: (WidgetId, WidgetId),
    wheel: isize,
    offset: &mut usize,
    total: usize,
    rows: usize,
) -> f32 {
    let last = total.saturating_sub(rows);
    let at = (*offset).min(last);
    let mut step = wheel;
    let mut w = r.w;
    if last > 0 {
        w -= ARROWS_W;
        let side = Rect::new(r.x + w, r.y, ARROWS_W, r.h);
        step += arrows(ui, side, ids, (at > 0, at < last));
    }
    *offset = at.saturating_add_signed(step).min(last);
    w
}

/// An item's row up to `right`: its icon (greyed while unidentified), its name cut to fit and how many
pub(crate) fn item(
    ui: &mut UiFrame,
    r: Rect,
    (icon, identified): (Option<String>, bool),
    name: &str,
    count: Option<i64>,
    right: f32,
) {
    if let Some(path) = icon {
        let y = r.y + ((r.h - ICON) / 2.0).floor();
        let shade = if identified { 1.0 } else { 0.67 };
        let tint = [shade, shade, shade, 1.0];
        let (v, i) = draw::quad_vertices(r.x + ICON_X, y, ICON, ICON, tint);
        ui.draw_calls.push(DrawCall {
            vertices: v.into(),
            indices: i.into(),
            texture: TextureRef::Named(path.into()),
        });
    }
    let baseline = row_baseline(ui, r);
    let count = count.map(|n| format!("x{}", format_thousands(n)));
    let count_w = count.as_ref().map_or(0.0, |c| style::measure(ui, c) + 6.0);
    let x = r.x + NAME_X;
    let name = style::fit(ui, name, right - count_w - x);
    let color = if identified { style::TEXT } else { style::DIM };
    style::text(ui, x, baseline, &name, color);
    if let Some(count) = count {
        let x = x + style::measure(ui, &name) + 6.0;
        style::text(ui, x, baseline, &count, style::DIM);
    }
}

/// NPC scripts colour text for kRO's white window: black there is the plain text here, and what is too dark to
/// read on the panel is lightened, its hue kept
pub(crate) fn readable(color: [f32; 4]) -> [f32; 4] {
    const ENOUGH: f32 = 0.55;
    let [r, g, b, a] = color;
    if r.max(g).max(b) < 0.15 {
        return [style::TEXT[0], style::TEXT[1], style::TEXT[2], a];
    }
    let luma = 0.299 * r + 0.587 * g + 0.114 * b;
    if luma >= ENOUGH {
        return color;
    }
    let to_white = (ENOUGH - luma) / (1.0 - luma);
    let lift = |c: f32| c + (1.0 - c) * to_white;
    [lift(r), lift(g), lift(b), a]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scripts_dark_colours_can_be_read_on_the_panel() {
        let luma = |c: [f32; 4]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        assert_eq!(readable([0.0, 0.0, 0.0, 1.0]), style::TEXT);
        let blue = readable([0.0, 0.0, 1.0, 1.0]);
        assert!(luma(blue) > 0.54 && blue[2] > blue[0], "{blue:?}");
        // a light one stays as the script has it
        let gold = [1.0, 0.85, 0.3, 1.0];
        assert_eq!(readable(gold), gold);
    }
}
