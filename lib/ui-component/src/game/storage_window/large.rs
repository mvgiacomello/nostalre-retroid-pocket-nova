//! The storage as the frameless HUD draws it: one panel, what is stored on its left and the player's bag (or cart)
//! on its right, one kind of item at a time. A tap or A moves an item to the other side.
use super::*;
use crate::game::panel::{self, Button, Press};
use crate::hud::style;
use crate::menu::wheel_step;
use nostalre_game::data_table::DataTable;
use nostalre_game::item::Item;
use nostalre_ui::context::PhysicalKeyCode as KeyCode;

const COLUMN_GAP: f32 = 14.0;
const TABS_H: f32 = 32.0;
const TAB_GAP: f32 = 8.0;
const HEADER_H: f32 = 26.0;
/// The most of the screen the panel takes
const PANEL_SHARE: f32 = 0.94;
const MAX_PANEL_ROWS: usize = 10;
const TAB_NAMES: [&str; 3] = ["Usable", "Equipment", "Etc"];

/// The two sides of the panel, each with its pick and how far it is scrolled down
#[derive(Default)]
pub(super) struct Sides {
    /// The keys are on the player's side
    on_own: bool,
    /// The player's side shows the cart, not the bag
    cart: bool,
    picks: [usize; 2],
    scrolls: [usize; 2],
}

/// One row, as drawn
struct Entry {
    item: Item,
    name: String,
}

