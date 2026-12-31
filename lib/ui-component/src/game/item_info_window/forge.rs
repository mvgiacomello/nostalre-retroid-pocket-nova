//! What an item is, in the Dwarven Forge look: one large window for the item, a card in it and that card's picture,
//! each over the one before. The D-pad goes down the cards in its sockets and then through the text, A opens, B goes
//! back; a finger does the same.
use super::*;
use crate::game::panel::{self, Press};
use crate::hud::forge::{self, Button, Metal, Piece};
use crate::hud::style;
use crate::menu::item_detail::type_label;
use crate::menu::scroll_rows;
use nostalre_renderer::font_atlas::hud_char;
use nostalre_ui::context::PhysicalKeyCode;
use nostalre_ui::theme_art;

pub(super) use crate::hud::forge::chosen;

const MAX_W: f32 = 620.0;
/// Between the window and the screen's edge, the corners' irons and all
const EDGE: f32 = 6.0;
/// The item's art in kRO's data, and the room around it in its recess
const ART: (f32, f32) = (75.0, 100.0);
const ART_PAD: f32 = 12.0;
/// How much larger the art draws, about: whole pixels of the screen, so it stays sharp
const ART_SCALE: f32 = 1.33;
const COLUMN_GAP: f32 = 18.0;
const SOCKET_H: f32 = 36.0;
const DIVIDER_H: f32 = 26.0;
const GAP: f32 = 12.0;
const SCROLL_W: f32 = 6.0;
/// The text keeps this many lines on the smallest screen before the mask goes
const LEAST_LINES: usize = 4;
const WHITE: [f32; 4] = [1.0; 4];

#[derive(Default)]
pub(super) struct Forge {
    /// It was drawn: the keys are its
    pub up: bool,
    /// The card the keys are on
    pick: usize,
    /// The text, wrapped for `wrapped_for`: what it is of, its width and the size of its letters
    rows: Vec<String>,
    wrapped_for: Option<(bool, u32, [u32; 2])>,
    offset: usize,
    scrolls: bool,
}

/// What the window has room for on this screen
struct Layout {
    rect: Rect,
    art: Rect,
    art_size: (f32, f32),
    head: Rect,
    text: Rect,
    bar_y: f32,
    lines: usize,
    crest: bool,
}

/// A whole number of screen pixels for each of the art's
fn art_size(dpi: f32) -> (f32, f32) {
    let k = (ART_SCALE * dpi).round().max(1.0) / dpi;
    (ART.0 * k, ART.1 * k)
}

fn width(ui: &UiFrame) -> f32 {
    let room = ui.ctx.screen_width - 2.0 * (EDGE + forge::CORNER);
    room.min(MAX_W).floor()
}

fn hud(content: &str) -> String {
    content.chars().map(hud_char).collect()
}

fn text_width(ui: &UiFrame) -> f32 {
    width(ui) - 2.0 * forge::PAD - SCROLL_W - 8.0
}

fn layout(ui: &UiFrame, head_h: f32, rows: usize) -> Layout {
    let (sw, sh) = (ui.ctx.screen_width, ui.ctx.screen_height);
    let line = style::line(ui);
    let w = width(ui);
    let art_size = art_size(ui.ctx.dpi_scale);
    let (box_w, box_h) = (art_size.0 + 2.0 * ART_PAD, art_size.1 + 2.0 * ART_PAD);
    let head_h = head_h.max(box_h);
    let around = 2.0 * forge::PAD + head_h + DIVIDER_H + GAP + forge::BUTTON_H;
    let least = EDGE + forge::CORNER;
    let crest_h = forge::crest_height(ui);
    let fits = |top: f32| ((sh - top - least - around) / line).floor();
    let crest = fits(crest_h + EDGE) >= rows.clamp(1, LEAST_LINES) as f32;
    let top = if crest { crest_h + EDGE } else { least };
    let lines = rows.max(1).min(fits(top).max(1.0) as usize);
    let h = (around + lines as f32 * line).ceil();
    // with the mask, the two of them stand in the middle
    let above = if crest { crest_h } else { 0.0 };
    let y = ((sh - h - above) / 2.0 + above)
        .floor()
        .max(top.min(sh - h - least));
    let rect = Rect::new(((sw - w) / 2.0).floor(), y, w, h);
    let (x, y) = (rect.x + forge::PAD, rect.y + forge::PAD);
    let inner_w = w - 2.0 * forge::PAD;
    let head_x = x + box_w + COLUMN_GAP;
    Layout {
        rect,
        art: Rect::new(x, y, box_w.floor(), box_h.floor()),
        art_size,
        head: Rect::new(head_x, y, x + inner_w - head_x, head_h),
        text: Rect::new(x, y + head_h + DIVIDER_H, inner_w, lines as f32 * line),
        bar_y: rect.y + rect.h - forge::PAD - forge::BUTTON_H + 4.0,
        lines,
        crest,
    }
}

