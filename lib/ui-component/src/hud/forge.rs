//! The Dwarven Forge look: black iron, hammered brass and embers. Its pieces are painted
//! (`nostalre_renderer::ui_theme`); text and what moves are drawn here.
use super::style::{self, Fill};
use crate::game::panel::Press;
use nostalre_renderer::ui_renderer::UiVertex;
use nostalre_ui::draw::{self, DrawCall, TextureRef};
use nostalre_ui::frame::{UiFrame, WidgetId, WindowOrder};
use nostalre_ui::rect::Rect;
use nostalre_ui::theme_art::{self, filled, picture, piece, size, stretched};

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

/// The plain look's colours, and what each is in iron, brass and embers
const TONES: [([f32; 4], [f32; 4]); 11] = [
    (style::DIM, QUIET),
    (style::ACCENT, AMBER),
    (style::WARN, WARN),
    (style::GOOD, rgb(0xA8, 0xDC, 0x7C)),
    (style::shade(1.0), rgb(0x12, 0x0E, 0x0C)),
    (style::SLOT_BG, rgb(0x18, 0x14, 0x12)),
    (style::SLOT_TOP, rgb(0x3C, 0x34, 0x2E)),
    (style::KEY_RING, rgb(0xA8, 0x6C, 0x32)),
    (style::PICKED_LINE, rgb(0xC8, 0x55, 0x18)),
    (style::SWITCH_ON.0, AMBER),
    (style::SWITCH_ON.1, EMBER),
];

/// A colour of the plain look in this one, as see-through as it was; any other colour stays
pub(crate) fn tone(ui: &UiFrame, color: [f32; 4]) -> [f32; 4] {
    if !chosen(ui) {
        return color;
    }
    let same = |a: [f32; 4]| a[..3] == color[..3];
    let to = TONES.iter().find(|(from, _)| same(*from));
    to.map_or(color, |&(_, to)| style::faded(to, color[3]))
}

/// [`tone`] for text, whose white is this look's own
pub(crate) fn ink(ui: &UiFrame, color: [f32; 4]) -> [f32; 4] {
    if chosen(ui) && color[..3] == style::TEXT[..3] {
        style::faded(TEXT, color[3])
    } else {
        tone(ui, color)
    }
}

/// Puts what `draw` draws under everything drawn since `from`
pub(crate) fn behind(ui: &mut UiFrame, from: usize, draw: impl FnOnce(&mut UiFrame)) {
    let at = ui.draw_calls.len();
    draw(ui);
    let drawn = ui.draw_calls.len() - at;
    ui.draw_calls[from..].rotate_right(drawn);
}

/// Room between a plate's edge and what stands on it
pub(crate) const PLATE_PAD: f32 = 7.0;
/// The more of it left and right, where lines of text end at the frame
const SIDE_PAD: f32 = 4.0;
/// Lower than this a plate has no room for its corners' irons
const LEAST_PLATE_H: f32 = 46.0;

/// A small iron plate over the world, a little of which shows through it
pub(crate) fn plate(ui: &mut UiFrame, r: Rect, alpha: f32) {
    let light = [1.0, 1.0, 1.0, alpha];
    if r.h < LEAST_PLATE_H {
        piece(ui, Piece::Tag, r, light);
        return;
    }
    style::fill(ui, inset(r, 4.0), style::shade(0.86 * alpha));
    piece(ui, Piece::PanelSmall, r, light);
}

/// [`plate`] around `r`, under everything drawn since `from`; nothing in the plain look
pub(crate) fn plate_behind(ui: &mut UiFrame, from: usize, r: Rect) {
    if chosen(ui) {
        let r = Rect::new(r.x - SIDE_PAD, r.y, r.w + 2.0 * SIDE_PAD, r.h);
        behind(ui, from, |ui| plate(ui, inset(r, -PLATE_PAD), 1.0));
    }
}

