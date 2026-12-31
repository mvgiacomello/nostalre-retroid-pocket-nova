//! The HUD at the screens it must fit, its on-screen controls drawn: nothing on the hotbar or the gauges.
//! `NOSTALRE_UI_SHOTS=<folder>` saves the pictures.
use super::*;
use crate::game::hotkey_bar::{HotkeyBarWindow, dock_height};
use crate::game::levelup_notification_window::LevelUpNotificationWindow;
use crate::menu::layouts::{SCREENS, forge_too, look};
use crate::{InGameWindow, Window};
use nostalre_game::character::Character;
use nostalre_game::data_table::DataTable;
use nostalre_ui::context::{Finger, UiContext};
use nostalre_ui::frame::WidgetId;
use nostalre_ui::layout_check::{Shot, atlas_at, meet};
use nostalre_ui::state::StateCache;
use nostalre_ui::test_support::frame_at;

const HOTBAR_SLOT: u32 = 1310;

struct Stage {
    ctx: UiContext,
    state: StateCache,
    character: Character,
    hud: Hud,
    bar: HotkeyBarWindow,
    up: LevelUpNotificationWindow,
    dpi: f32,
}

impl Stage {
    fn at((w, h, dpi): (f32, f32, f32)) -> Self {
        let mut character = Character::new();
        character.hotkeys.set_visible_rows(1);
        (character.hp, character.max_hp) = (1_234_567, 1_234_567);
        (character.sp, character.max_sp) = (12_345, 12_345);
        character.base_level = 250;
        character.inventory.zeny = 2_147_483_647;
        let hud = Hud {
            layout: HudLayout::Modern,
            touch_controls: true,
            input: HudInput {
                ping_ms: Some(12),
                place: Some(Place {
                    map: "prontera".into(),
                    x: 156,
                    y: 191,
                }),
                player_cast: Some(CastInfo {
                    name: "Storm Gust".into(),
                    remaining: 1.0,
                    total: 4.0,
                }),
                touch_slots: TouchSlots {
                    talk: Some("Kafra Employee".into()),
                    sit: Some(false),
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };
        let mut ctx = UiContext::new(w, h);
        (ctx.frameless, ctx.theme) = (true, look(dpi));
        Self {
            ctx,
            state: StateCache::new(),
            character,
            hud,
            bar: HotkeyBarWindow::new(),
            up: LevelUpNotificationWindow::new(),
            dpi,
        }
    }

    fn frame(&mut self) -> Shot {
        let atlas = atlas_at(self.dpi);
        let data = DataTable::new();
        let mut ui = frame_at(&mut self.ctx, &mut self.state, atlas);
        let mut ctx = BuildCtx::test(&mut self.character, &data);
        let placed = self.hud.build(&mut ui, &ctx, dock_height(1));
        self.bar.dock = Some(placed.hotkeys);
        self.bar.hidden = placed.hotkeys_hidden;
        self.bar.build(&mut ui, &mut ctx);
        self.up.build(&mut ui, ctx.character, Some(placed.up));
        Shot::take(ui, atlas)
    }
}

/// The widgets of the on-screen controls
fn controls(shot: &Shot) -> Vec<Rect> {
    (7010..7040)
        .filter_map(|id| shot.widget(WidgetId(id)))
        .collect()
}

#[test]
fn the_on_screen_controls_stand_clear_of_the_hotbar_and_the_gauges() {
    for screen in SCREENS {
        let mut stage = Stage::at(screen);
        let shot = stage.frame();
        shot.save(&format!(
            "hud-touch-{}x{}",
            screen.0 as u32, screen.1 as u32
        ));
        // the round buttons' boxes may meet at a corner where they do not (`touch.rs` measures those)
        let problems: Vec<_> = shot
            .problems()
            .into_iter()
            .filter(|p| !p.starts_with("widget"))
            .collect();
        assert!(problems.is_empty(), "{screen:?}: {problems:#?}");
        let controls = controls(&shot);
        assert!(controls.len() > 15, "every control is drawn");
        let slots = (0..9).filter_map(|i| shot.widget(WidgetId(HOTBAR_SLOT + i)));
        for slot in slots {
            for c in &controls {
                assert!(
                    !meet(slot, *c),
                    "{screen:?}: {c:?} on the hotbar's {slot:?}"
                );
            }
        }
        for c in &controls {
            let on_screen =
                c.x >= 0.0 && c.y >= 0.0 && c.x + c.w <= screen.0 && c.y + c.h <= screen.1;
            assert!(on_screen, "{screen:?}: {c:?}");
        }
        for words in [
            "HP",
            "BaseLv",
            "JobLv",
            "StormGust",
            "Weight",
            "Prontera",
            "prontera",
        ] {
            for t in shot
                .texts
                .iter()
                .filter(|t| t.text.replace(' ', "").contains(words))
            {
                for c in &controls {
                    assert!(!meet(t.rect, *c), "{screen:?}: {c:?} on {t:?}");
                }
            }
        }
    }
}

/// The buttons that lead to a level's points, over the gauges' left half: on no word, no control and not on the player
#[test]
fn the_up_buttons_cover_nothing() {
    for screen in SCREENS {
        for pad in [true, false] {
            let mut stage = Stage::at(screen);
            stage.ctx.pad_labels = pad;
            // the size of kRO's picture at 150%
            stage.up.set_texture_sizes(&|_| Some((42, 42)));
            stage.up.notify_base_level_up();
            stage.up.notify_job_level_up();
            (stage.character.status_point, stage.character.skill_point) = (3, 1);
            stage.frame();
            let shot = stage.frame();
            shot.save(&format!("hud-up-{pad}-{}", screen.0 as u32));
            for id in [2711, 2712] {
                let up = shot.widget(WidgetId(id)).expect("drawn");
                let player = Rect::new(screen.0 / 2.0 - 32.0, 0.0, 64.0, screen.1);
                assert!(!meet(up, player), "{screen:?} pad {pad}: on the player");
                // the Forge's say which page they lead to
                let others = shot.texts.iter();
                for t in others.filter(|t| !["Skills", "Status"].contains(&t.text.as_str())) {
                    assert!(!meet(up, t.rect), "{screen:?} pad {pad}: on {t:?}");
                }
                for c in controls(&shot) {
                    assert!(!meet(up, c), "{screen:?} pad {pad}: on {c:?}");
                }
            }
        }
    }
}

/// The party, what attacks the player and the chat each have their place, however many are in the party
#[test]
fn the_party_the_attackers_and_the_chat_share_the_left_side() {
    use crate::game::chat_window::{ChatChannel, ChatWindow};
    use nostalre_game::party::{Party, PartyMember};
    const LINE: [f32; 4] = [0.9, 0.8, 0.7, 1.0];
    let data = DataTable::new();
    for screen in SCREENS {
        for (others, pad) in (0..=5).flat_map(|n| [(n, true), (n, false)]) {
            let mut party = Party::new("Adventurers".into());
            party.members = (0..others)
                .map(|i| PartyMember {
                    aid: 10 + i,
                    name: format!("Companion Number {i}"),
                    online: true,
                    base_level: 175,
                    hp: Some(50),
                    max_hp: Some(100),
                    ..Default::default()
                })
                .collect();
            let mut stage = Stage::at(screen);
            stage.hud.input.attackers = (0..6)
                .map(|i| Unit {
                    name: format!("Skeleton Archer {i}"),
                    hp: Some(0.5),
                })
                .collect();
            let mut chat = ChatWindow::new();
            chat.frameless = true;
            chat.max_width = Some(chat_w(screen.0));
            for i in 0..20 {
                chat.add_message(format!("Chat line {i}"), LINE, ChatChannel::System);
            }
            let atlas = atlas_at(stage.dpi);
            let what = format!("{screen:?}, {others} others, pad {pad}");
            // the controls were drawn a moment ago: the chat comes back from where they sent it
            for (i, shown_pad) in [false, pad, pad].into_iter().enumerate() {
                stage.ctx.pad_labels = shown_pad;
                let mut ui = frame_at(&mut stage.ctx, &mut stage.state, atlas);
                let mut ctx = BuildCtx::test(&mut stage.character, &data);
                ctx.party = Some(&party);
                stage.hud.input.chat = chat.bounds();
                let placed = stage.hud.build(&mut ui, &ctx, dock_height(1));
                chat.bottom_reserve = placed.chat_reserve;
                chat.keep_under = placed.party;
                chat.build(&mut ui, &mut ctx);
                if i == 2 && others % 2 == 1 && std::env::var_os("NOSTALRE_UI_SHOTS").is_some() {
                    let shot = Shot::take(ui, atlas);
                    shot.save(&format!("left-{}-{others}-{pad}", screen.0 as u32));
                }
            }
            stage.ctx.pad_labels = pad;
            let mut ui = frame_at(&mut stage.ctx, &mut stage.state, atlas);
            let mut ctx = BuildCtx::test(&mut stage.character, &data);
            ctx.party = Some(&party);
            let dock = stage.hud.build(&mut ui, &ctx, dock_height(1)).hotkeys;
            let shot = Shot::take(ui, atlas);
            let chat = chat.bounds().expect("the chat is shown");
            // three lines, two at the largest text under the controls with five others
            assert!(chat.h >= LEAST_H - 18.0, "{what}: {chat:?}");
            let beside = chat.x + chat.w <= dock.x;
            assert!(beside || chat.y + chat.h <= dock.y, "{what}: {chat:?}");
            assert!(pad || chat.y + chat.h <= shot.widget(WidgetId(7011)).unwrap().y);
            for t in &shot.texts {
                assert!(!meet(t.rect, chat), "{what}: {t:?} on the chat {chat:?}");
            }
            let named = shot.texts.iter().filter(|t| t.text.contains("Archer"));
            assert!(named.count() >= 3, "{what}: who attacks is told");
            let problems: Vec<_> = shot
                .problems()
                .into_iter()
                // the shade behind the chat reaches off the screen, under the words
                .filter(|p| !p.starts_with("widget") && !p.contains("shape Rect { x: -"))
                .collect();
            assert!(problems.is_empty(), "{what}: {problems:#?}");
        }
    }
}

/// A map's long name stops short of the buttons beside the minimap, which reach further down than it
#[test]
fn a_long_map_name_stays_clear_of_the_buttons_beside_the_minimap() {
    for screen in SCREENS {
        let mut stage = Stage::at(screen);
        let place = stage.hud.input.place.as_mut().unwrap();
        place.map = "Prontera, Capital of Rune Midgard".into();
        let shot = stage.frame();
        let name = shot.texts.iter().find(|t| t.text.contains("Pront"));
        let name = name.expect("the map is named");
        for c in controls(&shot) {
            assert!(!meet(name.rect, c), "{screen:?}: {c:?} on {name:?}");
        }
    }
}

/// `others` in the party beside the player
fn party_of(others: u32) -> nostalre_game::party::Party {
    let mut party = nostalre_game::party::Party::new("Adventurers".into());
    party.members = (0..others)
        .map(|i| nostalre_game::party::PartyMember {
            aid: 10 + i,
            name: format!("Companion Number {i}"),
            online: true,
            base_level: 175,
            hp: Some(50),
            max_hp: Some(100),
            ..Default::default()
        })
        .collect();
    party
}

/// The line typed over the on-screen keyboard and the lines above it leave the party alone
#[test]
fn the_chat_over_the_keyboard_stands_under_the_party() {
    use crate::game::chat_window::{ChatChannel, ChatWindow};
    let data = DataTable::new();
    for screen in SCREENS {
        for (others, pad) in (0..=5).flat_map(|n| [(n, true), (n, false)]) {
            let party = party_of(others);
            let mut stage = Stage::at(screen);
            stage.ctx.pad_labels = pad;
            // the Nova's keyboard, 590 of its 960 pixels
            stage.ctx.keyboard_h = screen.1 * 0.61;
            let mut chat = ChatWindow::new();
            chat.frameless = true;
            chat.max_width = Some(chat_w(screen.0));
            for i in 0..20 {
                chat.add_message(format!("Chat line {i}"), [1.0; 4], ChatChannel::System);
            }
            chat.open();
            let atlas = atlas_at(stage.dpi);
            for last in [false, true] {
                let mut ui = frame_at(&mut stage.ctx, &mut stage.state, atlas);
                let mut ctx = BuildCtx::test(&mut stage.character, &data);
                ctx.party = Some(&party);
                stage.hud.input.chat = chat.bounds();
                let placed = stage.hud.build(&mut ui, &ctx, dock_height(1));
                (chat.bottom_reserve, chat.keep_under) = (placed.chat_reserve, placed.party);
                chat.build(&mut ui, &mut ctx);
                if !last {
                    continue;
                }
                let what = format!("{screen:?}, {others} others, pad {pad}");
                let at = chat.bounds().unwrap();
                assert!(at.y + at.h <= screen.1 * 0.39, "{what}: {at:?}");
                let under = placed.party.map_or(0.0, |p| p.y + p.h);
                assert!(at.y >= under, "{what}: {at:?} over {under}");
                // the largest text leaves five others and the line alone
                assert!(at.h >= 22.0 + 14.0 || others == 5, "{what}: {at:?}");
            }
        }
    }
}

/// The announcements stand on nothing: not the party, what attacks the player, the target, the minimap, the controls
#[test]
fn the_announcements_have_a_place_of_their_own() {
    let data = DataTable::new();
    let tip =
        "[Tip] You can move to the next save point with the Kafra Employee's teleport service.";
    for screen in SCREENS {
        for (others, pad, target) in (0..=5).flat_map(|n| [(n, true, true), (n, false, false)]) {
            let party = party_of(others);
            let mut stage = Stage::at(screen);
            stage.ctx.pad_labels = pad;
            stage.hud.input.target = target.then(|| TargetInfo {
                id: 1,
                unit: Unit {
                    name: "Skeleton Archer".into(),
                    hp: Some(0.5),
                },
                level: Some(50),
                boss: false,
                cast: None,
                target: None,
            });
            stage.hud.input.attackers = vec![
                Unit {
                    name: "Skeleton Archer".into(),
                    hp: Some(0.5),
                };
                4
            ];
            let atlas = atlas_at(stage.dpi);
            let mut draw = |said: bool| {
                let mut ui = frame_at(&mut stage.ctx, &mut stage.state, atlas);
                let mut ctx = BuildCtx::test(&mut stage.character, &data);
                ctx.party = Some(&party);
                let placed = stage.hud.build(&mut ui, &ctx, dock_height(1));
                let mut place = placed.announce;
                if said {
                    place.say(&mut ui, tip, [1.0, 0.0, 0.0, 1.0], 1.0);
                    place.run(&mut ui, "Maintenance", (500.0, 1.0), 250.0);
                    place.say(&mut ui, &"x".repeat(50), style::TEXT, 0.5);
                }
                (Shot::take(ui, atlas), placed, place)
            };
            let (before, placed, _) = draw(false);
            let (shot, _, end) = draw(true);
            let what = format!("{screen:?}, {others} others, pad {pad}");
            shot.save(&format!("announce-{}-{others}-{pad}", screen.0 as u32));
            let from = placed.announce;
            let taken = Rect::new(
                from.left,
                from.top,
                from.right - from.left,
                end.top - from.top,
            );
            assert!(end.top < screen.1 * 0.6, "{what}: {taken:?}");
            assert!(!meet(taken, placed.minimap), "{what}");
            for c in controls(&before) {
                assert!(!meet(taken, c), "{what}: {c:?}");
            }
            for t in before.texts.iter().filter(|t| t.rect.x < from.right) {
                // the place's name reaches left of the minimap, under it
                let named = t.rect.x + t.rect.w > from.right;
                assert!(named || !meet(taken, t.rect), "{what}: on {t:?}");
            }
            for t in &shot.texts[before.texts.len()..] {
                let within = t.rect.x >= from.left && t.rect.x + t.rect.w <= from.right;
                assert!(within, "{what}: {t:?}");
            }
        }
    }
}

/// At 200% the party and the minimap leave a strip no line fits in: it ran down over the gauges, off the screen. The
/// announcement goes over the minimap there
#[test]
fn an_announcement_is_no_tower_at_the_largest_scale() {
    let tip = "[Tip] You can move to the next save point with the Kafra Employee's teleport service, \
               and come back the same way for a small fee.";
    let data = DataTable::new();
    for (others, pad) in [(0, true), (0, false), (5, true), (5, false)] {
        let party = party_of(others);
        let mut stage = Stage::at((640.0, 480.0, 2.0));
        stage.ctx.pad_labels = pad;
        let atlas = atlas_at(stage.dpi);
        let mut ui = frame_at(&mut stage.ctx, &mut stage.state, atlas);
        let mut ctx = BuildCtx::test(&mut stage.character, &data);
        ctx.party = Some(&party);
        let mut place = stage.hud.build(&mut ui, &ctx, dock_height(1)).announce;
        assert!(place.left >= party::RIGHT_EDGE && place.right <= 640.0);
        place.say(&mut ui, tip, [1.0, 0.0, 0.0, 1.0], 1.0);
        Shot::take(ui, atlas).save(&format!("announce-640-{others}-{pad}"));
        assert!(place.top < 240.0, "{others} others, pad {pad}: {place:?}");
    }
}

/// With a controller in hand its row is drawn, and a finger on a slot is the slot's; off it, the first finger back
/// lands on the control that comes up there
#[test]
fn a_tap_on_the_controllers_row_is_not_the_hidden_sticks() {
    for screen in SCREENS {
        let mut stage = Stage::at(screen);
        stage.ctx.pad_labels = true;
        let shot = stage.frame();
        shot.check(&format!("hud-pad-{}x{}", screen.0 as u32, screen.1 as u32));
        let zones = stage.hud.touch_zones().to_vec();
        for i in 0..9 {
            let slot = shot.widget(WidgetId(HOTBAR_SLOT + i)).unwrap();
            let taken = zones.iter().any(|z| meet(slot, *z));
            assert!(!taken, "{screen:?}: slot {} is under a control", i + 1);
        }
        stage.ctx.pad_labels = false;
        let stick = stage.frame().widget(WidgetId(7010)).unwrap();
        let top = (stick.x + stick.w / 2.0, stick.y + 8.0);
        assert!(zones.iter().any(|z| z.contains(top.0, top.1)));
    }
}

/// Auto fight is never on unseen: its pill stands clear of everything on each screen, under the target's plate,
/// and a tap on it stops auto fight
#[test]
fn the_auto_fight_pill_shows_and_a_tap_on_it_is_told() {
    for screen in SCREENS {
        let mut stage = Stage::at(screen);
        stage.ctx.pad_labels = true;
        stage.hud.input.auto_fight = Some(AutoFightPill {
            text: "Fighting  ·  Select+X stops".into(),
            stopped: false,
        });
        stage.frame();
        let shot = stage.frame();
        shot.check(&format!("hud-auto-{}x{}", screen.0 as u32, screen.1 as u32));
        let pill = shot.widget(WidgetId(7005)).expect("the pill is drawn");
        assert!(!stage.hud.take_auto_fight_tap());
        (stage.ctx.mouse_x, stage.ctx.mouse_y) = (pill.x + 20.0, pill.y + pill.h / 2.0);
        stage.ctx.mouse_clicked = true;
        stage.frame();
        assert!(stage.hud.take_auto_fight_tap(), "{screen:?}");
        assert!(!stage.hud.take_auto_fight_tap(), "told once");
    }
}

#[test]
fn touch_controls_switched_off_are_gone_with_either_hints() {
    for screen in SCREENS {
        let mut stage = Stage::at(screen);
        let stick = stage.frame().widget(WidgetId(7010)).unwrap();
        // a thumb on the stick, pushed up
        let mut thumb = Finger {
            id: 1,
            x: stick.x + stick.w / 2.0,
            y: stick.y + stick.h / 2.0,
            landed: true,
            lifted: false,
        };
        stage.ctx.fingers = vec![thumb];
        stage.frame();
        (thumb.y, thumb.landed) = (stick.y, false);
        stage.ctx.fingers = vec![thumb];
        stage.frame();
        assert!(stage.hud.touch_input().stick.1 < 0.0);

        stage.hud.touch_controls = false;
        for pad_labels in [false, true] {
            stage.ctx.pad_labels = pad_labels;
            let shot = stage.frame();
            let (w, h) = (screen.0 as u32, screen.1 as u32);
            shot.check(&format!("hud-touch-off-{pad_labels}-{w}x{h}"));
            assert_eq!(stage.hud.touch_input().stick, (0.0, 0.0), "the walk stops");
            assert!(stage.hud.touch_zones().is_empty(), "a tap is the ground's");
            assert!(controls(&shot).is_empty());
        }
    }
}

#[test]
fn a_dialogs_panel_takes_the_controls_away() {
    let mut stage = Stage::at(SCREENS[1]);
    stage.frame();
    assert!(!stage.hud.touch_zones().is_empty());
    stage.hud.input.panel_up = true;
    let shot = stage.frame();
    assert!(controls(&shot).is_empty() && stage.hud.touch_zones().is_empty());
}

#[test]
fn the_chat_keeps_above_the_turn_buttons() {
    for screen in SCREENS {
        let mut stage = Stage::at(screen);
        let shot = stage.frame();
        let turn = shot.widget(WidgetId(7011)).unwrap();
        let atlas = atlas_at(stage.dpi);
        let ui = frame_at(&mut stage.ctx, &mut stage.state, atlas);
        assert!(screen.1 - stage.hud.touch_left_column_h(&ui) <= turn.y);
    }
}

/// Upright, the SP bar already meets the wallet in the plain look: the plates are to cover no more than that
#[test]
fn the_forges_plates_cover_none_of_the_huds_text() {
    for screen in SCREENS.into_iter().chain([(640.0, 853.0, 1.5)]) {
        let covered = |theme| {
            let mut stage = Stage::at(screen);
            stage.ctx.pad_labels = true;
            stage.ctx.theme = theme;
            let shot = stage.frame();
            shot.save(&format!("hud-plates-{}x{}", screen.0, screen.1));
            shot.covered()
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>()
        };
        let forge = nostalre_ui::layout_check::forge_at(screen.2);
        assert_eq!(covered(Some(forge)), covered(None), "{screen:?}");
    }
}

/// The gauges' plate and the wallet's stand apart, or are one
#[test]
fn the_forges_plates_do_not_run_into_each_other() {
    use nostalre_renderer::ui_theme::{Piece, TEXTURE};
    use nostalre_ui::draw::TextureRef;
    for (w, h, dpi) in SCREENS {
        let art = nostalre_ui::layout_check::forge_at(dpi);
        let cut = art.cut(Piece::PanelSmall);
        let corner = [
            cut.x[0] as f32 / art.size.0 as f32,
            cut.y[0] as f32 / art.size.1 as f32,
        ];
        let shadow = cut.margin as f32 / dpi;
        let mut stage = Stage::at((w, h, dpi));
        (stage.ctx.theme, stage.ctx.pad_labels) = (Some(art), true);
        let mut ui = frame_at(&mut stage.ctx, &mut stage.state, atlas_at(dpi));
        let data = DataTable::new();
        let ctx = BuildCtx::test(&mut stage.character, &data);
        stage.hud.build(&mut ui, &ctx, dock_height(1));
        let mut plates = Vec::new();
        for c in &ui.draw_calls {
            let near = |v: [f32; 2]| (0..2).all(|i| (v[i] - corner[i]).abs() < 1e-4);
            let themed = matches!(&c.texture, TextureRef::Named(n) if &**n == TEXTURE);
            if !themed || !c.vertices.iter().any(|v| near(v.tex_coord)) {
                continue;
            }
            let along = |i: usize| c.vertices.iter().map(move |v| v.position[i]);
            // those at the screen's foot
            if along(1).fold(0.0, f32::max) > h - 20.0 {
                let (from, to) = (
                    along(0).fold(f32::MAX, f32::min),
                    along(0).fold(0.0, f32::max),
                );
                plates.push((from + shadow, to - shadow));
            }
        }
        plates.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(!plates.is_empty(), "{w}x{h}: no plate found");
        for pair in plates.windows(2) {
            assert!(pair[0].1 <= pair[1].0 + 0.5, "{w}x{h}: {plates:?}");
        }
    }
}

/// The last line of an announcement stood on the rim of its iron plate
#[test]
fn the_forges_announcement_keeps_its_lines_off_the_rim() {
    use nostalre_ui::draw::TextureRef;
    const RIM: f32 = 8.0;
    let mut stage = Stage::at(SCREENS[0]);
    stage.ctx.theme = Some(nostalre_ui::layout_check::forge_at(stage.dpi));
    let mut ui = frame_at(&mut stage.ctx, &mut stage.state, atlas_at(stage.dpi));
    let (left, right, top) = (200.0, 480.0, 14.0);
    let mut place = super::AnnouncePlace { left, right, top };
    let tip = "[Tip] You can leave through the bluish warp gate, going up.";
    place.say(&mut ui, tip, [1.0, 0.0, 0.0, 1.0], 1.0);
    // the next plate's gap is counted in `place.top`
    let (head, foot) = (top + RIM, place.top - 6.0 - RIM);
    let letters = ui
        .draw_calls
        .iter()
        .filter(|c| matches!(c.texture, TextureRef::FontAtlas));
    for v in letters.flat_map(|c| c.vertices.iter()) {
        let y = v.position[1];
        assert!(
            y >= head && y <= foot,
            "{y} on a plate from {head} to {foot}"
        );
    }
}

forge_too!(
    the_on_screen_controls_stand_clear_of_the_hotbar_and_the_gauges,
    the_up_buttons_cover_nothing,
    the_party_the_attackers_and_the_chat_share_the_left_side,
    a_long_map_name_stays_clear_of_the_buttons_beside_the_minimap,
    the_chat_over_the_keyboard_stands_under_the_party,
    the_announcements_have_a_place_of_their_own,
    an_announcement_is_no_tower_at_the_largest_scale,
    a_tap_on_the_controllers_row_is_not_the_hidden_sticks,
    the_auto_fight_pill_shows_and_a_tap_on_it_is_told,
    touch_controls_switched_off_are_gone_with_either_hints,
    a_dialogs_panel_takes_the_controls_away,
    the_chat_keeps_above_the_turn_buttons,
);
