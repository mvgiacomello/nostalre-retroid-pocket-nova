//! The Dwarven Forge look: black iron, hammered brass and embers. Its pieces are painted
//! (`nostalre_renderer::ui_theme`); text and what moves are drawn here.
use super::style;
use crate::game::panel::Press;
use nostalre_ui::draw;
use nostalre_ui::frame::{UiFrame, WidgetId, WindowOrder};
use nostalre_ui::rect::Rect;
use nostalre_ui::theme_art::{self, picture, piece, size};

pub(crate) use nostalre_renderer::ui_theme::Piece;

const fn rgb(r: u8, g: u8, b: u8) -> [f32; 4] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

pub(crate) const TEXT: [f32; 4] = rgb(0xF0, 0xE4, 0xD2);
pub(crate) const QUIET: [f32; 4] = rgb(0xC4, 0xB4, 0xA0);
pub(crate) const AMBER: [f32; 4] = rgb(0xFF, 0xC1, 0x63);
pub(crate) const WARN: [f32; 4] = rgb(0xFF, 0x8A, 0x6A);
const EMBER: [f32; 4] = rgb(0xFF, 0x6A, 0x14);
const WHITE: [f32; 4] = [1.0; 4];

/// A name's letters, from their tops to their feet
#[derive(Clone, Copy)]
pub(crate) struct Metal([f32; 4], [f32; 4]);
pub(crate) const GOLD: Metal = Metal(rgb(0xFF, 0xF6, 0xDC), rgb(0xFF, 0xB2, 0x4A));
pub(crate) const ASH: Metal = Metal(rgb(0xE2, 0xDA, 0xCE), rgb(0x9C, 0x90, 0x82));
pub(crate) const BLOOD: Metal = Metal(rgb(0xFF, 0xD0, 0xBE), rgb(0xFF, 0x5A, 0x3C));

/// The frame's band: from its edge to the ground inside it, and room for what stands on that
pub(crate) const BAND: f32 = 28.0;
pub(crate) const PAD: f32 = 40.0;
/// How far the corners' irons stand out past the edge
pub(crate) const CORNER: f32 = 9.0;
pub(crate) const BUTTON_H: f32 = 44.0;
const CAP_GAP: f32 = 7.0;
/// The mask's chin lies this far under the frame's top edge
const CREST_OVER: f32 = 26.0;
/// One breath of the embers
const BREATH_MS: u64 = 2600;

/// Whether this frame draws the look: the frameless HUD, with the art loaded
pub(crate) fn chosen(ui: &UiFrame) -> bool {
    ui.ctx.frameless && ui.ctx.theme.is_some()
}

/// How far the mask stands above a window
pub(crate) fn crest_height(ui: &UiFrame) -> f32 {
    (size(ui, Piece::Crest).1 - CREST_OVER).max(0.0)
}

/// A window over everything, its embers alight, with the mask over it where there is room for that. What it holds
/// stands [`PAD`] inside `r`. The screen around it is its own too, as `back`: a tap there is not the world's
pub(crate) fn window(ui: &mut UiFrame, id: WidgetId, back: WidgetId, r: Rect, crest: bool) {
    ui.ctx.panel_up = true;
    ui.ensure_in_z_order_with(id, WindowOrder::Foreground);
    // each frame: the death menu and the menu come in front of it the first time they open
    ui.bring_to_front(id);
    let screen = Rect::new(0.0, 0.0, ui.ctx.screen_width, ui.ctx.screen_height);
    ui.enter_window(id, screen);
    ui.interact(back, screen);
    ui.interact(id, r);

    // the ground's edge lies under the band
    let under = BAND * 0.5;
    let ground = Rect::new(
        r.x + under,
        r.y + under,
        r.w - 2.0 * under,
        r.h - 2.0 * under,
    );
    piece(ui, Piece::Plate, ground, WHITE);
    piece(ui, Piece::FrameCold, r, WHITE);
    let turn = (ui.ctx.now_ms % BREATH_MS) as f32 / BREATH_MS as f32 * std::f32::consts::TAU;
    piece(
        ui,
        Piece::Frame,
        r,
        [1.0, 1.0, 1.0, 0.82 + 0.18 * turn.cos()],
    );
    if crest {
        let w = size(ui, Piece::Crest).0;
        let y = r.y - crest_height(ui);
        picture(ui, Piece::Crest, r.x + (r.w - w) / 2.0, y, WHITE);
    }
}

/// A name in the heavy letters, lit from above
pub(crate) fn title(ui: &mut UiFrame, x: f32, baseline: f32, content: &str, metal: Metal) {
    let before = ui.draw_calls.len();
    style::text_bold(ui, x, baseline, content, WHITE);
    if ui.draw_calls.len() == before {
        return;
    }
    let tall = ui.atlas.hud_ascent * 0.72;
    if let Some(letters) = ui.draw_calls.last_mut() {
        for v in letters.vertices.iter_mut() {
            let down = (1.0 - (baseline - v.position[1]) / tall).clamp(0.0, 1.0);
            v.color = std::array::from_fn(|k| metal.0[k] + (metal.1[k] - metal.0[k]) * down);
        }
    }
}

