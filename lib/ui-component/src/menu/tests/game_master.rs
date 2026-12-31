use super::*;
use crate::hud::Place;
use crate::menu::{Command, Menu, Screen};
use crate::{InGameWindow, menu};
use nostalre_ui::context::{PhysicalKeyCode as Code, UiContext};
use nostalre_ui::state::StateCache;
use nostalre_ui::test_support::test_frame;

const KNIFE: u32 = 1201;
const HAND: u32 = 2;
const HYDRA_CARD: u32 = 4035;
const STR_1: u32 = 4700;

struct Player {
    menu: Menu,
    character: Character,
    data: DataTable,
    era: Era,
    job: u16,
}

impl Player {
    /// On the Game Master page, `tab` open
    fn on(tab: Tab) -> Self {
        let mut menu = Menu::default();
        menu.set_game_master(true);
        menu.open();
        menu.set_screen(Screen::GameMaster);
        let maps = [
            "prontera",
            "prt_fild01",
            "prt_sewb1",
            "gef_dun00",
            "1@tower",
        ];
        menu.set_game_maps(maps.to_vec(), None);
        menu.game_master.tab = tab;
        Self {
            menu,
            character: Character::new(),
            data: DataTable::new(),
            era: Era::Renewal,
            job: 0,
        }
    }

    /// On the Items tab as a class at a level
    fn of(job: u16, level: u16) -> Self {
        let mut p = Self::on(Tab::Items);
        (p.job, p.character.base_level) = (job, level);
        p.frame(|_| {});
        p
    }

    /// The labels on the Items tab's lists, by the rows' order
    fn aisles(&self) -> Vec<&str> {
        let gm = &self.menu.game_master;
        let items = gm.items.as_ref().unwrap();
        let kinds: Vec<usize> = match gm.aisles.open {
            Some(at) => aisle(at).1.collect(),
            None => (0..ITEM_KINDS.len()).map(|at| aisle(at).0).collect(),
        };
        let some = kinds.into_iter().filter(|k| items.count(*k) > 0);
        some.map(|k| items.kinds[k].label).collect()
    }

    /// Down to a row of the Items tab's lists, and into it
    fn choose(&mut self, label: &str) {
        let at = self.aisles().iter().position(|l| *l == label);
        let at = at.unwrap_or_else(|| panic!("no {label} in {:?}", self.aisles()));
        // the first row is all of them
        for _ in 0..=at {
            self.down();
        }
        assert!(self.enter().is_empty());
        self.frame(|_| {});
    }

    fn widen(&mut self) {
        self.frame(|ui| ui.key_delete = true);
    }

    fn frame(&mut self, set: impl FnOnce(&mut UiContext)) -> Vec<String> {
        let mut ctx = BuildCtx::test(&mut self.character, &self.data);
        (ctx.era, ctx.job_class) = (self.era, self.job);
        let mut state = StateCache::new();
        let mut ui_ctx = UiContext::new(1280.0, 720.0);
        set(&mut ui_ctx);
        let mut ui = test_frame(&mut ui_ctx, &mut state);
        let events = self.menu.build(&mut ui, &mut ctx).into_iter();
        let said = events.map(|e| match e {
            GameEvent::RequestServerCommand { command } => command,
            other => panic!("{other:?}"),
        });
        said.collect()
    }

    fn enter(&mut self) -> Vec<String> {
        self.frame(|ui| ui.key_enter = true)
    }

    fn down(&mut self) {
        self.frame(|ui| ui.key_down = true);
    }

    fn press(&mut self, code: Code) -> Vec<String> {
        self.frame(|ui| ui.pressed_codes.push(code))
    }

    fn typed(&mut self, text: &str) -> Vec<String> {
        self.frame(|ui| ui.typed_chars = text.chars().collect())
    }

    /// The search opened with its key, `text` typed, Enter to be done
    fn search(&mut self, text: &str) {
        self.frame(|_| {});
        // the press that opens the field is no letter in it
        self.frame(|ui| {
            ui.pressed_codes.push(Code::KeyS);
            ui.typed_chars = vec!['s'];
        });
        assert!(self.menu.is_editing_text());
        assert!(self.typed(text).is_empty());
        assert!(self.enter().is_empty(), "Enter leaves the field, no more");
        assert!(!self.menu.is_editing_text());
    }

    fn escape(&mut self) {
        let mut ctx = BuildCtx::test(&mut self.character, &self.data);
        self.menu.on_escape(&mut ctx);
    }

