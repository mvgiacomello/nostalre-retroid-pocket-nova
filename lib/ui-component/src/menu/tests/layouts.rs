//! Every page of the menu at the screens it must fit (`menu/mod.rs` includes this as a child module): nothing cut
//! off, no text on a control, names long enough to read. `NOSTALRE_UI_SHOTS=<folder>` saves the pictures.

use super::*;
use crate::menu::settings::SettingsValues;
use nostalre_game::character::Character;
use nostalre_game::companion::{HomunculusState, MercenaryState};
use nostalre_game::data_table::DataTable;
use nostalre_game::data_table::item_description_table::ItemDescriptionTable;
use nostalre_game::data_table::item_slot_count_table::ItemSlotCountTable;
use nostalre_game::era::Era;
use nostalre_game::friends::{Friend, FriendList};
use nostalre_game::inventory::{EquipmentLocation, InventoryData};
use nostalre_game::item::{Item, ItemType};
use nostalre_game::party::{Party, PartyMember};
use nostalre_game::pet::PetState;
use nostalre_game::quest::{Quest, QuestLog, QuestObjective};
use nostalre_game::select_package::SelectPackage;
use nostalre_game::skill::{SkillData, SkillEnum, SkillTargetType};
use nostalre_game::upgrade_package::UpgradePackage;
use nostalre_ui::context::{PhysicalKeyCode as Code, UiContext};
use nostalre_ui::layout_check::{Shot, atlas_at};
use nostalre_ui::state::StateCache;
use nostalre_ui::test_support::frame_at;

/// Width, height and UI scale: a 16:9 handheld at 150%, the Pocket Nova's 1280x960 at 150% and at 175%
pub(crate) const SCREENS: [(f32, f32, f32); 3] = [
    (1280.0, 720.0, 1.5),
    (1280.0 / 1.5, 640.0, 1.5),
    (1280.0 / 1.75, 960.0 / 1.75, 1.75),
];

