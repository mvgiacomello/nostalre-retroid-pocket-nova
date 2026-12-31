//! The frameless HUD's dialogs at the screens they must fit, and the ways to press them.
//! `NOSTALRE_UI_SHOTS=<folder>` saves the pictures.

use crate::game::cart_window::CartWindow;
use crate::game::confirm_dialog::{ConfirmDialog, ConfirmResult};
use crate::game::input_dialog::{InputDialog, InputDialogConfig, InputDialogLayout};
use crate::game::map_missing_window::MapMissingWindow;
use crate::game::npc_dialog::NpcDialog;
use crate::game::npc_shop::NpcShop;
use crate::game::storage_window::StorageWindow;
use crate::game::system_menu::SystemMenu;
use crate::menu::layouts::{SCREENS, forge_too, look};
use crate::{BuildCtx, InGameWindow};
use nostalre_game::character::Character;
use nostalre_game::data_table::DataTable;
use nostalre_game::event::{BarterCost, BarterItem, GameEvent};
use nostalre_game::item::{InventoryTab, Item, ItemType};
use nostalre_game::npc_shop::{ShopBuyItem, ShopKind, ShopSellItem};
use nostalre_ui::context::{PhysicalKeyCode, UiContext};
use nostalre_ui::frame::{UiFrame, WidgetId, WindowOrder};
use nostalre_ui::layout_check::{Shot, atlas_at, meet};
use nostalre_ui::rect::Rect;
use nostalre_ui::state::StateCache;
use nostalre_ui::test_support::frame_at;

const NPC: u32 = 7;
const TALK: &str = "[Kafra Employee]\nWelcome to the ^0000FFKafra Corporation^000000. We are always \
    here to help the adventurers of Rune-Midgarts, whatever the hour and whatever the weather may be.\n\
    How may I be of service?";

/// One screen the dialogs are drawn on, with a controller in hand
struct Stage {
    ctx: UiContext,
    state: StateCache,
    character: Character,
    data: DataTable,
    dpi: f32,
}

impl Stage {
    fn at((w, h, dpi): (f32, f32, f32)) -> Self {
        let mut ctx = UiContext::new(w, h);
        ctx.frameless = true;
        ctx.theme = look(dpi);
        ctx.pad_labels = true;
        Self {
            ctx,
            state: StateCache::new(),
            character: Character::new(),
            data: DataTable::new(),
            dpi,
        }
    }

    fn nova() -> Self {
        Self::at(SCREENS[1])
    }

    fn frame<T>(
        &mut self,
        mut build: impl FnMut(&mut UiFrame, &mut Character, &DataTable) -> T,
    ) -> (T, Shot) {
        let atlas = atlas_at(self.dpi);
        let mut ui = frame_at(&mut self.ctx, &mut self.state, atlas);
        let out = build(&mut ui, &mut self.character, &self.data);
        let shot = Shot::take(ui, atlas);
        (out, shot)
    }

    fn talk(&mut self, dialog: &mut NpcDialog) -> (Vec<GameEvent>, Shot) {
        self.frame(|ui, character, data| dialog.build(ui, &mut BuildCtx::test(character, data)))
    }