/// The least room between two things on a [`plate_behind`] each; `plain` without the plates
pub(crate) fn plate_gap(ui: &UiFrame, plain: f32) -> f32 {
    if chosen(ui) {
        2.0 * (SIDE_PAD + PLATE_PAD)
    } else {
        plain
    }
}

pub(crate) fn inset(r: Rect, by: f32) -> Rect {
    Rect::new(r.x + by, r.y + by, r.w - 2.0 * by, r.h - 2.0 * by)
}

/// A dialog: iron, embers in the seam of its slim frame, which stands around `r`
pub(crate) fn panel(ui: &mut UiFrame, r: Rect) {
    let r = inset(r, -6.0);
    piece(ui, Piece::Plate, inset(r, 6.0), WHITE);
    piece(ui, Piece::PanelHot, r, WHITE);
}

/// The wall is painted brighter than a page wants it
pub(crate) const WALL_DIM: [f32; 4] = [0.62, 0.62, 0.62, 1.0];

/// The ground of a page over the whole screen: a wall of iron sheets, framed
pub(crate) fn page(ui: &mut UiFrame) {
    let screen = Rect::new(0.0, 0.0, ui.ctx.screen_width, ui.ctx.screen_height);
    style::fill(ui, screen, style::shade(1.0));
    piece(ui, Piece::Wall, screen, WALL_DIM);
    piece(ui, Piece::Panel, inset(screen, 2.0), WHITE);
}

/// The line the keys are on: heated, the wedge at it
pub(crate) fn picked_row(ui: &mut UiFrame, r: Rect) {
    piece(ui, Piece::RowPicked, r, WHITE);
    let h = size(ui, Piece::Pick).1;
    picture(ui, Piece::Pick, r.x, r.y + (r.h - h) / 2.0, WHITE);
}

/// The plate of a tab whose label fills `r`
pub(crate) fn tab_plate(r: Rect) -> Rect {
    Rect::new(r.x - 11.0, r.y - 3.0, r.w + 22.0, r.h + 4.0)
}

/// A tab's plate behind its label, heated when it is open
pub(crate) fn tab(ui: &mut UiFrame, r: Rect, open: bool) {
    let look = if open { Piece::RowPicked } else { Piece::Tag };
    piece(ui, look, r, WHITE);
}

/// A round button or badge: a domed iron stud with a bronze ring, hotter with `lit`
pub(crate) fn stud(ui: &mut UiFrame, r: Rect, lit: f32) {
    let rim = (r.w * 0.05).clamp(1.0, 3.0);
    let mix = |a: [f32; 4], b: [f32; 4]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * lit);
    let rings = [
        (0.0, rgb(0x08, 0x06, 0x05), rgb(0x08, 0x06, 0x05)),
        (1.0, rgb(0x6A, 0x5E, 0x55), rgb(0x26, 0x20, 0x1C)),
        (
            1.0 + rim,
            mix(rgb(0xA8, 0x6C, 0x32), AMBER),
            mix(rgb(0x5E, 0x2A, 0x12), EMBER),
        ),
        (2.0 + rim, rgb(0x2C, 0x25, 0x21), rgb(0x13, 0x0F, 0x0D)),
    ];
    for (by, top, bottom) in rings {
        let r = inset(r, by);
        let (top, bottom) = (style::faded(top, 0.94), style::faded(bottom, 0.94));
        let disc = draw::rounded_rect_vgrad(r.x, r.y, r.w, r.h, r.w * 0.5, top, bottom);
        style::push_white(ui, disc);
    }
}

/// A slot, its brass and embers coming up with `lit`
pub(crate) fn slot(ui: &mut UiFrame, r: Rect, lit: f32) {
    piece(ui, Piece::Slot, r, WHITE);
    if lit > 0.0 {
        piece(ui, Piece::SlotPicked, r, [1.0, 1.0, 1.0, lit]);
    }
}

