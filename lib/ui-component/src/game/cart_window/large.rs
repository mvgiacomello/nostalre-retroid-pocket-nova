//! The cart as the frameless HUD draws it: the storage's panel with the cart on its left and the bag on its right.
//! There is no window to drag items from, so a tap or A moves one to the other side.
use super::*;
use crate::game::panel::{self, Button, Press};
use crate::game::storage_window::large::{Ids, Layout, entries};
use nostalre_game::character::Character;
use nostalre_game::data_table::DataTable;
use nostalre_ui::context::PhysicalKeyCode as KeyCode;

const IDS: Ids = Ids {
    tabs: TAB_BASE_ID,
    scrolls: [
        (CART_SCROLL_UP_ID, CART_SCROLL_DOWN_ID),
        (BAG_SCROLL_UP_ID, BAG_SCROLL_DOWN_ID),
    ],
    rows: [ROW_BASE_ID, BAG_ROW_BASE_ID],
};

impl CartWindow {
    pub(super) fn build_large(
        &mut self,
        ui: &mut UiFrame,
        character: &mut Character,
        data: &DataTable,
    ) -> Vec<GameEvent> {
        let mut events = Vec::new();
        let asking = self.qty_dialog.is_some();
        let pressed = |code| !asking && ui.ctx.pressed_codes.contains(&code);
        let turn = isize::from(pressed(KeyCode::PageDown)) - isize::from(pressed(KeyCode::PageUp));

        let layout = Layout::on(ui);
        let rect = panel::at_bottom(ui, layout.height);
        let inner = panel::frame(ui, CART_WINDOW_ID, rect);
        self.sides.tabs(ui, &IDS, &mut self.tab, inner, turn);

        let cart = &character.cart;
        let lists = [
            entries(cart.all_items(), self.tab, data, character),
            entries(character.inventory.all_items(), self.tab, data, character),
        ];
        let load = format!(
            "{}/{}  {}/{} weight",
            cart.count,
            cart.max_count,
            cart.weight / 10,
            cart.max_weight / 10
        );
        let full = cart.max_count > 0 && cart.count >= cart.max_count;
        let titles = [("Cart", load, full), ("Bag", String::new(), false)];
        let mut moved = self.sides.build(
            ui,
            &IDS,
            inner,
            (&titles, &lists),
            layout.rows,
            asking,
            &mut events,
        );

        let side = usize::from(self.sides.on_own);
        let bar = Rect::new(
            inner.x,
            inner.y + inner.h - panel::BAR_H,
            inner.w,
            panel::BAR_H,
        );
        let take = if side == 0 { "Take out" } else { "Put in" };
        let buttons = [
            Button::new(MOVE_BTN_ID, Press::Confirm, take),
            Button::new(LEAVE_BTN_ID, Press::Cancel, "Leave"),
        ];
        match panel::bar(ui, bar, &buttons) {
            Some(0) => moved = Some((side, self.sides.picks[side])),
            Some(_) => {
                character.cart.close();
                return events;
            }
            None => {}
        }

        let picked = moved.and_then(|(side, at)| Some((side, lists[side].get(at)?)));
        if let Some((side, entry)) = picked {
            let (index, count) = (entry.item.index, entry.item.count);
            let kind = if side == 0 {
                PendingCartMove::ToBody { index }
            } else {
                PendingCartMove::FromBody { index }
            };
            if count > 1 {
                self.open_qty_dialog(kind, count, &entry.item.name);
                // the press that asked how many does not answer it too
                ui.ctx.key_enter = false;
                ui.ctx.mouse_clicked = false;
            } else {
                events.push(kind.event(1));
            }
        }
        events
    }
}