thread_local! {
    static FORGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The look's art for a test's frame: the Dwarven Forge's inside [`in_forge`], else none
pub(crate) fn look(dpi: f32) -> Option<std::sync::Arc<nostalre_renderer::ui_theme::ThemeArt>> {
    FORGE
        .get()
        .then(|| nostalre_ui::layout_check::forge_at(dpi))
}

/// Runs a test of the plain look in the Dwarven Forge: each test has a thread of its own
pub(crate) fn in_forge(test: fn()) {
    FORGE.set(true);
    test();
}

/// The named tests of the plain look once more, in the Dwarven Forge
macro_rules! forge_too {
    ($($test:ident),* $(,)?) => {
        mod forge {
            $(
                #[test]
                fn $test() {
                    $crate::menu::layouts::in_forge(super::$test);
                }
            )*
        }
    };
}
pub(crate) use forge_too;

const DRAGON_KNIGHT: u16 = 4252;
const LONG_NAMES: [&str; 11] = [
    "Celestial Valkyrie Helm of the Seventh Heaven",
    "Sunglasses",
    "Pirate Dagger",
    "Automatic Armor Type A-OS",
    "Fortified Vicious Mind Two-Handed Spear",
    "Valkyrja's Shield",
    "Temporal Dexterity Manteau",
    "Illusion Engine Boots",
    "Physical Enhancer Ring",
    "Megingjard Belt",
    "Arrow of Counter Evil",
];

const GEAR: [EquipmentLocation; 11] = [
    EquipmentLocation::HeadTop,
    EquipmentLocation::HeadMid,
    EquipmentLocation::HeadLow,
    EquipmentLocation::Armor,
    EquipmentLocation::HandRight,
    EquipmentLocation::HandLeft,
    EquipmentLocation::Garment,
    EquipmentLocation::Shoes,
    EquipmentLocation::AccessoryLeft,
    EquipmentLocation::AccessoryRight,
    EquipmentLocation::Ammo,
];

fn data() -> DataTable {
    let mut data = DataTable::new();
    let about =
        "A helm worn by the maidens who choose among the fallen. Its wearer feels no fear. "
            .repeat(6);
    let about = [
        vec![about],
        vec!["Class: Headgear".into(), "Defence: 25".into()],
    ]
    .concat();
    let entries = (1..60).map(|i| (5000 + i, about.clone())).collect();
    data.item_description = Some(ItemDescriptionTable::from_entries(
        entries,
        Default::default(),
    ));
    data.item_slot_count = Some(ItemSlotCountTable::from_entries(
        (1..60).map(|i| (5000 + i, 4)).collect(),
    ));
    data
}

/// A grown character: worn from head to foot, a full bag, large numbers everywhere
fn veteran(data: &DataTable) -> Character {
    let mut c = Character::new();
    c.name = "Sir Bartholomew the Bold".into();
    (c.base_level, c.job_level) = (250, 50);
    (c.hp, c.max_hp, c.sp, c.max_sp) = (1_234_567, 1_234_567, 12_345, 12_345);
    (c.status_point, c.skill_point) = (1234, 123);
    (c.next_base_exp, c.next_job_exp) = (100, 100);
    (c.base_exp, c.job_exp) = (87, 42);
    for s in [
        &mut c.str, &mut c.agi, &mut c.vit, &mut c.int, &mut c.dex, &mut c.luk,
    ] {
        *s = 130;
    }
    c.str_bonus = 128;
    c.luk_bonus = -12;
    for cost in [
        &mut c.str_cost,
        &mut c.agi_cost,
        &mut c.vit_cost,
        &mut c.int_cost,
    ] {
        *cost = 16;
    }
    (c.atk1, c.atk2, c.matk1, c.matk2) = (1234, 5678, 1234, 5678);
    (c.def1, c.def2, c.mdef1, c.mdef2) = (543, 987, 123, 345);
    (c.hit, c.flee1, c.flee2, c.critical, c.aspd) = (789, 654, 32, 99, 193);
    c.traits.max_ap = 200;
    c.traits.ap = 120;
    c.traits.points = 45;
    (c.traits.p_atk, c.traits.s_matk, c.traits.res) = (123, 123, 456);
    c.cart_design = Some(1);
    c.inventory.zeny = 2_147_483_647;
    (
        c.inventory.weight,
        c.inventory.max_weight,
        c.inventory.slots,
    ) = (28_990, 32_760, 200);
    let mut index = 2;
    let mut add = |name: &str, kind, worn: Option<EquipmentLocation>, count| {
        let mut item = Item::from_tables(5000 + u32::from(index), kind, data);
        item.index = index;
        item.name = name.into();
        item.count = count;
        item.refining_level = 12 * u8::from(kind == ItemType::Armor);
        if let Some(slot) = worn {
            item.location = InventoryData::slot_mask(slot);
            item.wear_state = item.location;
        } else if kind == ItemType::Armor {
            item.location = InventoryData::slot_mask(EquipmentLocation::HeadTop);
        }
        c.inventory.add_item(item);
        index += 1;
    };
    for (slot, name) in GEAR.into_iter().zip(LONG_NAMES) {
        add(name, ItemType::Armor, Some(slot), 1);
    }
    for name in LONG_NAMES {
        add(name, ItemType::Armor, None, 1);
        add(name, ItemType::Healing, None, 30_000);
    }
    let skill = |skill, level| SkillData {
        skill,
        level,
        selected_level: level,
        sp_cost: 30,
        attack_range: 9,
        upgradable: true,
        skill_target_type: SkillTargetType::MySelf,
    };
    for (id, level) in [(SkillEnum::SmBash, 10), (SkillEnum::SmProvoke, 5)] {
        c.skills.add_skill(skill(id, level));
    }
    c
}

/// More than any screen lists, the longest names the server takes among them
fn friends() -> FriendList {
    let friends = (0..40).map(|i| Friend {
        aid: 100 + i,
        gid: 200 + i,
        name: if i % 3 == 0 {
            format!("Wandering Priestess {i:03}")
        } else {
            format!("Gllien {i}")
        },
        online: i % 2 == 0,
    });
    FriendList {
        friends: friends.collect(),
    }
}

fn party() -> Party {
    let mut party = Party::new("The Wandering Pilgrims".into());
    let member = |aid, name: &str, leader| PartyMember {
        aid,
        name: name.into(),
        online: true,
        leader,
        map: "prontera".into(),
        base_level: 250,
        class: DRAGON_KNIGHT,
        hp: Some(1_234_567),
        max_hp: Some(1_234_567),
        x: 156,
        y: 191,
        has_live_position: true,
        ..Default::default()
    };
    party.members = vec![
        member(1, "Sir Bartholomew", true),
        member(2, "Anastasia the Healer", false),
        member(3, "Longbowman Reginald", false),
    ];
    party
}

fn quests() -> QuestLog {
    let mut log = QuestLog::default();
    log.replace(
        (0..12)
            .map(|id| Quest {
                id: 1000 + id,
                active: true,
                end_time: Some(1_900_000_000),
                objectives: (0..3)
                    .map(|i| QuestObjective {
                        hunt_id: id * 10 + i,
                        mob_id: 1002,
                        name: "Contaminated Raydric Archer".into(),
                        current: 100,
                        required: 300,
                    })
                    .collect(),
            })
            .collect(),
    );
    log
}

/// The menu one frame after another on one screen, over the veteran above
struct Stage {
    menu: Menu,
    data: DataTable,
    character: Character,
    party: Option<Party>,
    friends: FriendList,
    quests: QuestLog,
    homunculus: HomunculusState,
    mercenary: MercenaryState,
    pet: PetState,
    screen: (f32, f32, f32),
    /// The character's job, and the server's era
    job: (u16, Era),
    problems: Vec<String>,
}

impl Stage {
    fn new(screen: (f32, f32, f32)) -> Self {
        let data = data();
        let mut menu = Menu::default();
        menu.place = Some(Place {
            map: "prontera".into(),
            x: 156,
            y: 191,
        });
        menu.set_key_labels(&KeyBindings::default());
        // the longest list of commands
        menu.set_game_master(true);
        let companion = "Lif the Gentle Homunculus";
        let mut homunculus = HomunculusState::new(5);
        homunculus.name = companion.into();
        (homunculus.level, homunculus.hp, homunculus.max_hp) = (175, 9000, 12000);
        let mut mercenary = MercenaryState::new(6);
        mercenary.name = "Bowman Mercenary".into();
        let pet = PetState {
            gid: Some(7),
            name: "Rice Cake Boy".into(),
            hunger: 80,
            intimacy: 900,
            ..Default::default()
        };
        Self {
            menu,
            character: veteran(&data),
            data,
            party: Some(party()),
            friends: friends(),
            quests: quests(),
            homunculus,
            mercenary,
            pet,
            screen,
            job: (DRAGON_KNIGHT, Era::Renewal),
            problems: Vec::new(),
        }
    }

    fn frame(&mut self, set: impl FnOnce(&mut UiContext)) -> Shot {
        let (w, h, dpi) = self.screen;
        let mut ctx = BuildCtx::test(&mut self.character, &self.data);
        ctx.party = self.party.as_ref();
        ctx.friends = &self.friends;
        ctx.quest_log = &self.quests;
        ctx.homunculus = Some(&self.homunculus);
        ctx.mercenary = Some(&self.mercenary);
        ctx.pet = &self.pet;
        (ctx.job_class, ctx.era) = self.job;
        ctx.local_aid = 1;
        let mut state = StateCache::new();
        let mut ui_ctx = UiContext::new(w, h);
        ui_ctx.frameless = true;
        ui_ctx.theme = look(dpi);
        ui_ctx.pad_labels = true;
        set(&mut ui_ctx);
        let atlas = atlas_at(dpi);
        let mut ui = frame_at(&mut ui_ctx, &mut state, atlas);
        self.menu.build(&mut ui, &mut ctx);
        if self.menu.wants_settings() {
            let values = || SettingsValues {
                chat_lines: vec!["/heal the tank, then come back to Prontera".into(); 10],
                ..SettingsValues::default()
            };
            self.menu.set_settings(values(), values());
        }
        Shot::take(ui, atlas)
    }

    fn check(&mut self, name: &str) {
        let (w, h, _) = self.screen;
        let shot = self.frame(|_| {});
        self.look(&shot, &format!("menu-{name}-{w:.0}x{h:.0}"));
    }

    /// Notes what is wrong, so one run tells of every page
    fn look(&mut self, shot: &Shot, name: &str) {
        shot.save(name);
        let found = shot.problems().into_iter();
        self.problems.extend(found.map(|p| format!("{name}: {p}")));
        // nor past the page's margins, which the screen's edge check lets by
        let w = self.screen.0;
        let margin = (w * 0.05).clamp(16.0, 64.0).floor() - 4.0;
        for t in &shot.texts {
            if t.rect.x < margin || t.rect.x + t.rect.w > w - margin {
                let text = &t.text;
                self.problems
                    .push(format!("{name}: {text:?} is in the margin"));
            }
        }
    }
}

fn on_every_screen(test: impl Fn(&mut Stage)) {
    let mut problems = Vec::new();
    for screen in SCREENS {
        let mut stage = Stage::new(screen);
        test(&mut stage);
        problems.extend(stage.problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn next_tab(ui: &mut UiContext) {
    ui.pressed_codes.push(Code::PageDown);
}

#[test]
fn the_first_page_fits() {
    on_every_screen(|s| {
        s.menu.open();
        s.check("home");
    });
}

#[test]
fn a_question_fits_its_line() {
    on_every_screen(|s| {
        s.menu.open();
        s.menu.confirm = Some(Command::CharacterSelect);
        s.check("question");
    });
}

#[test]
fn items_fit() {
    on_every_screen(|s| {
        s.menu.toggle_for(HotkeyAction::ToggleInventory);
        s.check("items");
        s.frame(next_tab);
        s.check("items-gear");
        s.frame(|ui| ui.key_delete = true);
        s.check("items-drop");
    });
}

#[test]
fn the_choosers_over_the_bag_fit() {
    // the Reduction Potion box, and the Booster Weapon Upgrade Package with a sword it takes
    const POTION_BOX: u32 = 101470;
    const UPGRADE: u32 = 100340;
    const SWORD: u32 = 500015;
    on_every_screen(|s| {
        for (index, id, kind) in [
            (90, POTION_BOX, ItemType::Usable),
            (91, UPGRADE, ItemType::DelayConsume),
            (92, SWORD, ItemType::Weapon),
        ] {
            let mut item = Item::from_tables(id, kind, &s.data);
            item.index = index;
            item.name = LONG_NAMES[4].into();
            s.character.inventory.add_item(item);
        }
        let package = SelectPackage::new(90, POTION_BOX, &s.data).unwrap();
        s.menu.choose_package(package);
        s.check("package");
        s.menu.close();
        let package = UpgradePackage::new(UPGRADE, &s.data).unwrap();
        s.menu.choose_upgrade(package);
        s.check("upgrade");
    });
}

#[test]
fn equipment_fits_and_its_names_can_be_read() {
    on_every_screen(|s| {
        s.menu.toggle_for(HotkeyAction::ToggleEquipment);
        s.check("gear");
        let shot = s.frame(|_| {});
        // the worn weapon's name, not the slot's label: enough of it to know it by
        assert!(
            shot.text("+12 Fortified").is_some(),
            "at {:?}: {:?}",
            s.screen,
            shot.texts.iter().map(|t| &t.text).collect::<Vec<_>>()
        );
        s.frame(|ui| ui.key_enter = true);
        s.check("gear-replace");
        s.frame(|ui| ui.key_up = true);
        s.menu
            .on_escape(&mut BuildCtx::test(&mut s.character, &s.data));
        s.frame(|ui| ui.key_up = true);
        s.check("gear-cart");
        s.frame(next_tab);
        s.check("gear-costume");
        s.frame(next_tab);
        s.check("gear-more");
    });
}

#[test]
fn skills_and_the_skill_bar_picker_fit() {
    on_every_screen(|s| {
        s.menu.toggle_for(HotkeyAction::ToggleSkillTree);
        s.check("skills");
        for page in 1..8 {
            s.frame(next_tab);
            s.check(&format!("skills-{page}"));
        }
    });
    on_every_screen(|s| {
        s.menu.toggle_for(HotkeyAction::ToggleInventory);
        s.frame(|ui| ui.pressed_codes.push(Code::KeyS));
        assert!(s.menu.picker.is_some());
        s.check("picker");
        let shot = s.frame(|_| {});
        assert!(shot.text("L1+R1").is_some() && shot.text("F1").is_none());
        // the keyboard's rows under its keys, once one is used
        let shot = s.frame(|ui| ui.pad_labels = false);
        let (w, h, _) = s.screen;
        s.look(&shot, &format!("menu-picker-keys-{w:.0}x{h:.0}"));
        assert!(shot.text("F1").is_some() && shot.text("L1+R1").is_none());
    });
}

#[test]
fn classic_shows_no_traits_and_its_own_skill_tree() {
    const LORD_KNIGHT: u16 = 4008;
    on_every_screen(|s| {
        s.job = (LORD_KNIGHT, Era::Classic);
        s.menu.toggle_for(HotkeyAction::ToggleStatus);
        s.check("status-classic");
        let shot = s.frame(|_| {});
        assert!(shot.text("STR").is_some() && shot.text("TRAITS").is_none());
        s.menu.toggle_for(HotkeyAction::ToggleSkillTree);
        s.check("skills-classic");
        // the same job in Renewal is told where trait points come from
        s.job.1 = Era::Renewal;
        s.menu.toggle_for(HotkeyAction::ToggleStatus);
        assert!(s.frame(|_| {}).text("TRAITS").is_some());
    });
}

#[test]
fn status_fits_or_scrolls_to_the_picked_row() {
    on_every_screen(|s| {
        s.menu.toggle_for(HotkeyAction::ToggleStatus);
        s.check("status");
        for label in [
            "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT",
        ] {
            let shot = s.frame(|ui| ui.key_down = true);
            assert!(
                shot.text(label).is_some(),
                "{label} is out of sight at {:?}",
                s.screen
            );
            s.look(&shot, &format!("menu-status-{label}-{:.0}", s.screen.0));
        }
    });
}

#[test]
fn quests_and_party_fit() {
    on_every_screen(|s| {
        s.menu.toggle_for(HotkeyAction::ToggleQuest);
        s.check("quests");
        s.menu.toggle_for(HotkeyAction::ToggleParty);
        s.check("party");
        s.frame(|ui| ui.key_down = true);
        s.frame(|ui| ui.key_enter = true);
        s.check("party-actions");
        s.menu.toggle_for(HotkeyAction::ToggleParty);
        s.menu.toggle_for(HotkeyAction::ToggleParty);
        s.frame(next_tab);
        s.check("party-settings");
        s.party = None;
        s.frame(|_| {});
        s.check("party-none");
    });
}

#[test]
fn the_friends_fit() {
    on_every_screen(|s| {
        s.menu.toggle_for(HotkeyAction::ToggleFriends);
        s.check("friends");
        s.frame(|ui| ui.key_enter = true);
        s.frame(|ui| ui.key_enter = true);
        s.check("friends-whisper");
        s.friends = FriendList::default();
        s.menu.toggle_for(HotkeyAction::ToggleFriends);
        s.menu.toggle_for(HotkeyAction::ToggleFriends);
        s.frame(|ui| ui.key_enter = true);
        s.check("friends-none");
    });
}

#[test]
fn the_commands_fit() {
    let recruit = |aid, name: &str, locked| Recruit {
        aid,
        name: name.into(),
        locked,
    };
    on_every_screen(|s| {
        s.menu.toggle_for(HotkeyAction::ToggleCommands);
        assert!(s.menu.wants_commands());
        s.menu.set_commands(CommandsInfo {
            recruits: vec![
                recruit(10, "Celestial Valkyrie of the Heavens", true),
                recruit(11, "Bram", false),
            ],
            lines: vec!["/heal the tank, then come back to Prontera and wait".into(); 10],
            server_commands: true,
            emote_sizes: vec![Some((40.0, 40.0)); 80],
        });
        for tab in ["companions", "emotes", "lines", "world"] {
            s.check(&format!("commands-{tab}"));
            s.frame(next_tab);
        }
        s.menu.set_commands(CommandsInfo::default());
        s.party = None;
        s.check("commands-none");
    });
}

#[test]
fn the_game_master_page_fits() {
    let search = |s: &mut Stage, text: &str| {
        s.frame(|ui| ui.pressed_codes.push(Code::KeyS));
        s.frame(|ui| ui.typed_chars = text.chars().collect());
    };
    let enter = |s: &mut Stage| drop(s.frame(|ui| ui.key_enter = true));
    on_every_screen(|s| {
        s.menu.open();
        s.menu.set_screen(Screen::GameMaster);
        assert!(s.menu.wants_game_maps());
        s.menu.set_game_maps(
            nostalre_game::game_master::maps(Era::Renewal).collect(),
            None,
        );
        assert!(!s.menu.wants_game_maps());
        s.check("gm-kinds");
        s.frame(|ui| ui.key_down = true);
        enter(s);
        s.check("gm-sorts");
        s.frame(|ui| ui.key_down = true);
        enter(s);
        s.check("gm-items");
        for _ in 0..2 {
            s.frame(|ui| ui.key_delete = true);
            s.check("gm-items-wider");
        }
        search(s, "dagger");
        s.check("gm-items-search");
        enter(s);
        enter(s);
        s.check("gm-items-how-many");
        s.menu
            .on_escape(&mut BuildCtx::test(&mut s.character, &s.data));
        s.frame(next_tab);
        s.check("gm-upgrade");
        enter(s);
        s.check("gm-upgrade-to");
        s.menu
            .on_escape(&mut BuildCtx::test(&mut s.character, &s.data));
        s.frame(next_tab);
        s.check("gm-enchant");
        enter(s);
        s.check("gm-enchant-slots");
        enter(s);
        s.check("gm-enchant-with");
        s.frame(next_tab);
        s.check("gm-warp");
        s.frame(next_tab);
        s.check("gm-monsters");
        enter(s);
        s.check("gm-monsters-how-many");
        s.menu
            .on_escape(&mut BuildCtx::test(&mut s.character, &s.data));
        s.frame(next_tab);
        s.check("gm-levels");
        enter(s);
        s.check("gm-levels-how-many");
    });
}

/// A handheld's page: a desktop's list leaves it out
#[test]
fn the_controller_page_fits_from_top_to_bottom() {
    on_every_screen(|s| {
        s.menu.open();
        s.menu.set_screen(Screen::Settings);
        s.frame(|_| {});
        for row in [0, 5, 11, 17, 23, 29] {
            s.menu.settings.show_controller(row);
            // the page scrolls to the row the arrows go to
            s.frame(|ui| ui.key_down = true);
            s.check(&format!("controller-{row}"));
        }
        // what M1 can do
        s.menu.settings.show_controller(16);
        s.frame(|ui| ui.key_enter = true);
        s.check("controller-actions");
        s.frame(|ui| ui.key_up = true);
        s.check("controller-actions-up");
    });
}

#[test]
fn every_settings_page_fits_from_top_to_bottom() {
    on_every_screen(|s| {
        s.menu.open();
        s.menu.set_screen(Screen::Settings);
        s.frame(|_| {});
        for page in 0..12 {
            s.check(&format!("settings-{page}"));
            // up from the first row wraps to the last: the page's other end
            s.frame(|ui| ui.key_up = true);
            s.check(&format!("settings-{page}-end"));
            s.frame(next_tab);
        }
    });
}

/// The menu in the Dwarven Forge, its bag open
fn forged_bag() -> Stage {
    FORGE.set(true);
    let mut stage = Stage::new(SCREENS[1]);
    stage.menu.open_on(HotkeyAction::ToggleInventory);
    stage
}

#[test]
fn a_tabs_whole_plate_takes_the_finger() {
    let mut stage = forged_bag();
    let shot = stage.frame(|_| {});
    let tab = shot.widget(WidgetId(TAB_BASE_ID + 2)).unwrap();
    let label = shot.text("Etc").unwrap().rect;
    assert!(tab.x <= label.x - 10.0 && tab.x + tab.w >= label.x + label.w + 10.0);
}

#[test]
fn the_slot_picked_with_the_controller_is_lit() {
    let mut stage = forged_bag();
    stage.frame(|ui| ui.pressed_codes.push(Code::KeyS));
    let shot = stage.frame(|_| {});
    let slot = |i: u32| shot.widget(WidgetId(SLOT_BASE_ID + i)).unwrap();
    // its embers lie on the slot
    assert_eq!((shot.pieces_on(slot(0)), shot.pieces_on(slot(1))), (2, 1));
}

forge_too!(
    the_first_page_fits,
    a_question_fits_its_line,
    items_fit,
    the_choosers_over_the_bag_fit,
    equipment_fits_and_its_names_can_be_read,
    skills_and_the_skill_bar_picker_fit,
    classic_shows_no_traits_and_its_own_skill_tree,
    status_fits_or_scrolls_to_the_picked_row,
    quests_and_party_fit,
    the_friends_fit,
    the_commands_fit,
    the_game_master_page_fits,
    the_controller_page_fits_from_top_to_bottom,
    every_settings_page_fits_from_top_to_bottom,
);