/// The embers' breath now, from -1 to 1
fn breath(ui: &UiFrame) -> f32 {
    let turn = (ui.ctx.now_ms % BREATH_MS) as f32 / BREATH_MS as f32;
    (turn * std::f32::consts::TAU).cos()
}

/// Points to spend on `page`: an arrow up over its name, the embers breathing round them
pub(crate) fn up_button(ui: &mut UiFrame, r: Rect, page: &str, hovered: bool) {
    let lit = if hovered {
        1.0
    } else {
        0.55 + 0.35 * breath(ui)
    };
    slot(ui, r, lit);
    let centre = r.x + r.w / 2.0;
    style::arrow(ui, centre, r.y + 16.0, 18.0, true, AMBER);
    let w = ui.atlas.measure_text(page);
    let x = (centre - w / 2.0).floor();
    style::outlined(ui, x, r.y + r.h - 11.0, page, TEXT);
}

/// A key's or a controller's button, `w` wide, on the text line at `top`
pub(crate) fn cap(ui: &mut UiFrame, x: f32, top: f32, w: f32, alpha: f32) {
    let h = size(ui, Piece::Cap).1;
    let y = top + ((style::line(ui) - h) / 2.0).round();
    piece(
        ui,
        Piece::Cap,
        Rect::new(x, y, w, h),
        [1.0, 1.0, 1.0, alpha],
    );
}

/// The rim of a bar stands this far out of it
pub(crate) const RIM: f32 = 2.7;
/// A thin bar under a name has no room for that: its rim takes some of the bar's own
const THIN: f32 = 10.0;

/// A bar: `ratio` of it full of what `fill` stands for, `trail` of it just lost
pub(crate) fn bar(ui: &mut UiFrame, r: Rect, ratio: f32, trail: Option<f32>, fill: Fill) {
    let fluid = match fill {
        style::HP | style::ENEMY_HP => Piece::FluidHp,
        style::SP | style::JOB_EXP => Piece::FluidSp,
        _ => Piece::FluidXp,
    };
    let r = if r.h < THIN {
        Rect::new(r.x + RIM, r.y + 2.8, r.w - 2.0 * RIM, r.h - 2.8)
    } else {
        r
    };
    piece(ui, Piece::Trough, inset(r, -RIM), WHITE);
    let across = |part: f32| (r.w * part.clamp(0.0, 1.0)).round();
    if let Some(trail) = trail.filter(|&t| t > ratio) {
        let lost = Rect::new(r.x, r.y, across(trail), r.h);
        style::fill(ui, lost, [1.0, 0.78, 0.52, 0.7]);
    }
    let w = across(ratio);
    if w > 0.0 {
        filled(ui, fluid, r, w, WHITE);
        // the fluid's bright surface
        let surface = Rect::new(r.x + w - 1.5, r.y, 1.5, r.h);
        style::fill(ui, surface, [1.0, 0.93, 0.8, 0.85]);
    }
}

/// The collar around the round map in `r`; returns the map's own place in it
pub(crate) fn collar(ui: &mut UiFrame, r: Rect, alpha: f32) -> Rect {
    stretched(ui, Piece::Collar, r, [1.0, 1.0, 1.0, alpha]);
    inset(r, (r.w * 0.075).floor())
}

/// What kRO's white turns to: old paper, dim enough to lie beside black iron
const PAPER: [f32; 4] = rgb(0xDC, 0xC6, 0x9E);