    /// Presses the middle of `r`: the pointer comes over it, then clicks
    fn tap<T>(&mut self, r: Rect, mut build: impl FnMut(&mut Self) -> T) -> T {
        (self.ctx.mouse_x, self.ctx.mouse_y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        build(self);
        self.ctx.mouse_clicked = true;
        let out = build(self);
        self.ctx.mouse_clicked = false;
        out
    }
}

fn name(what: &str, screen: (f32, f32, f32)) -> String {
    format!("{what}-{}x{}", screen.0 as u32, screen.1 as u32)
}

/// Whether `words` are drawn; the pictures' texts lose their narrow spaces
fn shows(shot: &Shot, words: &str) -> bool {
    let bare = |t: &str| t.replace(' ', "");
    shot.texts
        .iter()
        .any(|t| bare(&t.text).contains(&bare(words)))
}

fn asks(choices: usize) -> NpcDialog {
    let mut dialog = NpcDialog::new();
    dialog.dialog.open_text(NPC, TALK);
    let items = (1..=choices)
        .map(|i| match i {
            1 => "^FF0000Save^000000 this place as my respawn point".into(),
            2 => {
                "Use the teleport service to a town of my choosing, and pay the fee for it at once"
                    .into()
            }
            i => format!("Choice {i}"),
        })
        .collect();
    dialog.dialog.show_menu(NPC, items);
    dialog
}

fn number() -> NpcDialog {
    let mut dialog = NpcDialog::new();
    dialog.dialog.open_text(NPC, TALK);
    dialog.dialog.wait_for_number_input(NPC);
    dialog
}

#[test]
fn a_talk_fits_every_screen_whatever_it_asks() {
    for screen in SCREENS {
        let mut stage = Stage::at(screen);
        let mut next = NpcDialog::new();
        next.dialog.open_text(NPC, TALK);
        next.dialog.wait_for_next(NPC);
        let mut long = NpcDialog::new();
        long.dialog.open_text(NPC, &TALK.repeat(6));
        long.dialog.wait_for_close();
        let mut deal = NpcDialog::new();
        deal.dialog.show_deal_type(NPC);
        let mut string = NpcDialog::new();
        string.dialog.open_text(NPC, TALK);
        string.dialog.wait_for_string_input(NPC);
        let mut alone = NpcDialog::new();
        alone.dialog.show_menu(NPC, vec!["Yes".into(), "No".into()]);
        for (what, dialog) in [
            ("talk-next", &mut next),
            ("talk-long", &mut long),
            ("talk-choices", &mut asks(3)),
            ("talk-many-choices", &mut asks(30)),
            ("talk-only-choices", &mut alone),
            ("talk-deal", &mut deal),
            ("talk-number", &mut number()),
            ("talk-string", &mut string),
        ] {
            stage.state = StateCache::new();
            stage.talk(dialog);
            let (_, shot) = stage.talk(dialog);
            shot.check(&name(what, screen));
        }
    }
}

#[test]
fn the_talk_is_a_wide_panel_low_on_the_screen_with_the_buttons_glyphs() {
    let mut stage = Stage::nova();
    let mut dialog = asks(3);
    let (_, shot) = stage.talk(&mut dialog);
    assert!(!dialog.text_scrolls(), "the right stick stays the cursor");
    let panel = shot.widget(WidgetId(610)).unwrap();
    assert!(panel.w > 0.85 * 853.0, "{panel:?}");
    assert!(panel.y > 300.0 && panel.y + panel.h <= 640.0, "{panel:?}");
    for row in 620..623 {
        assert!(shot.widget(WidgetId(row)).unwrap().h >= 36.0);
    }
    let caps = |shot: &Shot, cap: &str| shot.texts.iter().any(|t| t.text == cap);
    assert!(caps(&shot, "A") && caps(&shot, "B"));

    // the pad the player remapped, and the keyboard's keys without a pad
    stage.ctx.pad_caps.a = "Y";
    assert!(caps(&stage.talk(&mut asks(3)).1, "Y"));
    stage.ctx.pad_labels = false;
    let (_, shot) = stage.talk(&mut asks(3));
    assert!(caps(&shot, "Enter") && !caps(&shot, "B"));
}

#[test]
fn one_tap_on_a_choice_takes_it() {
    let mut stage = Stage::nova();
    let mut dialog = asks(3);
    let at = stage.talk(&mut dialog).1.widget(WidgetId(621)).unwrap();
    let (events, _) = stage.tap(at, |s| s.talk(&mut dialog));
    assert!(
        matches!(
            events[..],
            [GameEvent::RequestNpcMenuSelect {
                npc_id: NPC,
                choice: 2
            }]
        ),
        "{} events",
        events.len()
    );
}

#[test]
fn the_keys_reach_the_last_of_many_choices() {
    let mut stage = Stage::nova();
    let mut dialog = asks(30);
    stage.talk(&mut dialog);
    stage.ctx.key_down = true;
    for _ in 0..29 {
        stage.talk(&mut dialog);
    }
    stage.ctx.key_down = false;
    let (_, shot) = stage.talk(&mut dialog);
    assert!(shows(&shot, "Choice 30"), "the picked choice is in sight");
    stage.ctx.key_enter = true;
    let (events, _) = stage.talk(&mut dialog);
    assert!(matches!(
        events[..],
        [GameEvent::RequestNpcMenuSelect { choice: 30, .. }]
    ));
}

#[test]
fn a_long_talk_scrolls_to_its_end_and_the_next_page_starts_at_its_top() {
    let mut stage = Stage::nova();
    let mut dialog = NpcDialog::new();
    let long = format!("First words\n{}Last words", "And more\n".repeat(60));
    dialog.dialog.open_text(NPC, &long);
    dialog.dialog.wait_for_next(NPC);
    let (_, shot) = stage.talk(&mut dialog);
    assert!(shows(&shot, "First") && !shows(&shot, "Last"));
    assert!(dialog.text_scrolls(), "the right stick is the text's");
    stage.ctx.pad_scroll = 100;
    let (_, shot) = stage.talk(&mut dialog);
    assert!(!shows(&shot, "First") && shows(&shot, "Last"));

    stage.ctx.key_enter = true;
    stage.talk(&mut dialog);
    stage.ctx.key_enter = false;
    dialog
        .dialog
        .open_text(NPC, &format!("Page two\n{}", "And more\n".repeat(60)));
    assert!(shows(&stage.talk(&mut dialog).1, "Page"));
}

#[test]
fn buying_from_an_npc_is_a_choice_of_rows() {
    let mut stage = Stage::nova();
    let mut dialog = NpcDialog::new();
    dialog.dialog.show_deal_type(NPC);
    stage.ctx.key_down = true;
    stage.talk(&mut dialog);
    stage.ctx.key_down = false;
    stage.ctx.key_enter = true;
    let (events, _) = stage.talk(&mut dialog);
    assert!(matches!(
        events[..],
        [GameEvent::RequestNpcDealType { deal_type: 1, .. }]
    ));
}

fn amount() -> InputDialog {
    let config = InputDialogConfig {
        layout: InputDialogLayout::ItemCount {
            item_name: "Leaf of the Old Yggdrasil from the World Tree's Highest Branch".into(),
        },
        escape_cancels: true,
        default_value: "5".into(),
        max_len: 5,
        numeric_only: true,
        max_value: Some(120),
    };
    InputDialog::new(config, WidgetId(3808))
}

#[test]
fn an_amount_needs_no_keyboard() {
    let mut stage = Stage::nova();
    let mut dialog = amount();
    let show = |s: &mut Stage, d: &mut InputDialog| s.frame(|ui, _, _| d.build(ui));
    let (_, shot) = show(&mut stage, &mut dialog);
    shot.check("amount-853x640");
    let number = shot.widget(WidgetId(3808)).unwrap();
    assert!(
        !shot.typing,
        "the on-screen keyboard waits for a tap on the number"
    );
    for (id, after) in [(7303, "15"), (7301, "14"), (7304, "120"), (7300, "110")] {
        let r = shot.widget(WidgetId(id)).unwrap();
        assert!(r.w >= 44.0 && r.h >= 40.0, "{r:?}");
        stage.tap(r, |s| show(s, &mut dialog));
        assert_eq!(dialog.value_str(), after);
    }
    let (_, shot) = stage.tap(number, |s| show(s, &mut dialog));
    assert!(shot.typing);
}

/// The Nova's keyboard leaves the top 247 of 640
#[test]
fn what_is_typed_in_a_dialog_shows_over_the_on_screen_keyboard() {
    let clear = |s: &Stage, field: Rect| {
        let (top, end) = (field.y - s.ctx.lift(), 640.0 - s.ctx.keyboard_h);
        assert!(top >= 0.0 && top + field.h <= end, "{field:?}");
    };
    let mut stage = Stage::nova();
    stage.ctx.keyboard_h = 393.0;
    let mut dialog = amount();
    let show = |s: &mut Stage, d: &mut InputDialog| s.frame(|ui, _, _| d.build(ui));
    let (_, shot) = show(&mut stage, &mut dialog);
    let number = shot.widget(WidgetId(3808)).unwrap();
    show(&mut stage, &mut dialog);
    let (_, shot) = stage.tap(number, |s| show(s, &mut dialog));
    assert!(shot.typing);
    clear(&stage, number);

    // a script's question, under what the NPC says
    let mut stage = Stage::nova();
    stage.ctx.keyboard_h = 393.0;
    let mut dialog = NpcDialog::new();
    dialog.dialog.open_text(NPC, TALK);
    dialog.dialog.wait_for_string_input(NPC);
    stage.talk(&mut dialog);
    let (_, shot) = stage.talk(&mut dialog);
    assert!(shot.typing);
    clear(&stage, shot.widget(WidgetId(603)).unwrap());
}

fn goods(names: &[&str]) -> Vec<ShopBuyItem> {
    let line = |(i, name): (usize, &&str)| ShopBuyItem {
        item: item(i, name),
        price: 1_250_000,
        discount_price: 950_000 - 1000 * i as i32,
    };
    names.iter().enumerate().map(line).collect()
}

fn item(i: usize, name: &str) -> Item {
    let mut item = Item::from_tables(500 + i as u32, ItemType::Healing, &DataTable::new());
    item.index = i as u16 + 2;
    item.name = name.into();
    item.count = 1234;
    item.is_identified = true;
    item
}

const GOODS: [&str; 16] = [
    "Red Potion",
    "Concentrated White Potion of the Royal Alchemists",
    "Blue Potion",
    "Fly Wing",
    "Butterfly Wing",
    "Magnifier",
    "Arrow",
    "Silver Arrow",
    "Fire Arrow",
    "Knife",
    "Cutter",
    "Main Gauche",
    "Cotton Shirt",
    "Sandals",
    "Hood",
    "Guard",
];

fn buying() -> NpcShop {
    let mut shop = NpcShop::new();
    shop.shop.open_buy(NPC, goods(&GOODS));
    for i in 0..13 {
        shop.shop.add_to_basket(i, 12 + 700 * i as i16);
    }
    shop
}

fn selling() -> NpcShop {
    let mut shop = NpcShop::new();
    let lines = GOODS.iter().enumerate().map(|(i, name)| ShopSellItem {
        item: item(i, name),
        price: 25,
        overcharge_price: 31,
    });
    shop.shop.open_sell(NPC, lines.collect());
    shop.shop.add_to_basket(3, 1000);
    shop
}

fn barter() -> NpcShop {
    let mut shop = buying();
    shop.shop.kind = ShopKind::Barter { extended: true };
    shop.shop.basket.truncate(3);
    let costs = |i: usize| {
        (0..=i % 5)
            .map(|k| BarterCost {
                item_id: 900 + k as u32,
                amount: 25,
                refine: 7 * (k as u16 % 2),
            })
            .collect()
    };
    shop.shop.barter = (0..GOODS.len())
        .map(|i| BarterItem {
            item_id: 500 + i as u32,
            item_type: 0,
            shop_index: i as u32,
            stock: Some(9999),
            zeny: 1000 * (i as u32 % 2),
            refine: 0,
            costs: costs(i),
        })
        .collect();
    shop
}

impl Stage {
    fn shop(&mut self, shop: &mut NpcShop) -> (Vec<GameEvent>, Shot) {
        self.frame(|ui, character, data| {
            shop.setup_modal(ui);
            shop.build(ui, &mut BuildCtx::test(character, data))
        })
    }
}

#[test]
fn a_shop_fits_every_screen() {
    for screen in SCREENS {
        for (what, mut shop) in [
            ("shop-buy", buying()),
            ("shop-sell", selling()),
            ("shop-barter", barter()),
        ] {
            let mut stage = Stage::at(screen);
            stage.character.inventory.zeny = 2_147_483_647;
            stage.ctx.key_down = true;
            stage.shop(&mut shop);
            stage.shop(&mut shop);
            stage.ctx.key_down = false;
            let (_, shot) = stage.shop(&mut shop);
            shot.check(&name(what, screen));
            assert!(shot.widget(WidgetId(720)).unwrap().h >= 36.0);
        }
        // a question over the panel
        let mut stage = Stage::at(screen);
        let mut shop = buying();
        stage.shop(&mut shop);
        stage.ctx.key_enter = true;
        stage.shop(&mut shop);
        stage.ctx.key_enter = false;
        let (_, shot) = stage.shop(&mut shop);
        shot.save(&name("shop-amount", screen));
    }
}

#[test]
fn a_shop_line_is_bought_with_taps_alone() {
    let mut stage = Stage::nova();
    let mut shop = NpcShop::new();
    shop.shop.open_buy(NPC, goods(&GOODS));
    let (_, shot) = stage.shop(&mut shop);
    stage.tap(shot.widget(WidgetId(721)).unwrap(), |s| s.shop(&mut shop));
    let (_, shot) = stage.shop(&mut shop);
    // the amount starts at one: +10, then OK
    stage.tap(shot.widget(WidgetId(7303)).unwrap(), |s| s.shop(&mut shop));
    stage.tap(shot.widget(WidgetId(710)).unwrap(), |s| s.shop(&mut shop));
    assert_eq!(shop.shop.basket[0].quantity, 11);
    let (events, _) = stage.tap(shot.widget(WidgetId(703)).unwrap(), |s| s.shop(&mut shop));
    assert!(matches!(&events[..],
        [GameEvent::RequestNpcShopBuy { items }] if items[..] == [(11, 501)]));
}

#[test]
fn the_keys_scroll_a_shop_by_the_rows_its_panel_shows() {
    let mut stage = Stage::nova();
    let mut shop = NpcShop::new();
    shop.shop.open_buy(NPC, goods(&GOODS));
    stage.ctx.key_down = true;
    for _ in 0..GOODS.len() {
        stage.shop(&mut shop);
    }
    stage.ctx.key_down = false;
    let (_, shot) = stage.shop(&mut shop);
    let guards = shot.texts.iter().filter(|t| t.text == "Guard").count();
    assert_eq!(guards, 2, "in its row, and in full under the list");
}

/// A stored heap and a bag, with `name`d stacks and one of something single
fn stage_with_storage(screen: (f32, f32, f32)) -> Stage {
    let mut stage = Stage::at(screen);
    let c = &mut stage.character;
    c.storage.open_with_pending(600, 600);
    for (i, name) in GOODS.iter().enumerate() {
        c.storage.add_item(item(i, name));
        c.inventory.add_item(item(i, name));
        c.cart.add_item(item(i, name));
    }
    let mut single = item(40, "Old Card Album");
    single.count = 1;
    c.inventory.add_item(single);
    c.cart_design = Some(1);
    (c.cart.count, c.cart.max_count) = (16, 100);
    stage
}

impl Stage {
    fn storage(&mut self, win: &mut StorageWindow) -> (Vec<GameEvent>, Shot) {
        self.frame(|ui, character, data| win.build(ui, &mut BuildCtx::test(character, data)))
    }

