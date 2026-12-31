//! The Dwarven Forge's item window at the screens it must fit, and the ways to press it.
//! `NOSTALRE_UI_SHOTS=<folder>` saves the pictures.
use super::*;
use crate::menu::layouts::SCREENS;
use nostalre_game::character::Character;
use nostalre_game::data_table::card_illustration_table::CardIllustrationTable;
use nostalre_game::item::ItemType;
use nostalre_ui::context::UiContext;
use nostalre_ui::layout_check::{Shot, atlas_at, forge_at};
use nostalre_ui::state::StateCache;
use nostalre_ui::test_support::frame_at;
use std::collections::HashMap;

/// The Nova held upright, at its two scales, and a desktop's window as it first opens at the larger
const MORE_SCREENS: [(f32, f32, f32); 3] = [
    (1024.0 / 1.75, 768.0 / 1.75, 1.75),
    (640.0, 1280.0 / 1.5, 1.5),
    (960.0 / 1.75, 1280.0 / 1.75, 1.75),
];
const CARD: u32 = 4035;
const LINE: &str = "A blade of ^0000FFblackened steel^000000, quenched where no daylight comes.";

struct Stage {
    ctx: UiContext,
    state: StateCache,
    character: Character,
    data: DataTable,
    dpi: f32,
    win: ItemInfoWindow,
}

impl Stage {
    fn at((w, h, dpi): (f32, f32, f32)) -> Self {
        let mut ctx = UiContext::new(w, h);
        ctx.frameless = true;
        ctx.pad_labels = true;
        ctx.theme = Some(forge_at(dpi));
        let pictures = HashMap::from([(CARD, "picture".to_string())]);
        Self {
            ctx,
            state: StateCache::new(),
            character: Character::new(),
            data: DataTable {
                card_illustration: Some(CardIllustrationTable::from_entries(pictures)),
                ..DataTable::new()
            },
            dpi,
            win: ItemInfoWindow::new(),
        }
    }

    fn nova() -> Self {
        Self::at(SCREENS[1])
    }

    /// Opens `item`, described in `lines` lines, `sockets` of them in it
    fn open(&mut self, item: Item, name: &str, lines: usize, sockets: u8) {
        self.win.close();
        self.win
            .show(&item, &self.data, &CharNameCache::default(), false);
        let shown = self.win.item.as_mut().unwrap();
        shown.name = name.into();
        shown.description_lines = vec![LINE.into(); lines];
        shown.slot_count = sockets;
    }

    fn frame(&mut self) -> (Vec<GameEvent>, Shot) {
        let atlas = atlas_at(self.dpi);
        let mut ui = frame_at(&mut self.ctx, &mut self.state, atlas);
        let mut ctx = BuildCtx::test(&mut self.character, &self.data);
        let events = self.win.build(&mut ui, &mut ctx);
        (events, Shot::take(ui, atlas))
    }

    fn press(&mut self, key: impl FnOnce(&mut UiContext)) -> Vec<GameEvent> {
        key(&mut self.ctx);
        let events = self.frame().0;
        let c = &mut self.ctx;
        for key in [&mut c.key_enter, &mut c.key_up, &mut c.key_down] {
            *key = false;
        }
        c.pressed_codes.clear();
        events
    }