    fn wear(&mut self, id: u32, place: u32, cards: [u32; 4]) {
        let mut item = Item::from_tables(id, ItemType::Weapon, &self.data);
        item.index = 5;
        item.wear_state = place;
        item.slot = cards;
        item.is_identified = true;
        self.character.inventory.add_item(item);
    }

    fn list(&self) -> &Browser {
        self.menu.game_master.browser().expect("no list")
    }

    fn names(&self) -> Vec<&str> {
        let list = self.list();
        let shown = list.shown.iter().map(|&i| list.entries[i].name.as_str());
        shown.collect()
    }
}

#[test]
fn only_a_gm_has_the_page() {
    let at = menu::command_index(|c| c == Command::GameMaster);
    let mut p = Player::on(Tab::Items);
    p.menu.close();
    p.menu.open();
    for (is_gm, below) in [(true, Command::GameMaster), (false, Command::Settings)] {
        p.menu.set_game_master(is_gm);
        p.menu.cursor = at - 1;
        assert!(menu::COMMANDS[at - 1] == Command::Commands);
        p.down();
        assert_eq!(menu::COMMANDS[p.menu.cursor], below);
    }
    p.frame(|ui| ui.key_up = true);
    assert_eq!(
        menu::COMMANDS[p.menu.cursor],
        Command::Commands,
        "and back over it"
    );
}

#[test]
fn an_item_is_found_by_name_and_given_by_the_number() {
    let mut p = Player::on(Tab::Items);
    p.search("red pot");
    assert!(p.names().contains(&"Red Potion"));
    p.search("501");
    let at = p.names().iter().position(|n| *n == "Red Potion").unwrap();
    p.menu.game_master.items.as_mut().unwrap().picked = at;
    assert!(p.enter().is_empty(), "it asks how many");
    p.typed("25");
    p.frame(|ui| ui.key_up = true);
    assert_eq!(p.enter(), ["@item 501 35"]);
    assert!(p.menu.is_open(), "for the next one");
    // no more than a stack holds
    p.enter();
    p.typed("999999");
    assert_eq!(p.enter(), ["@item 501 30000"]);
}

#[test]
fn the_lists_start_with_letters() {
    for tab in [Tab::Items, Tab::Monsters] {
        let mut p = Player::on(tab);
        p.frame(|_| {});
        if tab == Tab::Items {
            p.enter();
        }
        let names = p.names();
        assert!(names[0].starts_with(['A', 'a']), "{}", names[0]);
    }
}

#[test]
fn a_map_is_of_its_kind_whatever_it_is_called() {
    let kinds = [
        ("prontera", 0),
        ("tha_scene01", 0),
        ("prt_fild08", 1),
        ("mjolnir_01", 1),
        ("pay_dun00", 2),
        ("gl_knt01", 2),
        ("moc_pryd01", 2),
        ("tha_t01", 2),
        ("prt_sewb1", 2),
        ("1@tower", 3),
    ];
    for (map, kind) in kinds {
        assert_eq!(map_kind(map), kind, "{map}");
    }
}

/// The server's change takes the item out of the client's list and puts it back last
#[test]
fn the_changed_item_stays_the_picked_one() {
    let mut p = Player::on(Tab::Upgrade);
    p.wear(KNIFE, HAND, [0; 4]);
    let mut shield = p.character.inventory.get_item(5).unwrap().clone();
    (shield.index, shield.item_id, shield.wear_state) = (6, 2101, 32);
    p.character.inventory.add_item(shield);
    p.enter();
    p.enter();
    let knife = p.character.inventory.get_item(5).unwrap().clone();
    p.character.inventory.remove_item(5);
    p.character.inventory.add_item(knife);
    p.enter();
    p.typed("7");
    assert_eq!(p.enter(), ["@gearrefine 2 7"]);
}

#[test]
fn a_row_tapped_ends_the_search() {
    let mut p = Player::on(Tab::Items);
    p.frame(|_| {});
    p.press(Code::KeyS);
    p.typed("red potion");
    let list = p.menu.game_master.items.as_mut().unwrap();
    // chosen as a tap chooses it, the field still open
    let mut state = StateCache::new();
    let mut ui_ctx = UiContext::new(1280.0, 720.0);
    let mut ui = test_frame(&mut ui_ctx, &mut state);
    let area = Rect::new(0.0, 0.0, 600.0, 400.0);
    assert!(
        list.rows(&mut ui, area, &Keys::default(), |_, id, _, _, _| id.0
            == ROW_BASE_ID)
    );
    assert!(list.typing.is_none());
    assert_eq!(list.query, "red potion");
}