impl StorageWindow {
    pub(super) fn build_large(
        &mut self,
        ui: &mut UiFrame,
        character: &mut Character,
        data: &DataTable,
    ) -> Vec<GameEvent> {
        let mut events = Vec::new();
        let has_cart = character.cart_design.is_some();
        self.sides.cart &= has_cart;
        let asking = self.qty_dialog.is_some();
        let pressed = |code| !asking && ui.ctx.pressed_codes.contains(&code);
        let turn = isize::from(pressed(KeyCode::PageDown)) - isize::from(pressed(KeyCode::PageUp));
        let swap = has_cart && pressed(KeyCode::KeyX);
        let (enter, left, right) = (ui.ctx.key_enter, ui.ctx.key_left, ui.ctx.key_right);
        let step = isize::from(ui.ctx.key_down) - isize::from(ui.ctx.key_up);

        let line = style::line(ui);
        let fixed = 2.0 * panel::PAD
            + TABS_H
            + TAB_GAP
            + HEADER_H
            + line
            + 2.0 * panel::BAR_GAP
            + panel::BAR_H;
        let room = ui.ctx.screen_height * PANEL_SHARE - panel::EDGE - fixed;
        let rows = ((room / panel::ROW_H) as usize).clamp(1, MAX_PANEL_ROWS);
        let rows_h = rows as f32 * panel::ROW_H;
        let rect = panel::at_bottom(ui, fixed + rows_h);
        let inner = panel::frame(ui, STORAGE_WINDOW_ID, rect);

        self.tabs(ui, Rect::new(inner.x, inner.y, inner.w, TABS_H), turn);
        if swap {
            self.swap_own();
        }

        let own = if self.sides.cart {
            character.cart.all_items()
        } else {
            character.inventory.all_items()
        };
        let tab = self.active_tab;
        let entries = |items: &[Item]| -> Vec<Entry> {
            items
                .iter()
                // what is worn stays on
                .filter(|it| it.tab() == tab && it.wear_state == 0)
                .map(|it| Entry {
                    item: it.clone(),
                    name: format_equipment_display_name(
                        it,
                        data.item_slot_count.as_ref(),
                        data.card_name.as_ref(),
                        &character.char_names,
                    ),
                })
                .collect()
        };
        let lists = [entries(character.storage.all_items()), entries(own)];

        let mut moved = None;
        if !asking {
            if left {
                self.sides.on_own = false;
            } else if right {
                self.sides.on_own = true;
            }
            let side = usize::from(self.sides.on_own);
            let last = lists[side].len().saturating_sub(1);
            let pick = &mut self.sides.picks[side];
            *pick = pick.saturating_add_signed(step).min(last);
            if step != 0 {
                let scroll = &mut self.sides.scrolls[side];
                *scroll = (*scroll).clamp((*pick + 1).saturating_sub(rows), *pick);
            }
            if enter && !lists[side].is_empty() {
                moved = Some((side, *pick));
            }
        }

        let col_w = ((inner.w - COLUMN_GAP) / 2.0).floor();
        let top = inner.y + TABS_H + TAB_GAP;
        let stored = (character.storage.cur_count, character.storage.max_count);
        let titles = [
            ("Storage", format!("{}/{}", stored.0, stored.1)),
            if self.sides.cart {
                let cart = &character.cart;
                ("Cart", format!("{}/{}", cart.count, cart.max_count))
            } else {
                ("Bag", String::new())
            },
        ];
        for (side, entries) in lists.iter().enumerate() {
            let x = inner.x + side as f32 * (col_w + COLUMN_GAP);
            let baseline = style::baseline(ui, top);
            let (title, count) = &titles[side];
            style::text_bold(ui, x, baseline, title, style::ACCENT);
            let full = side == 0 && stored.1 > 0 && stored.0 >= stored.1;
            let color = if full { style::WARN } else { style::DIM };
            let count_x = x + col_w - style::measure(ui, count);
            style::text(ui, count_x, baseline, count, color);

            let area = Rect::new(x, top + HEADER_H, col_w, rows_h);
            let tapped = self.side(ui, side, entries, area, rows, &mut events);
            moved = tapped.map(|at| (side, at)).or(moved);
        }

        // the picked item in full, as a row cuts a long name
        let y = top + HEADER_H + rows_h + panel::BAR_GAP;
        let side = usize::from(self.sides.on_own);
        if let Some(entry) = lists[side].get(self.sides.picks[side]) {
            let name = style::fit(ui, &entry.name, inner.w);
            let baseline = style::baseline(ui, y);
            style::text(ui, inner.x, baseline, &name, style::TEXT);
        }

        let bar = Rect::new(
            inner.x,
            inner.y + inner.h - panel::BAR_H,
            inner.w,
            panel::BAR_H,
        );
        let take = if side == 0 { "Take out" } else { "Store" };
        let mut buttons = vec![Button::new(MOVE_BTN_ID, Press::Confirm, take)];
        if has_cart {
            let label = if self.sides.cart { "Bag" } else { "Cart" };
            buttons.push(Button::new(SWAP_BTN_ID, Press::Swap, label));
        }
        buttons.push(Button::new(CLOSE_BTN_ID, Press::Cancel, "Leave"));
        match panel::bar(ui, bar, &buttons) {
            Some(0) if !lists[side].is_empty() => moved = Some((side, self.sides.picks[side])),
            Some(0) | None => {}
            Some(1) if has_cart => self.swap_own(),
            Some(_) => {
                events.push(GameEvent::RequestCloseStorage);
                character.storage.clear();
                return events;
            }
        }

        if let Some(entry) = moved.and_then(|(side, at)| lists[side].get(at)) {
            let index = entry.item.index;
            events.extend(match (moved.unwrap().0, self.sides.cart) {
                (0, false) => self.begin_withdraw(character, index),
                (0, true) => self.begin_move(PendingMove::WithdrawToCart { index }, &entry.item),
                (_, false) => self.begin_deposit_body(character, index),
                (_, true) => self.begin_move(PendingMove::DepositCart { index }, &entry.item),
            });
            // the press that asked how many does not answer it too
            if self.qty_dialog.is_some() {
                ui.ctx.key_enter = false;
                ui.ctx.mouse_clicked = false;
            }
        }
        events
    }

