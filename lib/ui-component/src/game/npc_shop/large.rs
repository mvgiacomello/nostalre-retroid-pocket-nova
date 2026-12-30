//! The shop as the frameless HUD draws it: one panel, what is for sale (or can be sold) on its left and the basket
//! on its right, in rows a tap or A moves across.
use super::*;
use crate::game::panel::{self, Button, Press};
use crate::hud::style;
use crate::menu::wheel_step;

const COLUMN_GAP: f32 = 14.0;
/// The list's part of the panel's width; its names and prices need more than the basket's
const LIST_SHARE: f32 = 0.55;
const HEADER_H: f32 = 28.0;
/// The most of the screen the panel takes
const PANEL_SHARE: f32 = 0.94;
const MAX_ROWS: usize = 11;
const TOGGLE_W: f32 = 150.0;
/// One cost of a barter: its icon and its amount
const COST_W: f32 = 84.0;

/// One line of either column
struct Line {
    index: usize,
    /// How many: what is left to sell, a market's stock, the amount in the basket
    count: Option<i64>,
    price: i64,
    /// The price before the player's discount, when it differs
    base: Option<i64>,
    /// A barter's costs are for this many
    times: i64,
}

impl NpcShop {
    /// The rows a panel on this screen shows, for the keys to scroll by
    pub(super) fn set_panel_rows(&mut self, ui: &UiFrame) {
        let row_h = self.panel_row_h();
        let fixed =
            2.0 * panel::PAD + HEADER_H + style::line(ui) + 2.0 * panel::BAR_GAP + panel::BAR_H;
        let room = ui.ctx.screen_height * PANEL_SHARE - panel::EDGE - fixed;
        let most = if self.shop.is_barter() {
            BARTER_ROWS
        } else {
            MAX_ROWS
        };
        self.panel_rows = Some(((room / row_h) as usize).clamp(1, most));
    }

    fn panel_row_h(&self) -> f32 {
        if self.shop.is_barter() {
            2.0 * panel::ROW_H
        } else {
            panel::ROW_H
        }
    }

    pub(super) fn build_large(
        &mut self,
        ui: &mut UiFrame,
        ctx: &BuildCtx,
        events: &mut Vec<GameEvent>,
    ) {
        let rows = self.layout().input_rows;
        let rows_h = rows as f32 * self.panel_row_h();
        let line = style::line(ui);
        let h = 2.0 * panel::PAD + HEADER_H + rows_h + line + 2.0 * panel::BAR_GAP + panel::BAR_H;
        let rect = panel::at_bottom(ui, h);
        let inner = panel::frame(ui, INPUT_WIN_ID, rect);

        let list_w = ((inner.w - COLUMN_GAP) * LIST_SHARE).floor();
        let basket_x = inner.x + list_w + COLUMN_GAP;
        let basket_w = inner.w - list_w - COLUMN_GAP;
        let selling = self.shop.mode == Some(NpcShopMode::Sell);
        let titles = match (selling, self.shop.is_barter()) {
            (true, _) => ("Your items", "To sell"),
            (_, true) => ("On offer", "To exchange"),
            _ => ("For sale", "To buy"),
        };
        let header = style::baseline(ui, inner.y + 2.0);
        style::text_bold(ui, inner.x, header, titles.0, style::ACCENT);
        style::text_bold(ui, basket_x, header, titles.1, style::ACCENT);
        if selling {
            let on = if self.drag_all { "on" } else { "off" };
            let toggle = Button {
                id: DRAG_ALL_CHECK_ID,
                press: None,
                label: &format!("Whole stacks: {on}"),
                picked: false,
                off: false,
            };
            let r = Rect::new(
                inner.x + list_w - TOGGLE_W,
                inner.y - 4.0,
                TOGGLE_W,
                HEADER_H,
            );
            if panel::button(ui, r, &toggle) {
                self.drag_all = !self.drag_all;
            }
        }
        if !self.shop.is_barter() {
            let total = zeny(self.shop.basket_total());
            let x = inner.x + inner.w - style::measure_bold(ui, &total);
            style::text_bold(ui, x, header, &total, style::TEXT);
        }

        let list = Rect::new(inner.x, inner.y + HEADER_H, list_w, rows_h);
        let basket = Rect::new(basket_x, list.y, basket_w, rows_h);
        self.list_column(ui, ctx, list, events);
        self.basket_column(ui, ctx, basket, events);

        // under the lists: the picked line in full, as a row cuts a long name, and the player's zeny
        let y = list.y + rows_h + panel::BAR_GAP;
        let baseline = style::baseline(ui, y);
        let have = format!("You have {}", zeny(i64::from(ctx.character.inventory.zeny)));
        let have_w = style::measure(ui, &have);
        style::text(ui, inner.x + inner.w - have_w, baseline, &have, style::DIM);
        let picked = match self.focus {
            Focus::Basket => self.shop.basket.get(self.basket_pick),
            _ => None,
        }
        .map(|line| line.source_index)
        .or(self.shop.selected_index);
        if let Some(index) = picked {
            let name = self.item_display_name(index, ctx);
            let name = style::fit(ui, &name, inner.w - have_w - COLUMN_GAP);
            style::text(ui, inner.x, baseline, &name, style::TEXT);
        }

        let bar = Rect::new(
            inner.x,
            inner.y + inner.h - panel::BAR_H,
            inner.w,
            panel::BAR_H,
        );
        let empty = self.shop.basket.is_empty();
        let mut take = Button::new(MOVE_BTN_ID, Press::Confirm, "Add");
        match self.focus {
            Focus::Basket => take.label = "Take out",
            // A presses the button the keys are on
            Focus::Buttons { .. } => take.press = None,
            Focus::List => {}
        }
        let action = match (selling, self.shop.is_barter()) {
            (true, _) => "Sell",
            (_, true) => "Exchange",
            _ => "Buy",
        };
        let mut buy = Button::new(BUY_SELL_BTN_ID, Press::Start, action);
        buy.off = empty;
        buy.picked = self.focus == Focus::Buttons { cancel: false };
        let mut cancel = Button::new(CANCEL_BTN_ID, Press::Cancel, "Leave");
        cancel.picked = self.focus == Focus::Buttons { cancel: true };
        match panel::bar(ui, bar, &[take, buy, cancel]) {
            Some(0) if self.focus == Focus::Basket => self.drop_on_input(self.basket_pick, ctx),
            Some(0) => {
                if let Some(index) = self.shop.selected_index {
                    self.drop_on_output(index, ctx);
                }
            }
            Some(1) => self.confirm(ctx, events),
            Some(_) => events.push(GameEvent::RequestNpcShopClose),
            None => {}
        }
    }