/// The window's buttons from its right; returns the one pressed
fn buttons(ui: &mut UiFrame, r: Rect, y: f32, all: &[Button]) -> Option<usize> {
    let mut pressed = None;
    let mut right = r.x + r.w - forge::PAD;
    for (i, b) in all.iter().enumerate().rev() {
        let w = forge::button_width(ui, b);
        right -= w;
        if forge::button(ui, Rect::new(right, y, w, forge::BUTTON_H), b) {
            pressed = Some(i);
        }
        right -= GAP;
    }
    pressed
}

/// What A does here
enum Act {
    Card(u32),
    Picture(u32),
    Read(u32),
}

impl ItemInfoData {
    /// The cards in it, whatever its table says of its sockets: enchantments lie past those
    fn cards(&self) -> Vec<u32> {
        let made = self
            .source
            .as_ref()
            .is_some_and(|s| s.producer_char_id().is_some());
        if !self.is_equipment || made {
            return Vec::new();
        }
        let filled = |id: &u32| *id != 0 && *id != SLOT_EMPTY;
        self.slot.iter().copied().filter(filled).collect()
    }

    fn kind(&self) -> (&'static str, Metal, [f32; 4]) {
        match &self.source {
            Some(s) if !s.is_identified => ("Not appraised", forge::ASH, forge::QUIET),
            _ if self.is_damaged => ("Damaged", forge::BLOOD, forge::WARN),
            Some(s) => (type_label(s.item_type), forge::GOLD, forge::QUIET),
            None => ("Card", forge::GOLD, forge::QUIET),
        }
    }
}

impl ItemInfoWindow {
    /// The Dwarven Forge's window is up: the keys are its alone, and nothing under it is pressed
    pub fn takes_keys(&self) -> bool {
        self.forge.up
            && (self.item.is_some() || self.card_info.is_some() || self.card_illustration.is_some())
    }

    /// The right stick scrolls its text
    pub fn text_scrolls(&self) -> bool {
        self.takes_keys() && self.forge.scrolls
    }

    pub fn setup_modal(&self, ui: &mut UiFrame) {
        if self.takes_keys() {
            ui.set_modal(&[FORGE_WINDOW_ID]);
        }
    }

    /// The connection is lost: nothing of it stays for the next one
    pub fn close_all(&mut self) {
        self.close();
        self.close_card();
        self.close_illustration();
    }

    pub(super) fn close_top(&mut self) {
        if self.card_illustration.is_some() {
            self.close_illustration();
        } else if self.card_info.is_some() {
            self.close_card();
        } else {
            self.close();
        }
    }

    pub(super) fn build_forge(
        &mut self,
        ui: &mut UiFrame,
        data: &DataTable,
        events: &mut Vec<GameEvent>,
    ) {
        self.forge.up = true;
        self.forge.scrolls = false;
        let closed = if let Some(picture) = &self.card_illustration {
            build_picture(ui, picture)
        } else if let Some(shown) = self.card_info.as_ref().or(self.item.as_ref()) {
            let opened = self.card_info.is_some();
            build_item(ui, data, shown, opened, &mut self.forge, events)
        } else {
            false
        };
        if closed {
            self.close_top();
        }
    }
}