    fn tap(&mut self, id: WidgetId) -> Vec<GameEvent> {
        let r = self.frame().1.widget(id).expect("the widget");
        (self.ctx.mouse_x, self.ctx.mouse_y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        self.frame();
        self.ctx.mouse_clicked = true;
        let events = self.frame().0;
        self.ctx.mouse_clicked = false;
        events
    }

    fn escape(&mut self) -> bool {
        let mut ctx = BuildCtx::test(&mut self.character, &self.data);
        if !self.win.wants_escape(&ctx) {
            return false;
        }
        self.win.on_escape(&mut ctx);
        true
    }
}

fn item(item_type: ItemType, slot: [u32; 4]) -> Item {
    Item {
        grade: 0,
        options: Default::default(),
        index: 1,
        item_id: 1201,
        item_type,
        count: 1,
        is_identified: true,
        is_damaged: false,
        refining_level: 0,
        slot,
        location: 0,
        wear_state: 0,
        name: "Blade".into(),
        resource_name: Some("blade".into()),
    }
}

fn cards(events: &[GameEvent]) -> Vec<u32> {
    let card = |e: &GameEvent| match e {
        GameEvent::ShowCardInfo { item_id } => Some(*item_id),
        _ => None,
    };
    events.iter().filter_map(card).collect()
}

#[test]
fn it_fits_every_screen_whatever_the_item_is() {
    let long = "+10 Boned Bloody Fortified Vicious Mind Two-Handed Spear of the Seventh Heaven [4]";
    for screen in SCREENS.into_iter().chain(MORE_SCREENS) {
        let mut stage = Stage::at(screen);
        let weapon = |slot| item(ItemType::Weapon, slot);
        let mut unknown = item(ItemType::Armor, [0; 4]);
        unknown.is_identified = false;
        let mut broken = weapon([0; 4]);
        broken.is_damaged = true;
        for (what, item, name, lines, sockets) in [
            (
                "weapon",
                weapon([4001, 4002, 0, 0]),
                "+7 Slotted Sabre [3]",
                9,
                3,
            ),
            ("full", weapon([4001, 4002, 4003, 4004]), long, 30, 4),
            ("terse", weapon([4001, 4002, 4003, 4004]), long, 1, 4),
            (
                "potion",
                item(ItemType::Healing, [0; 4]),
                "Red Potion",
                1,
                0,
            ),
            ("unknown", unknown, "Helm", 0, 0),
            ("damaged", broken, "Broken Blade", 3, 1),
        ] {
            stage.state = StateCache::new();
            stage.open(item, name, lines, sockets);
            stage.frame();
            let (_, shot) = stage.frame();
            let name = format!("forge-{what}-{}x{}", screen.0 as u32, screen.1 as u32);
            shot.check(&name);
            let at = shot.widget(FORGE_WINDOW_ID).unwrap();
            assert!(at.x >= 0.0 && at.y >= 0.0, "{name}: {at:?}");
            assert!(
                at.x + at.w <= screen.0 && at.y + at.h <= screen.1,
                "{name}: {at:?}"
            );
        }
        stage.win.show_card(CARD, &stage.data);
        let (_, shot) = stage.frame();
        shot.check(&format!(
            "forge-card-{}x{}",
            screen.0 as u32, screen.1 as u32
        ));
        stage
            .win
            .show_illustration(CARD, "A Card".into(), "picture".into());
        let (_, shot) = stage.frame();
        shot.check(&format!(
            "forge-picture-{}x{}",
            screen.0 as u32, screen.1 as u32
        ));
    }
}

#[test]
fn the_pad_goes_down_the_cards_then_through_the_text_and_back() {
    let mut stage = Stage::nova();
    stage.open(
        item(ItemType::Weapon, [4001, 4002, 0, 0]),
        "Sabre [3]",
        30,
        3,
    );
    stage.frame();
    assert_eq!(cards(&stage.press(|c| c.key_enter = true)), [4001]);
    stage.press(|c| c.key_down = true);
    assert_eq!(cards(&stage.press(|c| c.key_enter = true)), [4002]);
    assert_eq!(stage.win.forge.offset, 0);
    stage.press(|c| c.key_down = true);
    assert_eq!((stage.win.forge.pick, stage.win.forge.offset), (1, 1));
    stage.press(|c| c.pressed_codes.push(PhysicalKeyCode::PageDown));
    assert!(stage.win.forge.offset > 3 && stage.win.text_scrolls());
    stage.press(|c| c.pad_scroll = 1000);
    let end = stage.win.forge.offset;
    stage.press(|c| c.key_down = true);
    assert_eq!(stage.win.forge.offset, end, "it stops at its last line");
    stage.press(|c| c.pad_scroll = -1000);
    stage.press(|c| c.key_up = true);
    assert_eq!((stage.win.forge.pick, stage.win.forge.offset), (0, 0));
}

#[test]
fn a_tap_opens_a_card_and_closes_the_window() {
    let mut stage = Stage::nova();
    stage.open(
        item(ItemType::Weapon, [4001, 4002, 0, 0]),
        "Sabre [3]",
        3,
        3,
    );
    let second = WidgetId(CARD_SLOT_BASE_ID + 1);
    assert_eq!(cards(&stage.tap(second)), [4002]);
    stage.tap(CLOSE_BTN_ID);
    assert!(!stage.win.takes_keys() && !stage.win.is_open());
}

#[test]
fn back_closes_the_picture_then_the_card_then_the_item() {
    let mut stage = Stage::nova();
    stage.open(item(ItemType::Weapon, [CARD, 0, 0, 0]), "Sabre [1]", 3, 1);
    stage.win.show_card(CARD, &stage.data);
    let events = stage.press(|c| c.key_enter = true);
    let asked = |e: &GameEvent| matches!(e, GameEvent::ShowCardIllustration { item_id: CARD });
    assert!(events.iter().any(asked), "A on a card shows its picture");
    stage
        .win
        .show_illustration(CARD, "A Card".into(), "picture".into());
    stage.frame();
    assert!(stage.escape() && stage.win.card_illustration.is_none());
    assert!(stage.escape() && stage.win.card_info.is_none());
    assert!(stage.win.is_open() && stage.escape() && !stage.win.is_open());
    assert!(!stage.escape());
}

/// The menu opens a card with no item under it: B closes the card, not the menu
#[test]
fn back_closes_a_card_opened_by_itself() {
    let mut stage = Stage::nova();
    stage.win.show_card(CARD, &stage.data);
    stage.frame();
    assert!(stage.win.takes_keys() && stage.escape());
    assert!(!stage.win.takes_keys() && !stage.escape());
}

#[test]
fn without_the_art_or_the_frameless_hud_it_is_kros_window() {
    for (frameless, art) in [(true, false), (false, true)] {
        let mut stage = Stage::nova();
        stage.ctx.frameless = frameless;
        stage.ctx.theme = art.then(|| forge_at(stage.dpi));
        stage.open(item(ItemType::Weapon, [4001, 0, 0, 0]), "Sabre", 3, 1);
        let (_, shot) = stage.frame();
        assert!(!stage.win.takes_keys() && !stage.ctx.panel_up);
        assert_eq!(shot.widget(ITEM_INFO_WINDOW_ID).unwrap().w, FALLBACK_WIN_W);
    }
}

/// Before and after its appraisal an item has one number and two texts
#[test]
fn an_item_opened_again_shows_its_own_text() {
    let mut stage = Stage::nova();
    stage.open(item(ItemType::Weapon, [4001, 4002, 0, 0]), "Sabre", 30, 2);
    stage.frame();
    stage.press(|c| c.key_down = true);
    stage.press(|c| c.key_down = true);
    stage.open(item(ItemType::Weapon, [4001, 4002, 0, 0]), "Sabre", 1, 2);
    stage.frame();
    let forge = &stage.win.forge;
    assert_eq!((forge.rows.len(), forge.pick, forge.offset), (1, 0, 0));
}

#[test]
fn back_from_a_card_the_keys_are_still_on_it() {
    let mut stage = Stage::nova();
    stage.open(item(ItemType::Weapon, [4001, 4002, 0, 0]), "Sabre", 3, 2);
    stage.frame();
    stage.press(|c| c.key_down = true);
    stage.win.show_card(4002, &stage.data);
    stage.frame();
    stage.escape();
    assert_eq!(cards(&stage.press(|c| c.key_enter = true)), [4002]);
}

#[test]
fn a_row_of_underscores_is_a_line_and_its_text_is_not() {
    let rules = ["_____________________", "^FFFFFF_______^000000", "-------"];
    assert!(rules.into_iter().all(is_rule));
    let text = ["", "_", "Weight: ^00000070^000000", "- Type: __ -"];
    assert!(!text.into_iter().any(is_rule));
}

/// An enchantment lies past the sockets: it fills none. (The pictures' texts lose their narrow spaces.)
#[test]
fn an_enchantment_does_not_hide_an_open_socket() {
    let mut stage = Stage::nova();
    for (slot, sockets, shown) in [
        ([0, 0, 0, 4700], 1, "Emptysocket"),
        ([4001, 0, 0, 4700], 3, "Emptysockets"),
    ] {
        stage.open(item(ItemType::Weapon, slot), "Sabre", 3, sockets);
        let (_, shot) = stage.frame();
        assert!(
            shot.texts.iter().any(|t| t.text.replace(' ', "") == shown),
            "{slot:?}"
        );
    }
    stage.open(item(ItemType::Weapon, [4001, 0, 0, 4700]), "Sabre", 3, 1);
    let (_, shot) = stage.frame();
    assert!(!shot.texts.iter().any(|t| t.text.starts_with("Empty")));
}

#[test]
fn nothing_of_it_outlives_a_lost_connection() {
    let mut stage = Stage::nova();
    stage.open(item(ItemType::Weapon, [CARD, 0, 0, 0]), "Sabre", 3, 1);
    stage.win.show_card(CARD, &stage.data);
    stage
        .win
        .show_illustration(CARD, "A Card".into(), "picture".into());
    stage.frame();
    stage.win.close_all();
    stage.frame();
    assert!(!stage.win.takes_keys() && !stage.escape());
}