#[test]
fn a_finger_taps_the_number_up() {
    let mut p = Player::on(Tab::Levels);
    p.enter();
    for step in frame::Hint::STEPS.iter().filter_map(|h| h.key) {
        let mut keys = Keys::default();
        keys.press(step);
        p.menu
            .game_master
            .amount
            .as_mut()
            .unwrap()
            .update(&keys, &[]);
    }
    // -10 and -1 stop at one, then +1 and +10
    assert_eq!(p.enter(), ["@baselevelup 12"]);
}

#[test]
fn a_game_files_name_and_the_servers_both_find_an_item() {
    use nostalre_game::data_table::item_name_table::ItemNameTable;
    let mut p = Player::on(Tab::Items);
    let names = [(501, "Rote Heilung".to_string())].into();
    p.data.item_name = Some(ItemNameTable::from_entries(names, Default::default()));
    for query in ["rote heil", "Red Potion"] {
        p.search(query);
        assert!(p.names().contains(&"Rote Heilung"), "{query}");
    }
}

#[test]
fn left_and_right_turn_the_kind_and_gear_is_given_a_few_at_a_time() {
    let mut p = Player::on(Tab::Items);
    p.enter();
    let all = p.names().len();
    p.frame(|ui| ui.key_right = true);
    assert!(p.names().contains(&"Knife") && p.names().len() < all);
    p.search("Knife");
    let at = p.names().iter().position(|n| *n == "Knife").unwrap();
    p.menu.game_master.items.as_mut().unwrap().picked = at;
    p.enter();
    p.typed("500");
    assert_eq!(p.enter(), ["@item 1201 10"]);
    p.frame(|ui| ui.key_left = true);
    assert_eq!(p.list().kind, 0);
    // INT+3 is of no use in the bag: the Enchant tab has it
    let list = p.menu.game_master.items.as_ref().unwrap();
    assert!(list.entries.iter().all(|e| e.id != 4712));
}

const ASSASSIN: u16 = 12;
const JUR: &str = "Jur";

#[test]
fn every_kind_opens_its_sorts() {
    let mut p = Player::of(ASSASSIN, 99);
    p.widen();
    p.widen();
    for (kind, sorts) in [
        ("Weapons", ["Daggers", "Katars", "Bows"]),
        ("Gear", ["Garments", "Shoes", "Shields"]),
        ("Cards", ["For weapons", "For shoes", "For headgear"]),
        (
            "Consumables",
            ["Mana: restores SP", "Food: raises stats", "Scrolls"],
        ),
    ] {
        p.menu.game_master.aisles = Aisles::default();
        p.choose(kind);
        for sort in sorts {
            assert!(p.aisles().contains(&sort), "{kind}: {sort}");
        }
    }
    p.choose("Mana: restores SP");
    assert!(p.names().contains(&"Blue Potion") && !p.names().contains(&"Red Potion"));
}

#[test]
fn a_kind_shows_what_the_character_can_use_until_it_is_widened() {
    let mut p = Player::of(ASSASSIN, 17);
    p.choose("Weapons");
    assert!(!p.aisles().contains(&"Bows"), "an Assassin has none");
    p.choose("Katars");
    assert!(!p.names().is_empty() && !p.names().contains(&JUR));
    p.widen();
    assert!(p.names().contains(&JUR), "its level left aside");
    // the third jobs' are not an Assassin's
    assert!(!p.names().contains(&"Thanos Katar"));
    p.widen();
    assert!(p.names().contains(&"Thanos Katar"));
    p.widen();
    assert!(!p.names().contains(&JUR));
    // a level gained counts at once
    p.character.base_level = 18;
    p.frame(|_| {});
    assert!(p.names().contains(&JUR));
}

#[test]
fn a_search_says_when_it_finds_only_what_is_not_shown() {
    let mut p = Player::of(ASSASSIN, 17);
    p.search("thanos katar");
    assert!(p.names().is_empty());
    let left_out = "Nothing shown, but 1 left out: choose \"any level\" below.";
    assert_eq!(p.list().nothing(), left_out);
    p.menu.game_master.items.as_mut().unwrap().search();
    let typing = p.list().nothing();
    assert!(typing.contains("finish the search, then choose"));
    p.enter();
    p.widen();
    p.widen();
    assert!(p.names().contains(&"Thanos Katar"));
    assert_eq!(p.list().beyond, 0);
}