/// A card's picture, as large as the screen lets it. Returns whether it was closed
fn build_picture(ui: &mut UiFrame, picture: &CardIllustration) -> bool {
    let line = style::line(ui);
    let edge = EDGE + forge::CORNER;
    let around = 2.0 * forge::PAD + line + forge::BUTTON_H + 2.0 * GAP;
    let room_h = ui.ctx.screen_height - 2.0 * edge - around;
    let room_w = width(ui) - 2.0 * forge::PAD;
    let scale = (room_h / ILLUST_FALLBACK_H)
        .min(room_w / ILLUST_FALLBACK_W)
        .min(1.0);
    let (w, h) = (ILLUST_FALLBACK_W * scale, ILLUST_FALLBACK_H * scale);
    let win = (w + 2.0 * forge::PAD, h + around);
    let x = ((ui.ctx.screen_width - win.0) / 2.0).floor();
    let y = ((ui.ctx.screen_height - win.1) / 2.0).floor();
    let r = Rect::new(x, y, win.0, win.1);
    forge::window(ui, FORGE_WINDOW_ID, FORGE_BACK_ID, r, false);
    let name = style::fit_bold(ui, &strip_color_codes(&picture.name), w);
    let name_x = x + ((win.0 - style::measure_bold(ui, &name)) / 2.0).floor();
    let baseline = style::baseline(ui, y + forge::PAD - 4.0);
    forge::title(ui, name_x, baseline, &name, forge::GOLD);
    let top = y + forge::PAD + line + GAP * 0.5;
    image(
        ui,
        Rect::new(x + forge::PAD, top, w, h),
        &picture.texture_path,
        WHITE,
    );
    let close = Button {
        id: CARD_ILLUST_CLOSE_ID,
        press: Press::Cancel,
        label: "Back",
        hot: false,
    };
    let button_w = forge::button_width(ui, &close);
    let at = Rect::new(
        x + ((win.0 - button_w) / 2.0).floor(),
        y + win.1 - forge::PAD - forge::BUTTON_H + 4.0,
        button_w,
        forge::BUTTON_H,
    );
    forge::button(ui, at, &close)
}

fn image(ui: &mut UiFrame, r: Rect, path: &str, tint: [f32; 4]) {
    let (v, i) = draw::quad_vertices(r.x, r.y, r.w, r.h, tint);
    ui.draw_calls.push(DrawCall {
        vertices: v.into(),
        indices: i.into(),
        texture: TextureRef::Named(path.to_string().into()),
    });
}