/// kRO's own windows are white with dark letters: old paper in an iron frame, their title bars burnt dark.
/// `build` draws them; what it draws in this look already stays as it is
pub fn papered<R>(ui: &mut UiFrame, build: impl FnOnce(&mut UiFrame) -> R) -> R {
    if ui.ctx.theme.is_none() {
        return build(ui);
    }
    let from = ui.draw_calls.len();
    ui.reserve_frames();
    let out = build(ui);
    let windows = ui.take_frames();
    let forged = |t: &TextureRef| matches!(t, TextureRef::Named(n) if *n == nostalre_renderer::ui_theme::TEXTURE);
    let calls = &mut ui.draw_calls[from..];
    let end = calls.iter().position(|c| forged(&c.texture));
    let end = end.unwrap_or(calls.len());
    let on_paper = |color: [f32; 4]| std::array::from_fn(|k| color[k] * PAPER[k]);
    let mut titles: Vec<Rect> = Vec::new();
    for call in &mut calls[..end] {
        match &call.texture {
            TextureRef::FontAtlas => {
                let box_ = bounds(&call.vertices);
                let (cx, cy) = (box_.x + box_.w / 2.0, box_.y + box_.h / 2.0);
                let title = titles.iter().any(|t| t.contains(cx, cy));
                for v in call.vertices.iter_mut() {
                    v.color = match title {
                        // its pale ghost, a highlight on kRO's bar, is a shadow on this one
                        true if luma(v.color) >= 0.5 => style::shade(v.color[3]),
                        true => style::faded(AMBER, v.color[3]),
                        false => on_paper(v.color),
                    };
                }
            }
            TextureRef::Named(name) if *name == crate::helper::window_chrome::TITLEBAR_TEX => {
                titles.push(bounds(&call.vertices));
                call.texture = TextureRef::White;
                for v in call.vertices.iter_mut() {
                    v.color = [0.16, 0.115, 0.09, 1.0];
                }
            }
            _ => {
                for v in call.vertices.iter_mut() {
                    v.color = on_paper(v.color);
                }
            }
        }
    }
    for (r, at) in windows {
        // a window all in this look has a frame of its own
        let drawn = |c: &DrawCall| !c.vertices.is_empty();
        if ui.draw_calls[at + 1..]
            .iter()
            .find(|c| drawn(c))
            .is_none_or(|c| forged(&c.texture))
        {
            continue;
        }
        let after = ui.draw_calls.len();
        piece(ui, Piece::PanelSmall, inset(r, -5.0), WHITE);
        if ui.draw_calls.len() > after {
            ui.draw_calls.swap_remove(at);
        }
    }
    out
}