/// The seam between two parts of a window, in the middle of `r`
pub(crate) fn divider(ui: &mut UiFrame, r: Rect) {
    let (w, h) = size(ui, Piece::Divider);
    let y = r.y + (r.h - h) / 2.0;
    picture(ui, Piece::Divider, r.x + (r.w - w) / 2.0, y, WHITE);
}

/// kRO's item pictures are on white, which glares on iron: as if on old paper, `light` of 1 or less for a dim one
pub(crate) fn parchment(light: f32) -> [f32; 4] {
    [0.96 * light, 0.87 * light, 0.72 * light, 1.0]
}

/// The recess a picture stands in
pub(crate) fn well(ui: &mut UiFrame, r: Rect) {
    piece(ui, Piece::Well, r, WHITE);
}

/// A thin line across a text, fading out to its right
pub(crate) fn rule(ui: &mut UiFrame, x: f32, y: f32, w: f32) {
    let y = ui.atlas.snap_to_physical(y);
    let (from, to) = (style::faded(AMBER, 0.6), style::faded(EMBER, 0.0));
    style::push_quad(ui, draw::quad_vertices_hgrad(x, y, w, 1.0, from, to));
}

/// A line of a list, heated and with the wedge at it where the keys are. Returns whether it was pressed
pub(crate) fn row(ui: &mut UiFrame, id: WidgetId, r: Rect, picked: bool) -> bool {
    let resp = ui.interact(id, r);
    if resp.hovered() {
        ui.any_interactive_hovered = true;
    }
    let hot = picked || resp.hovered();
    let look = if hot { Piece::RowPicked } else { Piece::Row };
    piece(ui, look, r, WHITE);
    if picked {
        let (w, h) = size(ui, Piece::Pick);
        picture(
            ui,
            Piece::Pick,
            r.x - w * 0.62,
            r.y + (r.h - h) / 2.0,
            WHITE,
        );
    }
    resp.clicked()
}

pub(crate) struct Button<'a> {
    pub id: WidgetId,
    pub press: Press,
    pub label: &'a str,
    /// It does something: the others lead away
    pub hot: bool,
}

fn cap_width(ui: &UiFrame, label: &str) -> f32 {
    (style::measure_bold(ui, label) + 20.0).max(28.0)
}

/// How wide a button must be for its key and label
pub(crate) fn button_width(ui: &UiFrame, b: &Button) -> f32 {
    let cap = b.press.cap(ui).map_or(0.0, |c| cap_width(ui, &c) + CAP_GAP);
    (cap + style::measure_bold(ui, b.label) + 48.0)
        .max(132.0)
        .ceil()
}

/// Returns whether it was pressed
pub(crate) fn button(ui: &mut UiFrame, r: Rect, b: &Button) -> bool {
    let resp = ui.interact(b.id, r);
    if resp.hovered() {
        ui.any_interactive_hovered = true;
    }
    let hot = b.hot || resp.hovered();
    let look = if hot { Piece::ButtonHot } else { Piece::Button };
    piece(ui, look, r, WHITE);
    let cap = b.press.cap(ui);
    let cap_w = cap.as_ref().map_or(0.0, |c| cap_width(ui, c) + CAP_GAP);
    let x = r.x + ((r.w - cap_w - style::measure_bold(ui, b.label)) / 2.0).floor();
    let top = r.y + ((r.h - style::line(ui)) / 2.0).floor();
    let baseline = style::baseline(ui, top);
    if let Some(cap) = &cap {
        let (w, h) = (cap_width(ui, cap), theme_art::size(ui, Piece::Cap).1);
        let plate = Rect::new(x, r.y + ((r.h - h) / 2.0).floor(), w, h);
        piece(ui, Piece::Cap, plate, WHITE);
        let tx = x + ((w - style::measure_bold(ui, cap)) / 2.0).floor();
        style::text_bold(ui, tx, baseline, cap, AMBER);
    }
    style::text_bold(ui, x + cap_w, baseline, b.label, TEXT);
    resp.clicked()
}

/// How far a text has scrolled: `at` of `last` steps, `shown` rows in sight
pub(crate) fn scroll_mark(ui: &mut UiFrame, r: Rect, at: usize, last: usize, shown: usize) {
    if last == 0 {
        return;
    }
    style::fill(ui, r, [0.0, 0.0, 0.0, 0.55]);
    let h = (r.h * shown as f32 / (shown + last) as f32).max(18.0);
    let y = r.y + (r.h - h) * at as f32 / last as f32;
    style::push_quad(ui, draw::quad_vertices_vgrad(r.x, y, r.w, h, AMBER, EMBER));
}