/// The item, or with `opened` a card in one. Returns whether it was closed
fn build_item(
    ui: &mut UiFrame,
    data: &DataTable,
    shown: &ItemInfoData,
    opened: bool,
    state: &mut Forge,
    events: &mut Vec<GameEvent>,
) -> bool {
    let line = style::line(ui);
    let text_w = text_width(ui);
    let sizes = [text_w.to_bits(), ui.atlas.dpi_scale.to_bits()];
    let wrapped_for = Some((opened, shown.item_id, sizes));
    if state.wrapped_for != wrapped_for {
        state.wrapped_for = wrapped_for;
        let text = shown.description_lines.join("\n");
        let measure = |t: &str| style::measure(ui, t);
        state.rows = draw::colored_word_wrap(text.trim_end(), text_w, measure, false);
        state.offset = 0;
    }

    let cards = shown.cards();
    let sockets = shown.slot.iter().take(usize::from(shown.slot_count));
    let empty = sockets.filter(|&&id| id == 0 || id == SLOT_EMPTY).count();
    let (kind, metal, kind_color) = shown.kind();
    let name = strip_color_codes(&shown.name);
    let head_w = layout(ui, 0.0, 1).head.w;
    let mut names = style::wrap_bold(ui, &name, head_w);
    if names.len() > 2 {
        let rest = names.split_off(1).join(" ");
        names.push(style::fit_bold(ui, &rest, head_w));
    }
    let sockets_h = cards.len() as f32 * SOCKET_H + if empty > 0 { SOCKET_H } else { 0.0 };
    let head_h =
        (names.len() + 1) as f32 * line + if sockets_h > 0.0 { 6.0 } else { 0.0 } + sockets_h;
    let l = layout(ui, head_h, state.rows.len());

    let last = state.rows.len().saturating_sub(l.lines);
    state.scrolls = last > 0;
    // over a card the item's own pick waits
    if !opened {
        state.pick = state.pick.min(cards.len().saturating_sub(1));
    }
    state.offset = state.offset.min(last);
    keys(ui, state, cards.len(), last, l.lines);

    forge::window(ui, FORGE_WINDOW_ID, FORGE_BACK_ID, l.rect, l.crest);

    forge::well(ui, l.art);
    if let Some(path) = &shown.collection_path {
        let known = shown.source.as_ref().is_none_or(|s| s.is_identified);
        let shade = if known { 1.0 } else { 0.67 };
        let snap = |v: f32| ui.atlas.snap_to_physical(v);
        let at = Rect::new(
            snap(l.art.x + (l.art.w - l.art_size.0) / 2.0),
            snap(l.art.y + (l.art.h - l.art_size.1) / 2.0),
            l.art_size.0,
            l.art_size.1,
        );
        image(ui, at, path, forge::parchment(shade));
    }

    let mut y = l.head.y;
    for row in &names {
        forge::title(ui, l.head.x, style::baseline(ui, y), row, metal);
        y += line;
    }
    style::text(ui, l.head.x, style::baseline(ui, y), kind, kind_color);
    y += line + 6.0;

    let mut act = None;
    let (gem_w, gem_h) = theme_art::size(ui, Piece::SocketFull);
    let keys_show = ui.ctx.pad_labels && state.offset == 0;
    for (i, &card) in cards.iter().enumerate() {
        let r = Rect::new(l.head.x, y + 1.0, l.head.w, SOCKET_H - 2.0);
        if forge::row(
            ui,
            WidgetId(CARD_SLOT_BASE_ID + i as u32),
            r,
            keys_show && i == state.pick,
        ) {
            state.pick = i;
            act = Some(Act::Card(card));
        }
        let gem_x = r.x + 12.0;
        theme_art::picture(
            ui,
            Piece::SocketFull,
            gem_x,
            r.y + (r.h - gem_h) / 2.0,
            WHITE,
        );
        let table = data.item_name.as_ref();
        let name = table.map_or_else(|| format!("Item #{card}"), |t| t.get_name_or_id(card));
        let name_x = gem_x + gem_w + 6.0;
        let name = style::fit(ui, &name, r.x + r.w - 12.0 - name_x);
        style::text(ui, name_x, panel::row_baseline(ui, r), &name, forge::TEXT);
        y += SOCKET_H;
    }
    if empty > 0 {
        let r = Rect::new(l.head.x, y, l.head.w, SOCKET_H);
        for i in 0..empty {
            let x = r.x + 12.0 + i as f32 * (gem_w + 2.0);
            theme_art::picture(ui, Piece::Socket, x, r.y + (r.h - gem_h) / 2.0, WHITE);
        }
        let x = r.x + 12.0 + empty as f32 * (gem_w + 2.0) + 6.0;
        let label = if empty == 1 {
            "Empty socket"
        } else {
            "Empty sockets"
        };
        style::text(ui, x, panel::row_baseline(ui, r), label, forge::QUIET);
    }

    let seam = Rect::new(l.text.x, l.text.y - DIVIDER_H, l.text.w, DIVIDER_H);
    forge::divider(ui, seam);
    let moved = scroll_rows(ui, l.text, line);
    state.offset = state.offset.saturating_add_signed(moved).min(last);
    if state.rows.iter().all(|r| r.trim().is_empty()) {
        let baseline = style::baseline(ui, l.text.y);
        style::text(
            ui,
            l.text.x,
            baseline,
            "Nothing is written about it",
            forge::QUIET,
        );
    } else {
        for (i, row) in state
            .rows
            .iter()
            .skip(state.offset)
            .take(l.lines)
            .enumerate()
        {
            let top = l.text.y + i as f32 * line;
            if is_rule(row) {
                forge::rule(ui, l.text.x, top + line / 2.0, l.text.w * 0.6);
            } else {
                description(ui, l.text.x, style::baseline(ui, top), row);
            }
        }
    }
    let track = Rect::new(l.text.x + l.text.w - SCROLL_W, l.text.y, SCROLL_W, l.text.h);
    forge::scroll_mark(ui, track, state.offset, last, l.lines);

    let pictured = data
        .card_illustration
        .as_ref()
        .is_some_and(|t| t.illustration_path(shown.item_id).is_some());
    let does = if let Some(&card) = cards.get(state.pick) {
        Some(("See card", Act::Card(card)))
    } else if shown.is_card && pictured {
        Some(("See picture", Act::Picture(shown.item_id)))
    } else if shown.is_book {
        Some(("Read", Act::Read(shown.item_id)))
    } else {
        None
    };
    let mut bar = Vec::new();
    if let Some((label, _)) = &does {
        bar.push(Button {
            id: FORGE_ACT_ID,
            press: Press::Confirm,
            label,
            hot: true,
        });
    }
    bar.push(Button {
        id: CLOSE_BTN_ID,
        press: Press::Cancel,
        label: if opened { "Back" } else { "Close" },
        hot: false,
    });
    let pressed = buttons(ui, l.rect, l.bar_y, &bar);
    let enter = std::mem::take(&mut ui.ctx.key_enter);
    if (pressed == Some(0) && does.is_some()) || enter {
        act = act.or(does.map(|d| d.1));
    }
    match act {
        Some(Act::Card(item_id)) => events.push(GameEvent::ShowCardInfo { item_id }),
        Some(Act::Picture(item_id)) => events.push(GameEvent::ShowCardIllustration { item_id }),
        Some(Act::Read(item_id)) => events.push(GameEvent::ReadBook { item_id }),
        None => {}
    }
    pressed == Some(bar.len() - 1)
}