#[test]
fn the_cursor_stays_on_its_sort_when_others_come_and_go() {
    let mut p = Player::of(ASSASSIN, 50);
    p.choose("Weapons");
    let katars = p.aisles().iter().position(|l| *l == "Katars").unwrap();
    for _ in 0..=katars {
        p.down();
    }
    p.widen();
    p.widen();
    assert!(
        p.aisles()[..=katars].contains(&"Spears"),
        "rows came in above"
    );
    p.enter();
    let list = p.list();
    assert_eq!(list.kinds[list.kind].label, "Katars");
    // back to fewer from inside the list
    p.widen();
    p.escape();
    p.frame(|_| {});
    p.enter();
    let list = p.list();
    assert_eq!(list.kinds[list.kind].label, "Katars");
}

#[test]
fn an_item_without_a_picture_shows_only_among_all() {
    let mut p = Player::of(0, 99);
    p.menu.set_game_maps(vec![], Some([501].into()));
    p.enter();
    assert_eq!(p.names(), ["Red Potion"]);
    p.widen();
    assert_eq!(p.names(), ["Red Potion"]);
    p.widen();
    assert!(p.names().len() > 1000);
}

#[test]
fn left_and_right_stay_within_the_kind_and_pass_empty_sorts() {
    let mut p = Player::of(ASSASSIN, 99);
    p.choose("Weapons");
    let sorts = p.aisles().len();
    p.choose("Daggers");
    let mut seen = vec![p.list().kind];
    loop {
        p.frame(|ui| ui.key_right = true);
        assert!(!p.names().is_empty());
        if seen.contains(&p.list().kind) {
            break;
        }
        seen.push(p.list().kind);
    }
    assert_eq!(seen.len(), sorts + 1, "and all of them");
}

#[test]
fn escape_steps_out_of_the_items_then_the_sorts_then_the_kinds() {
    let mut p = Player::of(ASSASSIN, 99);
    p.choose("Weapons");
    p.choose("Daggers");
    p.escape();
    assert!(!p.menu.game_master.aisles.listing);
    assert!(p.menu.game_master.aisles.open.is_some());
    p.frame(|_| {});
    p.escape();
    assert!(p.menu.game_master.aisles.open.is_none());
    assert_eq!(p.menu.screen, Screen::GameMaster);
    // a kind of one sort has no list of them
    p.menu.game_master.aisles = Aisles::default();
    p.choose("Materials and others");
    assert!(p.menu.game_master.aisles.listing);
    p.escape();
    p.escape();
    assert_eq!(p.menu.screen, Screen::Home);
}

#[test]
fn a_worn_item_is_refined_to_the_level_asked_for() {
    for (era, most) in [(Era::Renewal, "20"), (Era::Classic, "10")] {
        let mut p = Player::on(Tab::Upgrade);
        p.era = era;
        assert!(p.enter().is_empty(), "nothing worn");
        p.wear(KNIFE, HAND, [0; 4]);
        p.enter();
        p.typed("7");
        assert_eq!(p.enter(), ["@gearrefine 2 7"]);
        p.enter();
        p.typed("99");
        assert_eq!(p.enter(), [format!("@gearrefine 2 {most}")]);
    }
}

#[test]
fn what_takes_no_refine_is_not_asked_about() {
    let mut p = Player::on(Tab::Upgrade);
    p.wear(2201, 512, [0; 4]);
    p.enter();
    assert!(!p.menu.game_master.asking());
}

#[test]
fn an_enchant_goes_into_a_free_slot_and_comes_out_again() {
    let mut p = Player::on(Tab::Enchant);
    p.wear(KNIFE, HAND, [HYDRA_CARD, 0, 0, STR_1]);
    p.enter();
    let slot = |p: &Player| p.menu.game_master.enchanting.as_ref().unwrap().slot;
    assert_eq!(slot(&p), 2, "the last empty one");
    p.enter();
    p.search("int+3");
    assert_eq!(p.names().first(), Some(&"INT+3"));
    assert_eq!(p.enter(), ["@gearenchant 2 3 4712"]);
    // the enchant in the last slot comes out
    p.down();
    let events = p.frame(|ui| ui.key_delete = true);
    assert_eq!(events, ["@gearenchant 2 4 0"]);
    // the card stays, whatever is pressed
    p.down();
    assert_eq!(slot(&p), 0);
    assert!(p.frame(|ui| ui.key_delete = true).is_empty());
    assert!(p.enter().is_empty());
    assert!(!p.menu.game_master.enchanting.as_ref().unwrap().choosing);
}

#[test]
fn the_slots_stay_open_while_the_server_puts_the_item_back_on() {
    let mut p = Player::on(Tab::Enchant);
    p.wear(KNIFE, HAND, [0; 4]);
    p.enter();
    for (wear_state, there) in [(0, true), (HAND, true)] {
        let item = p.character.inventory.get_item(5).unwrap().clone();
        p.character.inventory.remove_item(5);
        p.character.inventory.add_item(Item { wear_state, ..item });
        assert!(p.frame(|_| {}).is_empty());
        assert_eq!(p.menu.game_master.enchanting.is_some(), there);
    }
}