fn luma(c: [f32; 4]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

fn bounds(vertices: &[UiVertex]) -> Rect {
    let edge = |k: usize, pick: fn(f32, f32) -> f32, from: f32| {
        vertices.iter().map(|v| v.position[k]).fold(from, pick)
    };
    let (x, y) = (edge(0, f32::min, f32::MAX), edge(1, f32::min, f32::MAX));
    let (right, bottom) = (edge(0, f32::max, f32::MIN), edge(1, f32::max, f32::MIN));
    Rect::new(x, y, right - x, bottom - y)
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
    let breath = breath(ui);
    piece(ui, Piece::Frame, r, [1.0, 1.0, 1.0, 0.82 + 0.18 * breath]);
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
    let ascent = ui.atlas.hud_ascent;
    if let Some(letters) = ui.draw_calls.last_mut() {
        cast(&mut letters.vertices, baseline, ascent, metal);
    }
}

/// Lights letters standing at `baseline` as `metal`
pub(crate) fn cast(letters: &mut [UiVertex], baseline: f32, ascent: f32, metal: Metal) {
    let tall = ascent * 0.72;
    for v in letters {
        let down = (1.0 - (baseline - v.position[1]) / tall).clamp(0.0, 1.0);
        v.color = std::array::from_fn(|k| metal.0[k] + (metal.1[k] - metal.0[k]) * down);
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

/// What a button's label stands on; one that cannot be pressed is dull
pub(crate) fn button_ground(ui: &mut UiFrame, r: Rect, hot: bool, off: bool) {
    let look = if hot { Piece::ButtonHot } else { Piece::Button };
    let light = if off { 0.55 } else { 1.0 };
    piece(ui, look, r, [light, light, light, 1.0]);
}

/// Returns whether it was pressed
pub(crate) fn button(ui: &mut UiFrame, r: Rect, b: &Button) -> bool {
    let resp = ui.interact(b.id, r);
    if resp.hovered() {
        ui.any_interactive_hovered = true;
    }
    button_ground(ui, r, b.hot || resp.hovered(), false);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helper::window_chrome::{TITLEBAR_TEX, draw_titlebar};
    use nostalre_ui::context::UiContext;
    use nostalre_ui::layout_check::{atlas_at, forge_at};
    use nostalre_ui::state::StateCache;
    use nostalre_ui::test_support::frame_at;

    const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    const ID: WidgetId = WidgetId(1);

    /// What `draw` draws, in this look or the plain one
    fn drawn<T>(forge: bool, draw: impl FnOnce(&mut UiFrame) -> T) -> (T, Vec<DrawCall>) {
        let mut ctx = UiContext::new(800.0, 600.0);
        ctx.frameless = true;
        ctx.theme = forge.then(|| forge_at(1.0));
        let mut state = StateCache::new();
        let mut ui = frame_at(&mut ctx, &mut state, atlas_at(1.0));
        let out = draw(&mut ui);
        (out, ui.finish().draw_calls)
    }

    fn is(call: &DrawCall, name: &str) -> bool {
        matches!(&call.texture, TextureRef::Named(n) if n == name)
    }

    /// One of kRO's windows: a title bar, a white body, black letters on both
    fn kro_window(ui: &mut UiFrame) {
        let r = ui.window_fixed(ID, 200.0, 100.0, 50.0, 60.0);
        draw_titlebar(ui, r.x, r.y, r.w, 17.0, true);
        style::fill(ui, Rect::new(r.x, r.y + 17.0, r.w, r.h - 17.0), WHITE);
        ui.text(r.x + 20.0, r.y + 13.0, "Guild", BLACK);
        ui.text(r.x + 20.0, r.y + 60.0, "Members", BLACK);
    }

    #[test]
    fn a_kro_window_is_old_paper_in_an_iron_frame() {
        let (_, calls) = drawn(true, |ui| papered(ui, kro_window));
        // the frame is under it all
        assert!(is(&calls[0], nostalre_renderer::ui_theme::TEXTURE));
        assert!(!calls.iter().any(|c| is(c, TITLEBAR_TEX)));
        let texts = calls
            .iter()
            .filter(|c| matches!(c.texture, TextureRef::FontAtlas));
        let inks: Vec<_> = texts.map(|c| c.vertices[0].color).collect();
        assert_eq!(inks, [AMBER, BLACK]);
        let body = calls
            .iter()
            .filter(|c| matches!(c.texture, TextureRef::White));
        assert_eq!(body.last().unwrap().vertices[0].color, PAPER);
    }

    #[test]
    fn a_window_finds_its_sprites_place_again_in_its_frame() {
        // the call the equipment window notes: its character stands over the ground drawn just before
        let ((first, second), calls) = drawn(true, |ui| {
            papered(ui, |ui| {
                let mut window = |id: u32, x: f32| {
                    let r = ui.window_fixed(WidgetId(id), 200.0, 100.0, x, 60.0);
                    style::fill(ui, Rect::new(x, r.y, 7.0, 7.0), WHITE);
                    ui.draw_calls.len()
                };
                (window(1, 50.0), window(2, 90.0))
            })
        });
        for (at, x) in [(first, 50.0), (second, 90.0)] {
            assert_eq!(calls[at - 1].vertices[0].position[0], x);
            // the second one's frame lies over the first window
            assert!(is(&calls[at - 2], nostalre_renderer::ui_theme::TEXTURE));
        }
    }

    #[test]
    fn a_titles_pale_ghost_is_a_shadow_and_a_warning_darkens_with_its_paper() {
        let pale = [1.0, 0.45, 0.45, 1.0];
        let (_, calls) = drawn(true, |ui| {
            papered(ui, |ui| {
                kro_window(ui);
                ui.text(71.0, 74.0, "Guild", WHITE);
                ui.text(70.0, 140.0, "Too short", pale);
            })
        });
        let texts = calls
            .iter()
            .filter(|c| matches!(c.texture, TextureRef::FontAtlas));
        let inks: Vec<_> = texts.map(|c| c.vertices[0].color).collect();
        assert_eq!(inks[2], style::shade(1.0));
        assert!(luma(inks[3]) < luma(pale));
    }

    #[test]
    fn the_plain_look_leaves_a_kro_window_alone() {
        let colors = |calls: Vec<DrawCall>| {
            let of = |c: &DrawCall| c.vertices.iter().map(|v| v.color).collect::<Vec<_>>();
            calls.iter().map(of).collect::<Vec<_>>()
        };
        let (_, bare) = drawn(false, kro_window);
        let (_, papered) = drawn(false, |ui| papered(ui, kro_window));
        assert!(papered.iter().any(|c| is(c, TITLEBAR_TEX)));
        assert_eq!(colors(papered), colors(bare));
    }

    #[test]
    fn a_dialog_of_this_look_over_a_kro_window_is_not_paper() {
        let (_, calls) = drawn(true, |ui| {
            papered(ui, |ui| {
                kro_window(ui);
                panel(ui, Rect::new(300.0, 100.0, 200.0, 200.0));
                style::fill(ui, Rect::new(320.0, 120.0, 10.0, 10.0), WHITE);
            })
        });
        assert_eq!(calls.last().unwrap().vertices[0].color, WHITE);
    }

    #[test]
    fn the_plain_colours_turn_to_metal_and_stay_as_see_through() {
        let (forged, _) = drawn(true, |ui| {
            let dim = style::faded(style::DIM, 0.4);
            let party = [0.173, 0.576, 0.859, 1.0];
            [tone(ui, dim), ink(ui, style::TEXT), tone(ui, party)]
        });
        let party = [0.173, 0.576, 0.859, 1.0];
        assert_eq!(forged, [style::faded(QUIET, 0.4), TEXT, party]);
        let (plain, _) = drawn(false, |ui| ink(ui, style::TEXT));
        assert_eq!(plain, style::TEXT);
    }

    #[test]
    fn a_plate_lies_under_what_stands_on_it() {
        let words = |ui: &mut UiFrame| {
            style::fill(ui, Rect::new(0.0, 0.0, 5.0, 5.0), WARN);
            let from = ui.draw_calls.len();
            style::text(ui, 40.0, 40.0, "Quests", style::TEXT);
            plate_behind(ui, from, Rect::new(40.0, 30.0, 100.0, 60.0));
        };
        let (_, calls) = drawn(true, words);
        assert_eq!(calls[0].vertices[0].color, WARN);
        assert!(is(&calls[2], nostalre_renderer::ui_theme::TEXTURE));
        assert!(matches!(
            calls.last().unwrap().texture,
            TextureRef::FontAtlas
        ));
        // the plain look has none
        let (_, plain) = drawn(false, words);
        assert!(
            !plain
                .iter()
                .any(|c| matches!(c.texture, TextureRef::Named(_)))
        );
    }
    #[test]
    fn a_heading_stays_in_its_plates_column() {
        let long = "Party · The Wandering Pilgrims of the North";
        let right = |forge| {
            let (_, calls) = drawn(forge, |ui| style::heading_rule(ui, 20.0, 20.0, 200.0, long));
            calls.iter().fold(0.0, |far: f32, c| {
                let b = bounds(&c.vertices);
                far.max(b.x + b.w)
            })
        };
        // the outline reaches a unit past the letters
        assert!(right(true) <= 222.0);
        assert!(right(false) > 222.0);
    }
}