/// Down goes from card to card and then through the text, up the same way back; Page Up and Down (L1, R1) turn the
/// text's pages, the right stick rolls it
fn keys(ui: &mut UiFrame, state: &mut Forge, cards: usize, last: usize, lines: usize) {
    if ui.ctx.key_down {
        if state.offset == 0 && state.pick + 1 < cards {
            state.pick += 1;
        } else {
            state.offset += 1;
        }
    }
    if ui.ctx.key_up {
        if state.offset > 0 {
            state.offset -= 1;
        } else if cards > 0 {
            state.pick = state.pick.saturating_sub(1);
        }
    }
    let page = lines.saturating_sub(1).max(1) as isize;
    let mut moved = ui.take_pad_scroll() as isize;
    for code in &ui.ctx.pressed_codes {
        moved += match code {
            PhysicalKeyCode::PageDown => page,
            PhysicalKeyCode::PageUp => -page,
            _ => 0,
        };
    }
    state.offset = state.offset.saturating_add_signed(moved).min(last);
}

/// The tables part an item's text with rows of underscores
fn is_rule(line: &str) -> bool {
    let line = strip_color_codes(line);
    let line = line.trim();
    line.len() > 3 && line.bytes().all(|b| b == b'_' || b == b'-')
}

/// One line of an item's text, in the colours its table gives it as far as they show on iron
fn description(ui: &mut UiFrame, x: f32, baseline: f32, line: &str) {
    let mut x = x;
    for span in draw::parse_color_codes(line, forge::TEXT) {
        let mut color = panel::readable(span.color);
        if color == style::TEXT {
            color = forge::TEXT;
        }
        style::text(ui, x, baseline, span.text, color);
        x += ui.atlas.measure_text(&hud(span.text));
    }
}

#[cfg(test)]
#[path = "forge_tests.rs"]
mod tests;