#[test]
fn an_item_taken_off_closes_its_slots() {
    let mut p = Player::on(Tab::Enchant);
    p.wear(KNIFE, HAND, [0; 4]);
    p.enter();
    let item = p.character.inventory.get_item(5).unwrap().clone();
    p.character.inventory.remove_item(5);
    p.character.inventory.add_item(Item {
        wear_state: 0,
        ..item
    });
    for _ in 0..=UNWORN_FRAMES {
        assert!(p.menu.game_master.enchanting.is_some());
        p.frame(|_| {});
    }
    assert!(p.menu.game_master.enchanting.is_none());
}

#[test]
fn what_was_asked_for_shows_until_the_next_press() {
    let mut p = Player::on(Tab::Levels);
    p.enter();
    // a finger on the footer's hint: Enter and a click at once
    let said = p.frame(|ui| (ui.key_enter, ui.mouse_clicked) = (true, true));
    assert_eq!(said, ["@baselevelup 1"]);
    assert!(p.menu.game_master.note.is_some());
    p.frame(|_| {});
    assert!(p.menu.game_master.note.is_some());
    p.enter();
    assert!(p.menu.game_master.note.is_none());
}

#[test]
fn each_stat_enchant_is_listed_once() {
    let mut p = Player::on(Tab::Enchant);
    p.wear(KNIFE, HAND, [0; 4]);
    p.enter();
    p.enter();
    p.frame(|_| {});
    p.frame(|ui| ui.key_right = true);
    let names = p.names();
    assert_eq!(names[..3], ["STR+1", "STR+2", "STR+3"]);
    let unique: std::collections::HashSet<_> = names.iter().collect();
    assert_eq!(unique.len(), names.len());
}

#[test]
fn a_warp_and_a_spawn_close_the_menu() {
    let mut p = Player::on(Tab::Warp);
    p.search("gef_dun");
    assert_eq!(p.names().len(), 1);
    assert_eq!(p.enter(), ["@warp gef_dun00 0 0"]);
    assert!(!p.menu.is_open());

    let mut p = Player::on(Tab::Monsters);
    p.search("1002");
    let at = p.names().iter().position(|n| *n == "Poring").unwrap();
    p.menu.game_master.monsters.as_mut().unwrap().picked = at;
    p.enter();
    p.typed("900");
    assert_eq!(p.enter(), ["@monster 1002 50"]);
    assert!(!p.menu.is_open());
}

#[test]
fn levels_are_given_by_number_or_to_the_highest() {
    let mut p = Player::on(Tab::Levels);
    p.enter();
    p.frame(|ui| ui.key_right = true);
    assert_eq!(p.enter(), ["@baselevelup 2"]);
    p.down();
    assert_eq!(p.enter(), ["@baselevelup 300"]);
    p.down();
    p.enter();
    p.press(Code::PageDown);
    assert_eq!(p.enter(), ["@joblevelup 101"]);
    p.down();
    assert_eq!(p.enter(), ["@joblevelup 300"]);
    assert!(p.menu.is_open());
}

#[test]
fn escape_steps_back_one_at_a_time() {
    let mut p = Player::on(Tab::Enchant);
    p.menu.place = Some(Place {
        map: "prontera".into(),
        x: 1,
        y: 1,
    });
    p.wear(KNIFE, HAND, [0; 4]);
    p.enter();
    p.enter();
    p.frame(|_| {});
    p.press(Code::KeyS);
    assert!(p.menu.is_editing_text());
    p.escape();
    assert!(!p.menu.is_editing_text());
    p.escape();
    assert!(!p.menu.game_master.enchanting.as_ref().unwrap().choosing);
    p.escape();
    assert!(p.menu.game_master.enchanting.is_none());
    assert_eq!(p.menu.screen, Screen::GameMaster);
    p.escape();
    assert_eq!(p.menu.screen, Screen::Home);
}

#[test]
fn the_tab_keys_are_the_searchs_while_it_is_typed_in() {
    let mut p = Player::on(Tab::Items);
    p.frame(|_| {});
    p.press(Code::KeyS);
    p.press(Code::PageDown);
    assert_eq!(p.menu.game_master.tab, Tab::Items);
    p.enter();
    p.press(Code::PageDown);
    assert_eq!(p.menu.game_master.tab, Tab::Upgrade);
}