    fn list_column(
        &mut self,
        ui: &mut UiFrame,
        ctx: &BuildCtx,
        r: Rect,
        events: &mut Vec<GameEvent>,
    ) {
        let lines = self.list_indices();
        let rows = self.layout().input_rows;
        let ids = (SCROLL_UP_ID, SCROLL_DOWN_ID);
        let wheel = wheel_step(ui, r);
        let w = panel::scrolled(
            ui,
            r,
            ids,
            wheel,
            &mut self.scroll_offset,
            lines.len(),
            rows,
        );
        if lines.is_empty() {
            let baseline = panel::row_baseline(ui, Rect::new(r.x, r.y, r.w, panel::ROW_H));
            style::text(ui, r.x, baseline, "Nothing here", style::DIM);
        }
        let mut moved = None;
        for (row, &index) in lines.iter().skip(self.scroll_offset).take(rows).enumerate() {
            let row_h = self.panel_row_h();
            let at = Rect::new(r.x, r.y + row as f32 * row_h, w, row_h);
            let picked = self.focus == Focus::List && self.shop.selected_index == Some(index);
            let resp = panel::row(ui, WidgetId(ITEM_BASE_ID + row as u32), at, picked);
            let price = i64::from(self.shop.item_price(index));
            let base = i64::from(self.shop.item_base_price(index));
            let line = Line {
                index,
                count: match self.shop.mode {
                    Some(NpcShopMode::Sell) => {
                        Some(i64::from(self.shop.sell_item_remaining(index)))
                    }
                    _ => self.shop.stock_left(index).map(i64::from),
                },
                price,
                base: (base != price).then_some(base),
                times: 1,
            };
            self.draw_line(ui, ctx, at, &line);
            if resp.clicked() {
                moved = Some(index);
            }
            if resp.right_clicked() || (picked && ui.ctx.pad_info) {
                self.show_info(index, events);
            }
        }
        if let Some(index) = moved {
            self.focus = Focus::List;
            self.shop.selected_index = Some(index);
            self.drop_on_output(index, ctx);
        }
    }