    fn press(&mut self, win: &mut StorageWindow, set: impl Fn(&mut UiContext)) -> Vec<GameEvent> {
        set(&mut self.ctx);
        let (events, _) = self.storage(win);
        let c = &mut self.ctx;
        (c.key_enter, c.key_right, c.key_down) = (false, false, false);
        c.pressed_codes.clear();
        events
    }
}

#[test]
fn the_storage_fits_every_screen() {
    for screen in SCREENS {
        let mut stage = stage_with_storage(screen);
        let mut win = StorageWindow::new();
        stage.storage(&mut win);
        let (_, shot) = stage.storage(&mut win);
        shot.check(&name("storage", screen));
        assert!(shot.widget(WidgetId(3850)).unwrap().h >= 36.0);
    }
}

#[test]
fn a_controller_moves_items_between_storage_bag_and_cart() {
    let mut stage = stage_with_storage(SCREENS[1]);
    let mut win = StorageWindow::new();
    stage.storage(&mut win);
    // A asks how many of the stack, all of it to begin with, and A again takes them
    assert!(stage.press(&mut win, |c| c.key_enter = true).is_empty());
    let events = stage.press(&mut win, |c| c.key_enter = true);
    assert!(matches!(
        events[..],
        [GameEvent::RequestMoveItemStoreToBody {
            index: 2,
            count: 1234
        }]
    ));

    // the bag's last, one of a kind: no question
    stage.press(&mut win, |c| c.key_right = true);
    for _ in 0..20 {
        stage.press(&mut win, |c| c.key_down = true);
    }
    let (_, shot) = stage.storage(&mut win);
    assert!(shows(&shot, "Old Card Album"));
    let events = stage.press(&mut win, |c| c.key_enter = true);
    assert!(matches!(
        events[..],
        [GameEvent::RequestMoveItemBodyToStore {
            index: 42,
            count: 1
        }]
    ));

    // X: the cart in the bag's place
    stage.press(&mut win, |c| c.pressed_codes.push(PhysicalKeyCode::KeyX));
    stage.press(&mut win, |c| c.key_enter = true);
    let events = stage.press(&mut win, |c| c.key_enter = true);
    assert!(matches!(
        events[..],
        [GameEvent::RequestMoveItemCartToStore { index: 2, .. }]
    ));
}

#[test]
fn a_tap_stores_an_item_and_the_tabs_turn() {
    let mut stage = stage_with_storage(SCREENS[1]);
    let mut win = StorageWindow::new();
    let (_, shot) = stage.storage(&mut win);
    stage.tap(shot.widget(WidgetId(3851)).unwrap(), |s| {
        s.storage(&mut win)
    });
    let (_, shot) = stage.storage(&mut win);
    let ok = shot.widget(WidgetId(3807)).expect("asks how many");
    let (events, _) = stage.tap(ok, |s| s.storage(&mut win));
    assert!(matches!(
        events[..],
        [GameEvent::RequestMoveItemBodyToStore { index: 3, .. }]
    ));
    stage.press(&mut win, |c| {
        c.pressed_codes.push(PhysicalKeyCode::PageDown)
    });
    assert_eq!(win.active_tab(), InventoryTab::Equip);
}

#[test]
fn the_cart_fits_and_a_controller_moves_items_both_ways() {
    for screen in SCREENS {
        let mut stage = stage_with_storage(screen);
        stage.character.storage.clear();
        stage.character.cart.open();
        let mut win = CartWindow::new();
        let mut frame = |set: fn(&mut UiContext)| {
            set(&mut stage.ctx);
            let out = stage
                .frame(|ui, character, data| win.build(ui, &mut BuildCtx::test(character, data)));
            let c = &mut stage.ctx;
            (c.key_enter, c.key_right, c.key_down) = (false, false, false);
            out
        };
        frame(|_| {});
        let (_, shot) = frame(|_| {});
        shot.check(&name("cart", screen));

        // a stack asks how many, and A again takes them all
        assert!(frame(|c| c.key_enter = true).0.is_empty());
        let (events, _) = frame(|c| c.key_enter = true);
        assert!(matches!(
            events[..],
            [GameEvent::RequestMoveItemCartToBody {
                index: 2,
                count: 1234
            }]
        ));

        // the bag's last, one of a kind: no question
        frame(|c| c.key_right = true);
        for _ in 0..20 {
            frame(|c| c.key_down = true);
        }
        let (events, _) = frame(|c| c.key_enter = true);
        assert!(matches!(
            events[..],
            [GameEvent::RequestMoveItemBodyToCart {
                index: 42,
                count: 1
            }]
        ));
    }
}

/// The storage's own panel has the cart behind X: two panels never stand on each other
#[test]
fn the_carts_panel_waits_while_the_storage_is_open() {
    let mut stage = stage_with_storage(SCREENS[1]);
    stage.character.cart.open();
    let mut win = CartWindow::new();
    let (_, shot) =
        stage.frame(|ui, character, data| win.build(ui, &mut BuildCtx::test(character, data)));
    assert!(shot.widget(WidgetId(1800)).is_none());
    let character = &mut stage.character;
    assert!(!win.owns_keyboard(&BuildCtx::test(character, &stage.data)));
}

/// Select+B, with no cursor to click on the line
#[test]
fn a_controller_reads_what_the_picked_line_is() {
    let mut stage = stage_with_storage(SCREENS[1]);
    let mut win = StorageWindow::new();
    stage.storage(&mut win);
    let events = stage.press(&mut win, |c| c.pad_info = true);
    assert!(matches!(events[..], [GameEvent::ShowItemInfoDirect { .. }]));
    // not while it asks how many: what the line is would lie over the question
    stage.ctx.pad_info = false;
    stage.press(&mut win, |c| c.key_enter = true);
    stage.ctx.key_enter = false;
    assert!(win.owns_keyboard(&BuildCtx::test(&mut stage.character, &stage.data)));
    assert!(stage.press(&mut win, |c| c.pad_info = true).is_empty());
    stage.ctx.pad_info = false;

    let mut shop = NpcShop::new();
    shop.shop.open_buy(NPC, goods(&GOODS));
    stage.shop(&mut shop);
    stage.ctx.key_down = true;
    stage.shop(&mut shop);
    stage.ctx.key_down = false;
    stage.ctx.pad_info = true;
    let (events, _) = stage.shop(&mut shop);
    assert!(matches!(events[..], [GameEvent::ShowItemInfoDirect { .. }]));
}

/// A finger dragging a list moves its rows with it, and a tap then takes the row under it
#[test]
fn a_finger_drags_the_storages_lists() {
    let mut stage = stage_with_storage(SCREENS[1]);
    let mut win = StorageWindow::new();
    stage.storage(&mut win);
    let (_, shot) = stage.storage(&mut win);
    let row = shot.widget(WidgetId(3852)).unwrap();
    let (x, y) = (row.x + row.w / 2.0, row.y + row.h / 2.0);
    assert!(stage.ctx.scroll_areas.iter().any(|r| r.contains(x, y)));
    (stage.ctx.mouse_x, stage.ctx.mouse_y) = (x, y);
    // two rows and a bit
    stage.ctx.drag_scroll = 80.0;
    stage.storage(&mut win);
    let (events, _) = stage.tap(row, |s| s.storage(&mut win));
    assert!(events.is_empty(), "asks how many first");
    let events = stage.press(&mut win, |c| c.key_enter = true);
    assert!(matches!(
        events[..],
        [GameEvent::RequestMoveItemBodyToStore { index: 6, .. }]
    ));
}

fn press_key(stage: &mut Stage, set: impl Fn(&mut UiContext)) {
    set(&mut stage.ctx);
}

fn no_keys(stage: &mut Stage) {
    let c = &mut stage.ctx;
    (c.key_enter, c.key_up, c.key_down) = (false, false, false);
    (c.key_left, c.key_right) = (false, false);
}

/// The list the player dies into: its first choice marked, the D-pad and A, and a question before leaving
#[test]
fn a_controller_walks_the_death_menu() {
    for screen in SCREENS {
        let mut stage = Stage::at(screen);
        let mut menu = SystemMenu::new();
        // its kRO pictures are loaded: the frameless HUD draws none of them
        menu.has_grf_textures = true;
        menu.open_dead();
        menu.can_resurrect = true;
        let mut frame = |stage: &mut Stage, set: fn(&mut UiContext)| {
            press_key(stage, set);
            let out = stage.frame(|ui, c, data| menu.build(ui, &mut BuildCtx::test(c, data)));
            no_keys(stage);
            out
        };
        frame(&mut stage, |_| {});
        let (_, shot) = frame(&mut stage, |_| {});
        shot.check(&name("death", screen));
        for words in [
            "Return to the save point",
            "Leave the game",
            "Choose",
            "Chat",
        ] {
            assert!(shows(&shot, words), "{screen:?}: {words}");
        }
        assert!(!shows(&shot, "Windows"));
        // Start is the chat line's (@revive), not this list's answer
        assert!(!stage.ctx.panel_up);
        let (events, _) = frame(&mut stage, |c| c.key_enter = true);
        assert!(matches!(events[..], [GameEvent::ReturnToSavePoint]));

        for _ in 0..5 {
            frame(&mut stage, |c| c.key_down = true);
        }
        frame(&mut stage, |c| c.key_enter = true);
        let (_, shot) = frame(&mut stage, |_| {});
        shot.check(&name("death-confirm", screen));
        assert!(shows(&shot, "Leave the game?") && shows(&shot, "Cancel"));
        // right to Cancel, which A presses: back on the list
        frame(&mut stage, |c| c.key_right = true);
        let (events, _) = frame(&mut stage, |c| c.key_enter = true);
        assert!(events.is_empty());
        frame(&mut stage, |_| {});
        // asked again, OK is marked again
        frame(&mut stage, |c| c.key_enter = true);
        frame(&mut stage, |_| {});
        let (events, _) = frame(&mut stage, |c| c.key_enter = true);
        assert!(matches!(events[..], [GameEvent::QuitGame]), "{events:?}");
    }
}

/// A question over the death menu takes every tap: a row of the list that shows round it is not pressed
#[test]
fn a_question_covers_the_death_menu_for_a_finger() {
    let mut stage = Stage::nova();
    let mut menu = SystemMenu::new();
    let mut offer = ConfirmDialog::new();
    let both = |s: &mut Stage, menu: &mut SystemMenu, offer: &mut ConfirmDialog| {
        s.frame(|ui, c, data| {
            let z = ui.get_z_order();
            ui.compute_hovered_window(&z);
            let events = menu.build(ui, &mut BuildCtx::test(c, data));
            offer.build(ui);
            events
        })
    };
    // an earlier question: what it covers with is known to the screen before the list is
    offer.show_confirm("Join the party?");
    both(&mut stage, &mut menu, &mut offer);
    both(&mut stage, &mut menu, &mut offer);
    offer.dismiss();
    both(&mut stage, &mut menu, &mut offer);

    menu.open_dead();
    menu.can_resurrect = true;
    both(&mut stage, &mut menu, &mut offer);
    both(&mut stage, &mut menu, &mut offer);
    offer.show_confirm("Accept resurrection?");
    both(&mut stage, &mut menu, &mut offer);
    let (_, shot) = both(&mut stage, &mut menu, &mut offer);
    // the save point's and the way out's, whose edges stand out over and under the question
    let [first, last] = [504, 503].map(|id| shot.widget(WidgetId(id)).unwrap());
    let edges = [first.y, last.y + last.h - 2.0];
    for edge in edges.map(|y| Rect::new(first.x, y, first.w, 2.0)) {
        let (events, _) = stage.tap(edge, |s| both(s, &mut menu, &mut offer));
        assert!(events.is_empty(), "{events:?}");
        assert!(menu.death_menu_shown() && offer.asks());
    }
}

/// The question before leaving goes with the death it was asked in: the next one starts on the list
#[test]
fn a_new_death_asks_nothing_yet() {
    let mut stage = Stage::nova();
    let mut menu = SystemMenu::new();
    menu.open_dead();
    let mut frame = |menu: &mut SystemMenu, set: fn(&mut UiContext)| {
        press_key(&mut stage, set);
        let out = stage.frame(|ui, c, data| menu.build(ui, &mut BuildCtx::test(c, data)));
        no_keys(&mut stage);
        out
    };
    frame(&mut menu, |_| {});
    for _ in 0..5 {
        frame(&mut menu, |c| c.key_down = true);
    }
    frame(&mut menu, |c| c.key_enter = true);
    assert!(!menu.death_menu_shown());
    // resurrected meanwhile, and dead again
    menu.close_dead();
    menu.open_dead();
    let (_, shot) = frame(&mut menu, |_| {});
    assert!(shows(&shot, "You have died") && !shows(&shot, "Leave the game?"));
}

/// A message over the character select has the keys to itself: the A that closes it picks no character
#[test]
fn a_message_over_the_account_screens_is_answered_alone() {
    use crate::account::char_select_window::CharSelectWindow;
    let mut stage = Stage::nova();
    let mut select = CharSelectWindow::new(Vec::new());
    let mut dialog = ConfirmDialog::new();
    dialog.show("No map server is running yet.", false, |_| {});
    let mut frame = |dialog: &mut ConfirmDialog, set: fn(&mut UiContext)| {
        press_key(&mut stage, set);
        let out = stage.frame(|ui, _, _| dialog.over(ui, |ui| select.build(ui)));
        no_keys(&mut stage);
        stage.ctx.key_escape = false;
        out.0
    };
    assert!(frame(&mut dialog, |_| {}).is_empty());
    assert!(frame(&mut dialog, |c| c.key_enter = true).is_empty());
    assert!(!dialog.asks());
    // the next one is the screen's
    assert_eq!(frame(&mut dialog, |c| c.key_enter = true).len(), 1);

    dialog.show("Disconnected", false, |_| {});
    assert!(frame(&mut dialog, |c| c.key_escape = true).is_empty());
    assert!(!dialog.asks());
    // one without buttons stays, and nothing goes on under it
    dialog.show_message("Please wait...");
    assert!(frame(&mut dialog, |c| c.key_enter = true).is_empty());
    assert!(dialog.state.is_some());
}

/// A message, a question and the box that only tells, as the frameless HUD draws them
#[test]
fn messages_and_questions_fit_every_screen() {
    let long = "Gllien the Wandering Priest would like to resurrect you. You would stand up where you fell, \
        with a part of your HP. Do you accept?";
    for screen in SCREENS {
        for (what, buttons) in [("question", 2), ("message", 1), ("wait", 0)] {
            let mut stage = Stage::at(screen);
            let mut dialog = ConfirmDialog::new();
            dialog.has_grf_textures = true;
            match buttons {
                2 => dialog.show_confirm(long),
                1 => dialog.show(long, false, |_| {}),
                _ => dialog.show_message("Please wait..."),
            }
            stage.frame(|ui, _, _| dialog.build(ui));
            let (_, shot) = stage.frame(|ui, _, _| dialog.build(ui));
            shot.check(&name(what, screen));
            assert_eq!(shot.widget(WidgetId(400)).is_some(), buttons > 0);
            assert_eq!(shot.widget(WidgetId(401)).is_some(), buttons > 1);
            assert_eq!(dialog.asks(), buttons > 0);
            if buttons == 2 {
                let cancel = shot.widget(WidgetId(401)).unwrap();
                stage.tap(cancel, |s| s.frame(|ui, _, _| dialog.build(ui)));
                assert_eq!(dialog.take_result(), Some(ConfirmResult::Cancel));
            }
        }
    }
}

#[test]
fn a_controller_answers_for_a_missing_map() {
    for screen in SCREENS {
        let mut stage = Stage::at(screen);
        let mut win = MapMissingWindow::new();
        win.show("gef_dun03".into());
        stage.frame(|ui, _, _| win.build(ui));
        let (_, shot) = stage.frame(|ui, _, _| win.build(ui));
        shot.check(&name("map-missing", screen));
        stage.ctx.key_enter = true;
        let (events, _) = stage.frame(|ui, _, _| win.build(ui));
        assert!(matches!(events[..], [GameEvent::RequestMapRecoveryWarp]));
    }
}

/// The inventory window that came with the storage is not left behind when B closes it
#[test]
fn leaving_the_storage_leaves_no_inventory_window() {
    let mut stage = Stage::nova();
    stage.character.open_storage(1, 600);
    let mut win = StorageWindow::new();
    win.on_escape(&mut BuildCtx::test(&mut stage.character, &stage.data));
    assert!(!stage.character.storage.is_open() && !stage.character.inventory.is_open());
}

/// The original HUD keeps kRO's windows: none of the panel's widgets, and its keys stay the game's
#[test]
fn the_classic_hud_keeps_its_windows() {
    let mut stage = stage_with_storage(SCREENS[0]);
    stage.ctx.frameless = false;
    let mut win = StorageWindow::new();
    let (_, shot) = stage.storage(&mut win);
    assert!(shot.widget(WidgetId(3816)).is_none());
    assert_eq!(shot.widget(WidgetId(3800)).unwrap().w, 280.0);
    let (_, shot) = stage.shop(&mut buying());
    assert_eq!(shot.widget(WidgetId(701)).unwrap().w, 280.0);
    let (_, shot) = stage.talk(&mut asks(3));
    assert!(shot.widget(WidgetId(610)).unwrap().w < 400.0);
    assert!(!stage.ctx.panel_up);
}

/// A panel over a window pressed since the panel was last up (the hotbar) still takes its own taps
#[test]
fn a_panel_opens_over_the_window_pressed_last() {
    let mut stage = Stage::nova();
    let under = WidgetId(1300);
    let hotbar = |ui: &mut UiFrame| {
        let z = ui.get_z_order();
        ui.compute_hovered_window(&z);
        ui.ensure_in_z_order_with(under, WindowOrder::Foreground);
        ui.window_fixed(under, 498.0, 50.0, 177.0, 504.0);
    };
    let mut dialog = asks(3);
    let mut closed = NpcDialog::new();
    let mut show = |s: &mut Stage, d: &mut NpcDialog| {
        s.frame(|ui, character, data| {
            hotbar(ui);
            d.build(ui, &mut BuildCtx::test(character, data))
        })
    };
    let (_, shot) = show(&mut stage, &mut asks(3));
    let row = shot.widget(WidgetId(622)).unwrap();
    show(&mut stage, &mut closed);
    stage.tap(Rect::new(300.0, 510.0, 20.0, 20.0), |s| {
        show(s, &mut closed)
    });
    show(&mut stage, &mut dialog);
    show(&mut stage, &mut dialog);
    assert!(meet(row, Rect::new(177.0, 504.0, 498.0, 50.0)), "{row:?}");
    let (events, _) = stage.tap(row, |s| show(s, &mut dialog));
    assert_eq!(events.len(), 1, "the choice, not the hotbar, is pressed");
}

forge_too!(
    a_talk_fits_every_screen_whatever_it_asks,
    the_talk_is_a_wide_panel_low_on_the_screen_with_the_buttons_glyphs,
    one_tap_on_a_choice_takes_it,
    the_keys_reach_the_last_of_many_choices,
    a_long_talk_scrolls_to_its_end_and_the_next_page_starts_at_its_top,
    buying_from_an_npc_is_a_choice_of_rows,
    an_amount_needs_no_keyboard,
    what_is_typed_in_a_dialog_shows_over_the_on_screen_keyboard,
    a_shop_fits_every_screen,
    a_shop_line_is_bought_with_taps_alone,
    the_keys_scroll_a_shop_by_the_rows_its_panel_shows,
    the_storage_fits_every_screen,
    a_controller_moves_items_between_storage_bag_and_cart,
    a_tap_stores_an_item_and_the_tabs_turn,
    the_cart_fits_and_a_controller_moves_items_both_ways,
    the_carts_panel_waits_while_the_storage_is_open,
    a_controller_reads_what_the_picked_line_is,
    a_finger_drags_the_storages_lists,
    a_controller_walks_the_death_menu,
    a_question_covers_the_death_menu_for_a_finger,
    a_new_death_asks_nothing_yet,
    a_message_over_the_account_screens_is_answered_alone,
    messages_and_questions_fit_every_screen,
    a_controller_answers_for_a_missing_map,
    leaving_the_storage_leaves_no_inventory_window,
    the_classic_hud_keeps_its_windows,
    a_panel_opens_over_the_window_pressed_last,
);