    /// Asks how many of a stack, or moves the one there is
    fn begin_move(&mut self, kind: PendingMove, item: &Item) -> Vec<GameEvent> {
        if item.count > 1 {
            self.open_qty_dialog(kind, item.count, &item.name);
            return Vec::new();
        }
        vec![kind.event(1)]
    }

    fn swap_own(&mut self) {
        self.sides.cart = !self.sides.cart;
        self.sides.picks[1] = 0;
        self.sides.scrolls[1] = 0;
    }

    /// The kinds of item, over both sides
    fn tabs(&mut self, ui: &mut UiFrame, r: Rect, turn: isize) {
        let kinds = TAB_DEFS.map(|(tab, ..)| tab);
        let at = kinds.iter().position(|&t| t == self.active_tab);
        let mut picked = at
            .unwrap_or(0)
            .saturating_add_signed(turn)
            .min(kinds.len() - 1);
        let cap = Press::Tabs.cap(ui).unwrap_or_default();
        let cap_w = style::key_cap_width(ui, &cap);
        let y = r.y + ((r.h - style::line(ui)) / 2.0).floor();
        style::key_cap(ui, r.x, y, &cap);
        let x = r.x + cap_w + TAB_GAP;
        let w = ((r.w - cap_w) / TAB_NAMES.len() as f32 - TAB_GAP).floor();
        for (i, name) in TAB_NAMES.into_iter().enumerate() {
            let b = Button {
                id: WidgetId(TAB_BASE_ID + i as u32),
                press: None,
                label: name,
                picked: i == picked,
                off: false,
            };
            let rect = Rect::new(x + i as f32 * (w + TAB_GAP), r.y, w, r.h);
            if panel::button(ui, rect, &b) {
                picked = i;
            }
        }
        if kinds[picked] != self.active_tab {
            self.active_tab = kinds[picked];
            self.scroll_offset = 0;
            self.sides.picks = [0; 2];
            self.sides.scrolls = [0; 2];
        }
    }

    /// One side's rows; returns the one tapped
    fn side(
        &mut self,
        ui: &mut UiFrame,
        side: usize,
        entries: &[Entry],
        r: Rect,
        rows: usize,
        events: &mut Vec<GameEvent>,
    ) -> Option<usize> {
        let ids = [
            (SCROLL_UP_ID, SCROLL_DOWN_ID),
            (OWN_SCROLL_UP_ID, OWN_SCROLL_DOWN_ID),
        ][side];
        let base = [ROW_BASE_ID, OWN_ROW_BASE_ID][side];
        let on_side = usize::from(self.sides.on_own) == side;
        let wheel = wheel_step(ui, r);
        let scroll = &mut self.sides.scrolls[side];
        let w = panel::scrolled(ui, r, ids, wheel, scroll, entries.len(), rows);
        if entries.is_empty() {
            let row = Rect::new(r.x, r.y, r.w, panel::ROW_H);
            let baseline = panel::row_baseline(ui, row);
            style::text(ui, r.x, baseline, "Nothing here", style::DIM);
        }
        let mut tapped = None;
        let first = *scroll;
        for (row, (at, entry)) in entries
            .iter()
            .enumerate()
            .skip(first)
            .take(rows)
            .enumerate()
        {
            let y = r.y + row as f32 * panel::ROW_H;
            let area = Rect::new(r.x, y, w, panel::ROW_H);
            let picked = on_side && self.sides.picks[side] == at;
            let resp = panel::row(ui, WidgetId(base + row as u32), area, picked);
            let count = (entry.item.count > 1).then_some(i64::from(entry.item.count));
            let icon = entry.item.icon_path();
            let known = entry.item.is_identified;
            panel::item(ui, area, (icon, known), &entry.name, count, area.x + w);
            if resp.clicked() {
                self.sides.on_own = side == 1;
                self.sides.picks[side] = at;
                tapped = Some(at);
            }
            if resp.right_clicked() {
                events.push(GameEvent::ShowItemInfoDirect {
                    item: Box::new(entry.item.clone()),
                });
            }
        }
        tapped
    }
}