    fn basket_column(
        &mut self,
        ui: &mut UiFrame,
        ctx: &BuildCtx,
        r: Rect,
        events: &mut Vec<GameEvent>,
    ) {
        let total = self.shop.basket.len();
        let rows = self.layout().output_rows;
        let ids = (OUT_SCROLL_UP_ID, OUT_SCROLL_DOWN_ID);
        let wheel = wheel_step(ui, r);
        let offset = &mut self.output_scroll_offset;
        let w = panel::scrolled(ui, r, ids, wheel, offset, total, rows);
        let mut moved = None;
        for (row, at) in (self.output_scroll_offset..total).take(rows).enumerate() {
            let row_h = self.panel_row_h();
            let area = Rect::new(r.x, r.y + row as f32 * row_h, w, row_h);
            let picked = self.focus == Focus::Basket && self.basket_pick == at;
            let resp = panel::row(ui, WidgetId(BASKET_BASE_ID + row as u32), area, picked);
            let index = self.shop.basket[at].source_index;
            let count = i64::from(self.shop.basket[at].quantity);
            let line = Line {
                index,
                count: Some(count),
                price: i64::from(self.shop.item_price(index)) * count,
                base: None,
                times: count,
            };
            self.draw_line(ui, ctx, area, &line);
            if resp.clicked() {
                moved = Some(at);
            }
            if resp.right_clicked() || (picked && ui.ctx.pad_info) {
                self.show_info(index, events);
            }
        }
        if let Some(at) = moved {
            self.focus = Focus::Basket;
            self.basket_pick = at;
            self.drop_on_input(at, ctx);
        }
    }

    fn show_info(&self, index: usize, events: &mut Vec<GameEvent>) {
        if let Some(item) = self.shop.item_at(index) {
            events.push(GameEvent::ShowItemInfoDirect {
                item: Box::new(item.clone()),
            });
        }
    }

    /// An item's icon, name, count and price; under them a barter's costs, and its zeny in the price's place
    fn draw_line(&self, ui: &mut UiFrame, ctx: &BuildCtx, r: Rect, line: &Line) {
        let top = Rect::new(r.x, r.y, r.w, panel::ROW_H);
        let baseline = panel::row_baseline(ui, top);
        let mut right = r.x + r.w - 6.0;
        // a barter's zeny is only part of its price, often none
        if line.price > 0 || !self.shop.is_barter() {
            let price = zeny(line.price);
            right -= style::measure(ui, &price);
            style::text(ui, right, baseline, &price, style::TEXT);
            // a discount only where the name keeps most of the row
            if let Some(base) = line.base {
                let base = format!("{} >", format_thousands(base));
                let w = style::measure(ui, &base) + 6.0;
                if right - w - (r.x + panel::NAME_X) > r.w * 0.45 {
                    right -= w;
                    style::text(ui, right, baseline, &base, style::DIM);
                }
            }
            right -= 10.0;
        }
        let icon = self.shop.item_icon_path(line.index);
        let known = self.shop.item_is_identified(line.index);
        let name = self.item_display_name(line.index, ctx);
        panel::item(ui, top, (icon, known), &name, line.count, right);
        if self.shop.is_barter() {
            let under = Rect::new(r.x, r.y + panel::ROW_H - 4.0, r.w, panel::ROW_H);
            self.draw_costs(ui, ctx, under, line);
        }
    }

    fn draw_costs(&self, ui: &mut UiFrame, ctx: &BuildCtx, r: Rect, line: &Line) {
        let baseline = panel::row_baseline(ui, r);
        let costs = self
            .shop
            .barter
            .get(line.index)
            .map_or(&[][..], |b| &b.costs);
        // many costs stand closer rather than run out of the row
        let x = r.x + panel::NAME_X;
        let step = COST_W.min((r.x + r.w - x) / costs.len().max(1) as f32);
        for (k, cost) in costs.iter().enumerate() {
            let x = x + k as f32 * step;
            let y = r.y + ((r.h - ICON_SIZE) / 2.0).floor();
            if let Some(path) = ctx.data.item_icon_path(cost.item_id) {
                draw_item_icon(ui, path, x, y, true);
            }
            let amount = i64::from(cost.amount) * line.times;
            let text = format!("x{amount}");
            if style::measure(ui, &text) <= step - ICON_SIZE - 4.0 {
                style::text(ui, x + ICON_SIZE + 2.0, baseline, &text, style::DIM);
            } else {
                // a large one in the small letters, whole: a cut number says another
                ui.text(x + ICON_SIZE + 2.0, baseline, &text, style::DIM);
            }
            if cost.refine > 0 {
                ui.text(x, y + 10.0, &format!("+{}", cost.refine), style::TEXT);
            }
            let icon = Rect::new(x, y, step, ICON_SIZE);
            if icon.contains(ui.ctx.mouse_x, ui.ctx.mouse_y) && ui.pointer_available() {
                let name = ctx.data.item_name_for(cost.item_id, true);
                ui.tooltip(
                    x + ICON_SIZE / 2.0,
                    y,
                    &cost_label(&name, cost.refine, amount),
                );
            }
        }
    }
}

fn zeny(amount: i64) -> String {
    format!("{} z", format_thousands(amount))
}
