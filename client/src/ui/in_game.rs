use crate::game_state::{GameState, TOKEN_OF_SIEGFRIED};
use crate::ui::escape::{EscapeGame, modal_besides_menu, route_escape};
use crate::ui::windows::{Dispatch, REGISTRY, Windows};
use nostalre_game::boss_info::BossMark;
use nostalre_game::character::Character;
use nostalre_game::cursor::RenderEntry;
use nostalre_game::effect::casting_skill;
use nostalre_game::entity::{Entity, EntityCategory, EntityState};
use nostalre_game::event::GameEvent;
use nostalre_game::guild::Guild;
use nostalre_game::keybinding::HotkeyAction;
use nostalre_game::minimap_mark::{CrimsonMarks, MinimapMarks};
use nostalre_game::navigation::Navigation;
use nostalre_game::party::Party;
use nostalre_game::quest::QuestMarker;
use nostalre_ui::context::UiContext;
use nostalre_ui::frame::{UiFrame, WidgetId};
use nostalre_ui_component::game::basic_info_window::BASIC_INFO_WINDOW_ID;
use nostalre_ui_component::game::chat_window::CHAT_WINDOW_ID;
use nostalre_ui_component::game::drop_quantity_dialog::DropQuantityDialog;
use nostalre_ui_component::game::hotkey_bar::{HOTKEY_BAR_WINDOW_ID, PAD_ROW_H, dock_height};
use nostalre_ui_component::game::inventory_window::INV_WINDOW_ID;
use nostalre_ui_component::game::levelup_notification_window::LevelUpClick;
use nostalre_ui_component::game::minimap_window::{MarkerType, MinimapMarker, quest_marker_color};
use nostalre_ui_component::game::refine_window::REFINE_WINDOW_ID;
use nostalre_ui_component::game::world_map_window::WORLD_MAP_WINDOW_ID;
use nostalre_ui_component::hud::{self, AnnouncePlace, CastInfo, Place, TargetInfo, Unit};
use nostalre_ui_component::{BuildCtx, InGameWindow, Window};
use std::collections::HashMap;

pub fn build_in_game_ui(
    game: &mut GameState,
    windows: &mut Windows,
    ui: &mut UiFrame,
    texture_size_fn: &dyn Fn(&str) -> Option<(u32, u32)>,
    _render_list: &[RenderEntry],
) -> Vec<GameEvent> {
    let mut events = Vec::new();

    ui.ctx.frameless = windows.hud.is_modern();
    windows.hud.input.panel_up = std::mem::take(&mut ui.ctx.panel_up);
    windows.npc_shop.setup_modal(ui);
    // a question over it is answered first
    if !windows.confirm_dialog.asks() {
        windows.item_info_window.setup_modal(ui);
    }

    // The server never sends our own HP via party, and same-map members' HP only
    // arrives on change — so refresh rows from live state before `ctx` borrows
    // the party immutably.
    sync_party_live_state(game);
    if windows.hud.is_modern() {
        let input = &mut windows.hud.input;
        input.player_cast = player_cast(game);
        input.target = hud_target(game);
        input.attackers = attackers(game);
        let clock = &game.session.server_time;
        input.ping_ms = clock.is_synced().then(|| clock.rtt());
        input.place = place(game);
        input.chat = windows.chat_window.bounds();
    }
    windows.chat_window.frameless = windows.hud.is_modern();
    windows.chat_window.max_width = windows
        .hud
        .is_modern()
        .then(|| hud::chat_w(ui.ctx.screen_width));
    if windows.hud.is_modern() {
        game.character.hide_inventory_behind_storage();
    }

    let local_aid = game
        .session
        .login_session
        .as_ref()
        .map(|s| s.account_id)
        .unwrap_or(0);
    let local_gid = local_aid;
    let job_class = game.world.entities.player_job();
    let sex = game.world.entities.player().map_or(0, |e| e.sex);

    let mut ctx = BuildCtx {
        character: &mut game.character,
        data: &game.data_table,
        party: game.party.as_ref(),
        friends: &game.friends,
        guild: game.guild.as_ref(),
        quest_log: &game.quest_log,
        homunculus: game.companions.homunculus.as_ref(),
        mercenary: game.companions.mercenary.as_ref(),
        pet: &game.companions.pet,
        companion_ai: &mut game.companions.companion_ai,
        job_class,
        sex,
        local_aid,
        local_gid,
        era: game.era,
    };

    // the menu's World Map closes the menu; one opened over the map covers it for good. The dead have their own menu,
    // and its chat line
    if windows.hud.is_modern() && (windows.menu.is_open() || windows.system_menu.dead) {
        windows.world_map_window.close();
    }
    windows
        .world_map_window
        .set_place(game.session.current_map.as_deref(), ctx.data);
    if windows.world_map_window.is_open() {
        if let Some(coords) = &game.session.map_coords {
            windows.world_map_window.map_width = coords.gat_width();
            windows.world_map_window.map_height = coords.gat_height();
        }
        if let Some(player) = game.world.entities.player() {
            windows.world_map_window.player_position = Some(player.movement.position());
            windows.world_map_window.player_direction = player.facing();
        }
    }

    // Snapshot before the Escape router, which can dismiss the dialog itself.
    let had_disconnect_dialog =
        game.session.disconnect_dialog_shown && windows.confirm_dialog.state.is_some();

    events.extend(route_escape(
        ui,
        windows,
        EscapeGame {
            pending_casts: &mut game.pending_casts,
            capture_targeting: &mut game.companions.capture_targeting,
            pet_roulette: &mut game.companions.pet_roulette,
            combat: &mut game.combat,
        },
        &mut ctx,
    ));

    let other_modal = modal_besides_menu(windows, ui, &ctx);
    let info_up = windows.item_info_window.takes_keys();
    if other_modal || info_up || windows.menu.owns_keyboard(&ctx) {
        ui.block_keyboard();
    }

    // a confirmation over other windows (an invitation while an NPC talks, or while the player lies dead) takes the
    // keys: one Enter does not answer both
    let asked = windows.confirm_dialog.asks();
    if asked {
        // the same buttons in the same place: a tap would answer both
        windows.system_menu.withdraw_question();
    }
    let c = &mut *ui.ctx;
    let own_keys = |c: &mut UiContext| {
        let keys = [
            &mut c.key_enter,
            &mut c.key_up,
            &mut c.key_down,
            &mut c.key_left,
            &mut c.key_right,
        ];
        keys.map(std::mem::take)
    };
    let keys = if asked { own_keys(c) } else { [false; 5] };
    // an item's details lie over the list that opened them: what is under them hears nothing
    let info_keys = info_up.then(|| {
        let more = (
            std::mem::take(&mut c.pressed_codes),
            std::mem::take(&mut c.pad_scroll),
        );
        (c.pad_info, c.key_tab) = (false, false);
        // the pad's Y is Del over the menu
        (c.key_delete, c.key_backspace) = (false, false);
        c.typed_chars.clear();
        (own_keys(c), more)
    });

    // a dialog the server opens (an NPC, an invitation, death) comes before the menu, which reads raw keys
    // (the death menu leaves the keyboard to chat, so it counts here by itself)
    if !windows.hud.is_modern() || other_modal || windows.system_menu.dead {
        windows.menu.close();
    }
    // the menu covers the HUD and the windows it places
    let menu_open = windows.menu.is_open();
    // a page of the frameless HUD over the whole screen: the menu, the world map
    let full_page = menu_open || windows.hud.is_modern() && windows.world_map_window.is_open();
    if (full_page || info_up) && windows.chat_window.is_active() {
        windows.chat_window.cancel_input();
    }
    // Under every window: an open one covers the HUD
    if !windows.hud.is_modern() || full_page {
        windows.hud.hidden();
    } else if windows.hud.shows_touch(ui.ctx.pad_labels) {
        let base = windows.hud.input.touch_slots.slot(0);
        for (i, face) in windows.hud.input.touch_slots.faces.iter_mut().enumerate() {
            windows
                .hotkey_bar
                .refresh_face(base + i, ctx.character, face);
        }
    }
    let placement = (windows.hud.is_modern() && !full_page).then(|| {
        // a controller used last: its one row in place of the skill rows
        let dock_h = if windows.hotkey_bar.pad_row_shown(ui.ctx.pad_labels) {
            PAD_ROW_H
        } else {
            dock_height(ctx.character.hotkeys.visible_rows() as usize)
        };
        windows.hud.build(ui, &ctx, dock_h)
    });
    windows.chat_window.bottom_reserve = placement.map_or(0.0, |p| p.chat_reserve);
    windows.chat_window.keep_under = placement.and_then(|p| p.party);
    windows.hotkey_bar.dock = placement.map(|p| p.hotkeys);
    windows.hotkey_bar.hidden = placement.is_some_and(|p| p.hotkeys_hidden);
    windows.minimap_window.round = placement.map(|p| p.minimap);
    if placement.is_some_and(|p| p.menu_tapped) && !info_up {
        windows.menu.open();
        // the tap is the menu line's: the menu drawn this frame does not take it too
        ui.ctx.mouse_clicked = false;
    }

    let z_order = ui.get_z_order();
    ui.compute_hovered_window(&z_order);
    let first_window_call = ui.draw_calls.len();
    // the page's own text would run through the chat's
    let covered = |id: WidgetId| full_page && id == CHAT_WINDOW_ID;
    for &win_id in z_order.iter().filter(|&&id| !covered(id)) {
        dispatch_window(windows, win_id, ui, &mut ctx, &mut events);
    }
    for &(win_id, _) in REGISTRY {
        if !z_order.contains(&win_id) && !covered(win_id) {
            dispatch_window(windows, win_id, ui, &mut ctx, &mut events);
        }
    }

    let window_calls = ui.draw_calls.len() - first_window_call;
    let windows_panel_up = ui.ctx.panel_up;

    // the frameless HUD draws it with its own; it must show over kRO's windows too
    if !windows.hud.is_modern() {
        windows.hud.build_auto_fight(ui, None);
    }

    storage_moves(windows, ctx.character, &mut events);

    windows.hotkey_bar.chat_is_active = windows.chat_window.is_active();
    windows.hotkey_bar.companion_skills.clear();
    if let Some(m) = ctx.mercenary {
        windows
            .hotkey_bar
            .companion_skills
            .extend(m.skills.iter().cloned());
    }
    if let Some(h) = ctx.homunculus {
        windows
            .hotkey_bar
            .companion_skills
            .extend(h.skills.iter().cloned());
    }
    if !full_page {
        events.extend(windows.hotkey_bar.build(ui, &mut ctx));
    }

    if let Some(player) = game.world.entities.player() {
        windows.minimap_window.player_position = Some(player.movement.position());
        windows.minimap_window.player_direction = player.facing();
    }
    if let Some(coords) = &game.session.map_coords {
        windows.minimap_window.map_width = coords.gat_width();
        windows.minimap_window.map_height = coords.gat_height();
    }
    windows.minimap_window.map_name = game.session.current_map.clone();
    game.minimap_marks.prune(ui.elapsed_secs);
    if let (Some(nav), Some(map), Some(player)) = (
        &game.navigation,
        game.session.current_map.as_deref(),
        game.world.entities.player(),
    ) && nav.reached(map, player.movement.cell_position())
    {
        game.navigation = None;
    }
    windows.minimap_window.entity_markers = collect_minimap_markers(
        ctx.party,
        ctx.guild,
        ServerMarks {
            quest_markers: &game.quest_markers,
            marks: &game.minimap_marks,
            crimson_marks: &game.crimson_marks,
            boss_mark: game.boss_mark.as_ref(),
            navigation: game.navigation.as_ref(),
        },
        game.session.current_map.as_deref(),
        ctx.local_aid,
    );
    if !full_page {
        events.extend(windows.minimap_window.build(ui, &mut ctx));
    }
    // the hotbar and the minimap are drawn over the windows, but a panel (the storage, an amount) covers them
    if windows_panel_up {
        ui.draw_calls[first_window_call..].rotate_left(window_calls);
    }
    // the controller's wheel, over every window and the HUD
    windows.hud.build_wheel(ui);

    if !windows.hud.is_modern() {
        events.extend(windows.status_icon_bar.build(ui, &mut ctx));
    }

    if windows.menu.is_open() {
        windows.menu.place = windows.hud.input.place.clone();
        let mut menu_events = windows.menu.build(ui, &mut ctx);
        // one drop at a time, as the inventory's: the next waits for the server's answer
        let drops = |e: &GameEvent| matches!(e, GameEvent::RequestDropItem { .. });
        if game.combat.waiting_item_throw_ack {
            menu_events.retain(|e| !drops(e));
        } else if menu_events.iter().any(drops) {
            game.combat.waiting_item_throw_ack = true;
        }
        storage_moves(windows, ctx.character, &mut menu_events);
        events.extend(menu_events);
    }
    events.extend(windows.npc_dialog.build(ui, &mut ctx));
    events.extend(windows.npc_shop.build(ui, &mut ctx));
    events.extend(hud::papered(ui, |ui| windows.warp_list_window.build(ui)));
    events.extend(hud::papered(ui, |ui| {
        windows.item_list_selection_window.build(ui)
    }));
    events.extend(windows.select_package_window.build(ui, &ctx));
    windows.system_menu.can_resurrect = windows.system_menu.dead
        && !game.session.map_properties.enable_pk()
        && !game.session.map_properties.is_siege()
        && ctx
            .character
            .inventory
            .all_items()
            .iter()
            .any(|item| item.item_id == TOKEN_OF_SIEGFRIED && item.count > 0);
    events.extend(windows.system_menu.build(ui, &mut ctx));
    if let Some((keys, more)) = info_keys {
        let c = &mut *ui.ctx;
        [c.key_enter, c.key_up, c.key_down, c.key_left, c.key_right] = keys;
        (c.pressed_codes, c.pad_scroll) = more;
    }
    events.extend(windows.item_info_window.build(ui, &mut ctx));
    if info_up {
        own_keys(ui.ctx);
    }
    events.extend(InGameWindow::build(
        &mut windows.item_pickup_notification,
        ui,
        &mut ctx,
    ));

    if asked {
        let c = &mut *ui.ctx;
        [c.key_enter, c.key_up, c.key_down, c.key_left, c.key_right] = keys;
    }
    windows.confirm_dialog.build(ui);
    if asked {
        own_keys(ui.ctx);
    }
    if had_disconnect_dialog && windows.confirm_dialog.state.is_none() {
        game.session.pending_disconnect_exit = true;
        game.session.disconnect_dialog_shown = false;
    }

    if let Some(result) = windows.confirm_dialog.take_result()
        && let Some(event) = game.pending_confirms.dispatch(result)
    {
        events.push(event);
    }

    events.extend(hud::papered(ui, |ui| windows.context_menu.build(ui)));

    events.extend(windows.map_missing_window.build(ui));

    // not over a page or the wheel, nor in the way of a dialog
    let info = info_up || windows.item_info_window.takes_keys();
    let wheel_up = windows.hud.wheel_shows();
    let covered = full_page
        || wheel_up
        || other_modal
        || windows_panel_up
        || info
        || windows.system_menu.dead;
    let up_click = if windows.hud.is_modern() && covered {
        LevelUpClick::None
    } else {
        let at = placement.map(|p| p.up);
        windows.levelup_notification.build(ui, ctx.character, at)
    };
    match up_click {
        LevelUpClick::Base if windows.hud.is_modern() => {
            windows.menu.open_on(HotkeyAction::ToggleStatus)
        }
        LevelUpClick::Job if windows.hud.is_modern() => {
            windows.menu.open_on(HotkeyAction::ToggleSkillTree)
        }
        LevelUpClick::Base => windows.status_window.open(),
        LevelUpClick::Job => ctx.character.skills.open(),
        LevelUpClick::None => {}
    }

    if let Some(cancelled) = ui.draw_drag_icon() {
        if cancelled.source_id == HOTKEY_BAR_WINDOW_ID {
            // the bar is not drawn under the menu: a drag from it that ends there is not a drop off the bar
            if !windows.menu.is_open()
                && ctx.character.hotkeys.get_slot(cancelled.item_index)
                    != nostalre_game::hotkey::HotkeySlotContent::Empty
            {
                ctx.character.hotkeys.clear_slot(cancelled.item_index);
                events.push(GameEvent::RequestHotkeyChange {
                    index: cancelled.item_index as u16,
                    is_skill: false,
                    id: 0,
                    count: 0,
                });
            }
        } else if cancelled.source_id == REFINE_WINDOW_ID {
            // the item dragged out of the refine window goes back to the inventory
            ctx.character.refine.clear_item();
        } else if cancelled.source_id == INV_WINDOW_ID && ui.hovered_window().is_none() {
            if game.combat.waiting_item_throw_ack {
            } else if windows.equipment_window.is_visible() {
                windows
                    .chat_window
                    .add_system("Please close the Equipment window.".to_string());
            } else if let Some(item) = ctx
                .character
                .inventory
                .get_item(cancelled.item_index as u16)
            {
                if item.count > 1 {
                    let mut dialog = DropQuantityDialog::new(item.index, item.count, &item.name);
                    dialog.has_grf_textures = windows.drop_dialog_has_grf_textures;
                    if dialog.has_grf_textures {
                        dialog.set_texture_sizes(texture_size_fn);
                    }
                    windows.drop_quantity_dialog = Some(dialog);
                } else {
                    events.push(GameEvent::RequestDropItem {
                        index: item.index,
                        count: 1,
                    });
                    game.combat.waiting_item_throw_ack = true;
                }
            }
        }
    }

    if run_transient_dialog(
        &mut windows.drop_quantity_dialog,
        ui,
        &mut ctx,
        &mut events,
        |e| matches!(e, GameEvent::RequestDropItem { .. }),
    ) {
        game.combat.waiting_item_throw_ack = true;
    }

    if let Some(dialog) = &mut windows.guild_expel_dialog {
        dialog.has_grf_textures = windows.drop_dialog_has_grf_textures;
        if dialog.has_grf_textures {
            dialog.set_texture_sizes(texture_size_fn);
        }
    }
    run_transient_dialog(
        &mut windows.guild_expel_dialog,
        ui,
        &mut ctx,
        &mut events,
        |e| matches!(e, GameEvent::ConfirmedGuildExpel { .. }),
    );

    if let Some(dialog) = &mut windows.skill_talkbox_dialog {
        dialog.has_grf_textures = windows.drop_dialog_has_grf_textures;
        if dialog.has_grf_textures {
            dialog.set_texture_sizes(texture_size_fn);
        }
    }
    run_transient_dialog(
        &mut windows.skill_talkbox_dialog,
        ui,
        &mut ctx,
        &mut events,
        |e| matches!(e, GameEvent::ConfirmedSkillTalkbox { .. }),
    );

    run_transient_dialog(
        &mut windows.card_insert_dialog,
        ui,
        &mut ctx,
        &mut events,
        |e| matches!(e, GameEvent::RequestCardInsert { .. }),
    );

    drop(ctx);
    let place = placement.map(|p| p.announce);
    let held = full_page || windows.menu.is_open();
    windows.item_pickup_notification.under = update_broadcast_overlays(game, ui, held, place);

    if ui.hovered_window().is_some() {
        ui.ctx.scroll_delta = 0.0;
    }

    events
}

/// Builds a transient dialog held in `slot`, clears the slot when the dialog
/// emits its confirm event or a `DialogClosed`, and appends its events (minus
/// `DialogClosed`) to `events`. Returns whether the confirm event fired, so the
/// caller can run any follow-up side effect. A no-op when the slot is empty.
fn run_transient_dialog<D: InGameWindow>(
    slot: &mut Option<D>,
    ui: &mut UiFrame,
    ctx: &mut BuildCtx,
    events: &mut Vec<GameEvent>,
    is_confirm: impl Fn(&GameEvent) -> bool,
) -> bool {
    let Some(dialog) = slot.as_mut() else {
        return false;
    };
    let dialog_events = hud::papered(ui, |ui| InGameWindow::build(dialog, ui, ctx));
    let confirmed = dialog_events.iter().any(&is_confirm);
    if confirmed
        || dialog_events
            .iter()
            .any(|e| matches!(e, GameEvent::DialogClosed))
    {
        *slot = None;
    }
    events.extend(
        dialog_events
            .into_iter()
            .filter(|e| !matches!(e, GameEvent::DialogClosed)),
    );
    confirmed
}

const BOSS_MARK_COLOR: [f32; 3] = [1.0, 0.2, 0.2];
/// A Crimson Marker's square: kRO's minimap draws it in 0xffff0000 (0x76d3a0)
const CRIMSON_MARK_COLOR: [f32; 3] = [1.0, 0.0, 0.0];

/// An NPC's navigation guide's cell (0x08e2): ours, kRO draws its guide in a window of its own
const NAVIGATION_MARK_COLOR: [f32; 3] = [0.2, 0.9, 1.0];

/// The marks the server puts on the minimap: quest markers, its mark channel (`ZC_COMPASS` viewpoints), the units
/// a Crimson Marker marks, the Convex Mirror's MVP and an NPC's navigation guide
struct ServerMarks<'a> {
    quest_markers: &'a HashMap<u32, QuestMarker>,
    marks: &'a MinimapMarks,
    crimson_marks: &'a CrimsonMarks,
    boss_mark: Option<&'a BossMark>,
    navigation: Option<&'a Navigation>,
}

/// What the minimap marks: party members and same-map guild members, and the server's marks. NPCs and portals are
/// deliberately absent — the original never marked them.
fn collect_minimap_markers(
    party: Option<&Party>,
    guild: Option<&Guild>,
    server: ServerMarks,
    current_map: Option<&str>,
    local_aid: u32,
) -> Vec<MinimapMarker> {
    let ServerMarks {
        quest_markers,
        marks,
        crimson_marks,
        boss_mark,
        navigation,
    } = server;
    let mut markers = Vec::new();
    let current_map = current_map.map(nostalre_game::map_key);
    if let Some(party) = party {
        for member in &party.members {
            if member.aid == local_aid
                || !member.online
                || !member.has_live_position
                || current_map.as_deref() != Some(nostalre_game::map_key(&member.map).as_str())
            {
                continue;
            }
            markers.push(MinimapMarker {
                x: member.x as f32,
                y: member.y as f32,
                marker_type: MarkerType::PartyMember {
                    leader: member.leader,
                },
                name: Some(member.name.clone()),
            });
        }
    }
    if let Some(guild) = guild {
        for member in &guild.members {
            if member.aid == local_aid || !member.has_live_position {
                continue;
            }
            markers.push(MinimapMarker {
                x: member.x as f32,
                y: member.y as f32,
                marker_type: MarkerType::GuildMember,
                name: None,
            });
        }
    }
    // kRO's minimap takes the markers with a colour (0x7d03e0)
    for marker in quest_markers.values().filter(|marker| marker.color != 0) {
        markers.push(MinimapMarker {
            x: marker.x as f32,
            y: marker.y as f32,
            marker_type: MarkerType::Mark(quest_marker_color(marker.color)),
            name: None,
        });
    }
    for mark in marks.iter() {
        markers.push(MinimapMarker {
            x: mark.x as f32,
            y: mark.y as f32,
            marker_type: MarkerType::Mark(mark.rgb()),
            name: None,
        });
    }
    if let Some((x, y)) = navigation
        .zip(current_map.as_deref())
        .and_then(|(nav, map)| nav.cell_on(map))
    {
        markers.push(MinimapMarker {
            x: f32::from(x),
            y: f32::from(y),
            marker_type: MarkerType::Mark(NAVIGATION_MARK_COLOR),
            name: None,
        });
    }
    for mark in crimson_marks.iter().filter(|m| m.shown()) {
        markers.push(MinimapMarker {
            x: f32::from(mark.x),
            y: f32::from(mark.y),
            marker_type: MarkerType::Square(CRIMSON_MARK_COLOR),
            name: None,
        });
    }
    if let Some(boss) = boss_mark {
        markers.push(MinimapMarker {
            x: boss.x as f32,
            y: boss.y as f32,
            marker_type: MarkerType::Mark(BOSS_MARK_COLOR),
            name: Some(boss.name.clone()),
        });
    }
    markers
}

fn sync_party_live_state(game: &mut GameState) {
    let local_aid = game
        .session
        .login_session
        .as_ref()
        .map(|s| s.account_id)
        .unwrap_or(0);
    if let Some(party) = &mut game.party {
        for m in &mut party.members {
            if m.aid == local_aid {
                m.hp = Some(game.character.hp);
                m.max_hp = Some(game.character.max_hp);
                if let Some(p) = game.world.entities.player() {
                    (m.x, m.y) = p.movement.cell_position();
                }
            } else if let Some(e) = game
                .world
                .entities
                .get(game.world.entities.resolve_key(m.aid))
            {
                if let (Some(hp), Some(max_hp)) = (e.hp, e.max_hp) {
                    m.hp = Some(hp);
                    m.max_hp = Some(max_hp);
                }
                (m.x, m.y) = e.movement.cell_position();
                // On-screen beats waiting for the next position packet; a member
                // who is on our map but out of view keeps the packet's answer.
                m.has_live_position = true;
            }
        }
    }
}

/// Storage moves the windows asked for, as the storage window starts them (asking how many of a stack)
fn storage_moves(windows: &mut Windows, character: &mut Character, events: &mut Vec<GameEvent>) {
    let moves: Vec<(bool, u16)> = events
        .iter()
        .filter_map(|e| match e {
            GameEvent::RequestDepositItem { index } => Some((true, *index)),
            GameEvent::RequestWithdrawItem { index } => Some((false, *index)),
            _ => None,
        })
        .collect();
    if moves.is_empty() {
        return;
    }
    events.retain(|e| {
        !matches!(
            e,
            GameEvent::RequestDepositItem { .. } | GameEvent::RequestWithdrawItem { .. }
        )
    });
    for (deposit, index) in moves {
        let started = if deposit {
            windows.storage_window.begin_deposit_body(character, index)
        } else {
            windows.storage_window.begin_withdraw(character, index)
        };
        events.extend(started);
    }
}

/// The server's announcements and the map's title, over everything but the menu: `held` until it closes, they lose
/// none of their time. In the frameless HUD they have `place`; returns the y under them there
fn update_broadcast_overlays(
    game: &mut GameState,
    ui: &mut UiFrame,
    held: bool,
    place: Option<AnnouncePlace>,
) -> Option<f32> {
    let now = ui.elapsed_secs;
    let dt = game
        .broadcast
        .broadcast_last_elapsed
        .map_or(0.0, |last| (now - last).clamp(0.0, 0.1));
    game.broadcast.broadcast_last_elapsed = Some(now);
    if held {
        return None;
    }

    game.broadcast.poptip.tick(dt);
    game.broadcast.notice.tick(dt);
    if let Some(place) = place {
        let under = announce(game, ui, place, dt);
        update_map_title(game, ui, dt);
        return under;
    }
    draw_broadcast_poptip(game, ui);
    draw_notice_window(game, ui);
    update_map_title(game, ui, dt);
    update_broadcast_banner(game, ui, dt);
    None
}

/// The announcements in the frameless HUD's place for them; returns the y under them, when there are any
fn announce(
    game: &mut GameState,
    ui: &mut UiFrame,
    mut place: AnnouncePlace,
    dt: f32,
) -> Option<f32> {
    use nostalre_game::banner::HALF_WIDTH_MAX;
    let top = place.top;
    if let Some((text, color)) = game.broadcast.notice.current() {
        place.say(ui, text, color, 1.0);
    }
    let banner = &mut game.broadcast.banner;
    banner.tick(dt);
    if let Some(render) = banner.render() {
        let full = 2.0 * HALF_WIDTH_MAX;
        let bar = (full, 2.0 * render.half_width / full);
        let shorter = place.run(ui, render.text, bar, render.text_offset_x);
        if banner.current_scrolled_off(ui.atlas.measure_text(render.text) - shorter) {
            banner.advance();
        }
    }
    for (text, alpha) in game.broadcast.poptip.iter() {
        place.say(ui, text, hud::style::TEXT, alpha);
    }
    (place.top > top).then_some(place.top)
}

/// The map's title on entering it, laid out as kRO's 0x9285e0/0x929ab0 lay it: the banner (every
/// `display_mapname` image is 500 by 190) scaled to a fifth of the screen's height, centred, its top at 0.12 of
/// the height; the subtitle 16 and the main title 44 of the banner's pixels high, centred, their tops at 72 and 95;
/// white, the whole faded as the banner fades
fn update_map_title(game: &mut GameState, ui: &mut UiFrame, dt: f32) {
    const BANNER: (f32, f32) = (500.0, 190.0);
    const SUB: (f32, f32) = (16.0, 72.0);
    const MAIN: (f32, f32) = (44.0, 95.0);
    let Some(banner) = &mut game.session.map_title else {
        return;
    };
    if !banner.tick(dt) {
        game.session.map_title = None;
        return;
    }
    let (screen_w, screen_h) = (ui.ctx.screen_width, ui.ctx.screen_height);
    let height = screen_h * 0.2;
    let scale = height / BANNER.1;
    let width = BANNER.0 * scale;
    let top = screen_h * 0.12;
    let alpha = banner.alpha();
    let (v, i) = nostalre_ui::draw::quad_vertices(
        (screen_w - width) / 2.0,
        top,
        width,
        height,
        [1.0, 1.0, 1.0, alpha],
    );
    ui.draw_calls.push(nostalre_ui::draw::DrawCall {
        vertices: v.into(),
        indices: i.into(),
        texture: nostalre_ui::draw::TextureRef::Named(banner.title.background.clone().into()),
    });
    for (text, (size, y)) in [
        (&banner.title.sub_title, SUB),
        (&banner.title.main_title, MAIN),
    ] {
        let text_scale = size * scale / ui.atlas.line_height;
        let text_w = ui.atlas.measure_text(text) * text_scale;
        let baseline = top + y * scale + ui.atlas.ascent * text_scale;
        let (v, i) = nostalre_ui::draw::text_vertices_scaled(
            text,
            (screen_w - text_w) / 2.0,
            baseline,
            [1.0, 1.0, 1.0, alpha],
            ui.atlas,
            text_scale,
        );
        if !v.is_empty() {
            ui.draw_calls.push(nostalre_ui::draw::DrawCall {
                vertices: v.into(),
                indices: i.into(),
                texture: nostalre_ui::draw::TextureRef::FontAtlas,
            });
        }
    }
}

/// kRO's notice window as the 2025 rig shows it (2026-10-19): centred, its top 51 pixels down (0x7b7ef0 moves it
/// to y 0x33), a dark see-through box with a grey border, the line in its colour
fn draw_notice_window(game: &GameState, ui: &mut UiFrame) {
    const TOP: f32 = 51.0;
    const PAD_X: f32 = 8.0;
    const PAD_Y: f32 = 3.0;
    const FILL: [f32; 4] = [0.0, 0.0, 0.0, 0.5];
    const BORDER: [f32; 4] = [90.0 / 255.0, 90.0 / 255.0, 90.0 / 255.0, 1.0];
    let Some((text, color)) = game.broadcast.notice.current() else {
        return;
    };
    let width = ui.atlas.measure_text(text) + PAD_X * 2.0;
    let height = ui.atlas.line_height + PAD_Y * 2.0;
    let x = ui.ctx.screen_width * 0.5 - width * 0.5;
    let quads = [
        (x, TOP, width, height, FILL),
        (x, TOP, width, 1.0, BORDER),
        (x, TOP + height - 1.0, width, 1.0, BORDER),
        (x, TOP, 1.0, height, BORDER),
        (x + width - 1.0, TOP, 1.0, height, BORDER),
    ];
    for (qx, qy, qw, qh, qc) in quads {
        let (v, i) = nostalre_ui::draw::quad_vertices(qx, qy, qw, qh, qc);
        ui.draw_calls.push(nostalre_ui::draw::DrawCall {
            vertices: v.into(),
            indices: i.into(),
            texture: nostalre_ui::draw::TextureRef::White,
        });
    }
    ui.text(x + PAD_X, TOP + PAD_Y + ui.atlas.ascent, text, color);
}

fn draw_broadcast_poptip(game: &mut GameState, ui: &mut UiFrame) {
    const BASE_Y: f32 = 90.0;
    if game.broadcast.poptip.is_empty() {
        return;
    }
    let center_x = ui.ctx.screen_width * 0.5;
    let line_h = ui.atlas.line_height + 4.0;
    const PAD: f32 = 4.0;
    for (index, (text, alpha)) in game.broadcast.poptip.iter().enumerate() {
        let width = ui.atlas.measure_text(text);
        let x = center_x - width * 0.5;
        let y = BASE_Y - index as f32 * line_h;

        let box_w = width + PAD * 2.0;
        let box_h = ui.atlas.line_height + PAD * 2.0;
        let box_x = x - PAD;
        let box_y = y - ui.atlas.line_height * 0.5 - PAD;
        let (bg_v, bg_i) = nostalre_ui::draw::quad_vertices(
            box_x,
            box_y,
            box_w,
            box_h,
            [0.0, 0.0, 0.0, 0.8 * alpha],
        );
        ui.draw_calls.push(nostalre_ui::draw::DrawCall {
            vertices: bg_v.into(),
            indices: bg_i.into(),
            texture: nostalre_ui::draw::TextureRef::White,
        });

        ui.text(x, y, text, [1.0, 1.0, 1.0, alpha]);
    }
}

fn update_broadcast_banner(game: &mut GameState, ui: &mut UiFrame, dt: f32) {
    const BAR_Y: f32 = 40.0;
    const BAR_H: f32 = 24.0;
    const BG_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 0.7];
    const TEXT_COLOR: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

    if !game.broadcast.banner.visible() {
        return;
    }
    game.broadcast.banner.tick(dt);

    let Some(render) = game.broadcast.banner.render() else {
        return;
    };
    let text_width = ui.atlas.measure_text(render.text);
    if game.broadcast.banner.current_scrolled_off(text_width) {
        game.broadcast.banner.advance();
        return;
    }

    let center_x = ui.ctx.screen_width * 0.5;
    let bar_left = center_x - render.half_width;
    let bar_right = center_x + render.half_width;

    let (bg_v, bg_i) =
        nostalre_ui::draw::quad_vertices(bar_left, BAR_Y, render.half_width * 2.0, BAR_H, BG_COLOR);
    ui.draw_calls.push(nostalre_ui::draw::DrawCall {
        vertices: bg_v.into(),
        indices: bg_i.into(),
        texture: nostalre_ui::draw::TextureRef::White,
    });

    let text_x = bar_left + render.text_offset_x;
    let baseline_y = BAR_Y + (BAR_H + ui.atlas.ascent) * 0.5;
    let (tv, ti) = nostalre_ui::draw::text_vertices_clipped(
        render.text,
        text_x,
        baseline_y,
        TEXT_COLOR,
        ui.atlas,
        bar_left,
        bar_right,
    );
    if !tv.is_empty() {
        ui.draw_calls.push(nostalre_ui::draw::DrawCall {
            vertices: tv.into(),
            indices: ti.into(),
            texture: nostalre_ui::draw::TextureRef::FontAtlas,
        });
    }
}

/// An entity's cast for a HUD bar, none for the skills whose overhead bar is hidden too
fn cast_of(game: &GameState, entity: &Entity) -> Option<CastInfo> {
    entity.cast_progress()?;
    let skill = entity.active_skill?;
    if casting_skill(skill).hide_cast_bar {
        return None;
    }
    Some(CastInfo {
        name: game.data_table.skill_name_for(skill).to_string(),
        remaining: entity.cast_remaining,
        total: entity.cast_total_duration,
    })
}

fn player_cast(game: &GameState) -> Option<CastInfo> {
    cast_of(game, game.world.entities.player()?)
}

/// HP as the server last told it: 0x0977's numbers, else what the name packet carried
fn unit_hp(entity: &Entity) -> Option<f32> {
    entity.hp_percentage().or_else(|| {
        let info = entity.mob_info.as_ref()?;
        match (info.hp, info.max_hp, info.hp_percent) {
            (Some(hp), Some(max), _) if max > 0 => Some(hp as f32 / max as f32),
            (_, _, Some(percent)) => Some(f32::from(percent) / 100.0),
            _ => None,
        }
    })
}

fn unit_of(entity: &Entity) -> Unit {
    Unit {
        name: entity.name.clone().unwrap_or_default(),
        hp: unit_hp(entity),
    }
}

/// Alive: a dead unit lingers while it fades out, keeping its last target, and its HP reaches 0
/// before the vanish that kills it does
fn is_alive(entity: &Entity) -> bool {
    !entity.pending_death
        && entity.state() != EntityState::Dead
        && !entity.is_fading()
        && entity.hp != Some(0)
}

/// The player as a target's target: HP from the character, which the server keeps current
fn player_unit(game: &GameState) -> Unit {
    let c = &game.character;
    Unit {
        name: c.name.clone(),
        hp: (c.max_hp > 0).then(|| c.hp as f32 / c.max_hp as f32),
    }
}

fn is_combatant(entity: &Entity) -> bool {
    is_alive(entity)
        && matches!(
            entity.category(),
            EntityCategory::Monster | EntityCategory::Player
        )
}

/// What the controller locked, else what is being attacked, else the last enemy attacked while it is still in sight
/// (`docs/nostalre-hud.md`, "The target")
fn hud_target_entity(game: &GameState) -> Option<&Entity> {
    let entities = &game.world.entities;
    [
        game.combat.locked_target,
        game.combat.attack_target_id,
        game.combat.last_attacked_enemy,
    ]
    .into_iter()
    .flatten()
    .filter_map(|id| entities.get(id))
    .find(|e| is_combatant(e))
}

/// Whom a unit acts on: its target, or what it casts at
fn aims_at(entity: &Entity) -> Option<u32> {
    entity.target_gid.or(entity.cast_target_gid)
}

/// Whose names the target's bar would show but the server has not been asked for: it tells one only when asked, which
/// the cursor does for what it is over, and a controller's lock is over nothing
pub(crate) fn names_to_ask(game: &GameState) -> Vec<u32> {
    let entities = &game.world.entities;
    let target = hud_target_entity(game);
    let aim = target.and_then(aims_at).and_then(|gid| entities.get(gid));
    target
        .into_iter()
        .chain(aim)
        .filter(|e| e.name.as_deref().is_none_or(str::is_empty) && !e.name_requested)
        .map(|e| e.id)
        .collect()
}

fn hud_target(game: &GameState) -> Option<TargetInfo> {
    let entities = &game.world.entities;
    let entity = hud_target_entity(game)?;
    let level = entity
        .mob_info
        .as_ref()
        .and_then(|m| m.level)
        .or_else(|| u16::try_from(entity.base_level).ok().filter(|&l| l > 0));
    let player_id = entities.player().map(|p| p.id);
    let aim = aims_at(entity).and_then(|gid| {
        if Some(gid) == player_id {
            Some(player_unit(game))
        } else {
            entities.get(gid).map(unit_of)
        }
    });
    Some(TargetInfo {
        id: entity.id,
        unit: unit_of(entity),
        level,
        boss: entity.is_boss,
        cast: cast_of(game, entity),
        target: aim,
    })
}

fn place(game: &GameState) -> Option<Place> {
    let map = game.session.current_map.clone()?;
    let (x, y) = game.world.entities.player()?.movement.cell_position();
    Some(Place { map, x, y })
}

/// Monsters whose last attack went at the player
fn attackers(game: &GameState) -> Vec<Unit> {
    let entities = &game.world.entities;
    let Some(player) = entities.player() else {
        return Vec::new();
    };
    entities
        .iter()
        .filter(|e| {
            e.category() == EntityCategory::Monster
                && is_alive(e)
                && e.target_gid == Some(player.id)
        })
        .map(unit_of)
        .collect()
}

fn dispatch_window(
    windows: &mut Windows,
    win_id: WidgetId,
    ui: &mut UiFrame,
    ctx: &mut BuildCtx,
    events: &mut Vec<GameEvent>,
) {
    let Some((_, dispatch)) = REGISTRY.iter().find(|(id, _)| *id == win_id) else {
        return;
    };
    // The frameless HUD shows what basic info holds
    if win_id == BASIC_INFO_WINDOW_ID && windows.hud.is_modern() {
        return;
    }
    let mut build = |ui: &mut UiFrame| match dispatch {
        Dispatch::Trait(acc) => acc(windows).build(ui, ctx),
        Dispatch::VendingAvailable => windows.vending_setup_window.build_available(ui, ctx),
    };
    // these two have the frameless HUD's own look, not kRO's white
    events.extend(if [CHAT_WINDOW_ID, WORLD_MAP_WINDOW_ID].contains(&win_id) {
        build(ui)
    } else {
        hud::papered(ui, build)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostalre_game::minimap_mark::MarkAction;
    use nostalre_game::navigation::{NavServices, NavTarget};
    use nostalre_game::party::PartyMember;
    use nostalre_ui::context::UiContext;
    use nostalre_ui::state::StateCache;
    use nostalre_ui::test_support::test_frame;

    /// One frame of the game's UI, and whether something in it is drawn in `color`
    fn frame(
        game: &mut GameState,
        windows: &mut Windows,
        state: &mut StateCache,
        color: [f32; 4],
        keys: impl FnOnce(&mut UiContext),
    ) -> (Vec<GameEvent>, bool) {
        let mut ctx = UiContext::new(853.0, 640.0);
        ctx.pad_labels = true;
        keys(&mut ctx);
        let mut ui = test_frame(&mut ctx, state);
        let events = build_in_game_ui(game, windows, &mut ui, &|_| None, &[]);
        let shown = ui
            .draw_calls
            .iter()
            .any(|call| call.vertices.iter().any(|v| v.color == color));
        (events, shown)
    }

    /// The "up" buttons, whose clicks lead to the points a level gave, stay off the menu's pages, go with the last
    /// point and cover no words of the HUD
    #[test]
    fn the_up_buttons_show_in_the_field_while_there_are_points() {
        use nostalre_resources::ui::basic::LV_UP_OFF;
        use nostalre_ui::draw::TextureRef;
        let (mut game, mut windows, mut state) =
            (GameState::new(), Windows::new(), StateCache::new());
        windows.levelup_notification.notify_base_level_up();
        windows.levelup_notification.notify_job_level_up();
        let mut shown = |game: &mut GameState, windows: &mut Windows| {
            let mut ctx = UiContext::new(853.0, 640.0);
            ctx.pad_labels = true;
            let mut ui = test_frame(&mut ctx, &mut state);
            build_in_game_ui(game, windows, &mut ui, &|_| None, &[]);
            let up = |t: &TextureRef| matches!(t, TextureRef::Named(n) if &**n == LV_UP_OFF);
            ui.draw_calls.iter().filter(|c| up(&c.texture)).count()
        };
        assert_eq!(shown(&mut game, &mut windows), 0);
        game.character.skill_point = 1;
        assert_eq!(shown(&mut game, &mut windows), 1);
        game.character.status_point = 1;
        assert_eq!(shown(&mut game, &mut windows), 2);
        windows.menu.open();
        assert_eq!(shown(&mut game, &mut windows), 0);
        windows.menu.close();
        assert_eq!(shown(&mut game, &mut windows), 2);
    }

    /// The wheel lies over all of the HUD: its labels reach down to the skill rows, and to the "up" buttons
    #[test]
    fn nothing_of_the_hud_is_drawn_over_the_wheel() {
        use nostalre_resources::ui::basic::LV_UP_OFF;
        use nostalre_ui::draw::TextureRef;
        use nostalre_ui_component::hud::WheelView;
        let (mut game, mut windows, mut state) =
            (GameState::new(), Windows::new(), StateCache::new());
        let mut calls = |game: &mut GameState, windows: &mut Windows, now_ms: u64| {
            let mut ctx = UiContext::new(853.0, 640.0);
            ctx.now_ms = now_ms;
            ctx.pad_labels = true;
            let mut ui = test_frame(&mut ctx, &mut state);
            build_in_game_ui(game, windows, &mut ui, &|_| None, &[]);
            let veil = ui.draw_calls.iter().position(|c| {
                let mut at = c.vertices.iter().map(|v| v.position);
                matches!(c.texture, TextureRef::White) && at.any(|p| p == [853.0, 640.0])
            });
            let up = |t: &TextureRef| matches!(t, TextureRef::Named(n) if &**n == LV_UP_OFF);
            let button = ui.draw_calls.iter().any(|c| up(&c.texture));
            (ui.draw_calls.len(), veil, button)
        };
        calls(&mut game, &mut windows, 0);
        let (hud, veil, _) = calls(&mut game, &mut windows, 0);
        assert_eq!(veil, None);
        game.character.skill_point = 1;
        windows.levelup_notification.notify_job_level_up();
        windows.hud.input.wheel = Some(WheelView {
            entries: Default::default(),
            picked: None,
            stick: (0.0, 0.0),
            release: "Select",
        });
        let mut wheel_and_button = |windows: &mut Windows, now_ms| {
            let (_, veil, button) = calls(&mut game, windows, now_ms);
            (veil, button)
        };
        assert_eq!(wheel_and_button(&mut windows, 1000), (Some(hud), false));
        // let go: it fades away, and is over everything until it has
        windows.hud.input.wheel = None;
        assert_eq!(wheel_and_button(&mut windows, 2000), (Some(hud), false));
        assert_eq!(wheel_and_button(&mut windows, 2050), (Some(hud), false));
        assert_eq!(wheel_and_button(&mut windows, 3000), (None, true));
    }

    /// The world map is a page over the whole screen: nothing of the HUD, nor the chat, is drawn on it
    #[test]
    fn the_world_map_covers_the_hud_and_the_chat() {
        use nostalre_ui_component::game::chat_window::ChatChannel;
        let (mut game, mut windows, mut state) =
            (GameState::new(), Windows::new(), StateCache::new());
        windows
            .chat_window
            .add_message("Welcome".into(), INK, ChatChannel::System);
        let mut hud_up = |windows: &mut Windows| {
            let chat = frame(&mut game, windows, &mut state, INK, |_| {}).1;
            (
                chat,
                windows.hotkey_bar.dock.is_some(),
                windows.minimap_window.round.is_some(),
            )
        };
        assert_eq!(hud_up(&mut windows), (true, true, true));
        windows.world_map_window.open();
        assert_eq!(hud_up(&mut windows), (false, false, false));
        windows.menu.open();
        hud_up(&mut windows);
        assert!(
            !windows.world_map_window.is_open(),
            "the menu takes its place"
        );
        windows.menu.close();
        assert_eq!(hud_up(&mut windows), (true, true, true));
    }

    /// Of nothing else on screen
    const INK: [f32; 4] = [0.11, 0.22, 0.33, 1.0];

    #[test]
    fn an_announcement_waits_for_the_menu_to_close() {
        let (mut game, mut windows, mut state) =
            (GameState::new(), Windows::new(), StateCache::new());
        game.broadcast
            .notice
            .show("[Tip] Leave this area".into(), INK);
        let mut shown =
            |windows: &mut Windows| frame(&mut game, windows, &mut state, INK, |_| {}).1;
        assert!(shown(&mut windows));
        windows.menu.open();
        assert!(!shown(&mut windows));
        windows.menu.close();
        assert!(shown(&mut windows));
    }

    /// A long announcement ran over the party and the minimap; kRO's layout keeps kRO's box
    #[test]
    fn an_announcement_stands_between_the_party_and_the_minimap() {
        use nostalre_game::display::HudLayout;
        let tip = "[Tip] You can move to the next save point with the Kafra Employee's teleport service, \
                   and come back the same way for a small fee.";
        let mut ink = |layout: HudLayout| {
            let (mut game, mut windows, mut state) =
                (GameState::new(), Windows::new(), StateCache::new());
            windows.hud.layout = layout;
            game.broadcast.notice.show(tip.into(), INK);
            let mut ctx = UiContext::new(853.0, 640.0);
            ctx.pad_labels = true;
            let mut ui = test_frame(&mut ctx, &mut state);
            build_in_game_ui(&mut game, &mut windows, &mut ui, &|_| None, &[]);
            let xs = ui
                .draw_calls
                .iter()
                .flat_map(|c| c.vertices.iter())
                .filter(|v| v.color == INK)
                .map(|v| v.position[0]);
            let ends = xs.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
            (ends, windows.minimap_window.round)
        };
        let ((left, right), minimap) = ink(HudLayout::Modern);
        assert!(left >= 286.0, "the party ends there: {left}");
        assert!(right <= minimap.unwrap().x, "{right}");
        let ((left, right), _) = ink(HudLayout::Classic);
        assert!(right - left > 400.0, "one line: {left} to {right}");
    }

    const DETAILS_CLOSE: WidgetId = WidgetId(1001);
    const DETAILS_CARD: WidgetId = WidgetId(1005);

    /// The game's UI in the Dwarven Forge look, with a weapon's details to open over it
    struct Details {
        game: GameState,
        windows: Windows,
        state: StateCache,
        ctx: UiContext,
    }

    impl Details {
        fn new() -> Self {
            use nostalre_ui::layout_check::forge_at;
            let mut ctx = UiContext::new(853.0, 640.0);
            ctx.pad_labels = true;
            ctx.theme = Some(forge_at(1.5));
            Self {
                game: GameState::new(),
                windows: Windows::new(),
                state: StateCache::new(),
                ctx,
            }
        }

        fn frame(&mut self) -> (Vec<GameEvent>, nostalre_ui::layout_check::Shot) {
            use nostalre_ui::layout_check::{Shot, atlas_at};
            let atlas = atlas_at(1.5);
            let mut ui = nostalre_ui::test_support::frame_at(&mut self.ctx, &mut self.state, atlas);
            let (game, windows) = (&mut self.game, &mut self.windows);
            let events = build_in_game_ui(game, windows, &mut ui, &|_| None, &[]);
            (events, Shot::take(ui, atlas))
        }

        fn press(&mut self, key: impl FnOnce(&mut UiContext)) -> Vec<GameEvent> {
            key(&mut self.ctx);
            let events = self.frame().0;
            let c = &mut self.ctx;
            (c.key_escape, c.key_enter, c.key_up) = (false, false, false);
            (c.key_delete, c.mouse_clicked) = (false, false);
            c.typed_chars.clear();
            events
        }

        fn tap(&mut self, x: f32, y: f32) -> Vec<GameEvent> {
            (self.ctx.mouse_x, self.ctx.mouse_y) = (x, y);
            self.frame();
            self.press(|c| c.mouse_clicked = true)
        }

        fn tap_on(&mut self, id: WidgetId) -> Vec<GameEvent> {
            let r = self.frame().1.widget(id).expect("the widget");
            self.tap(r.x + r.w / 2.0, r.y + r.h / 2.0)
        }

        /// The details of a weapon with a card in it come up
        fn open(&mut self) {
            use nostalre_game::item::{Item, ItemType};
            let item = Item {
                grade: 0,
                options: Default::default(),
                index: 1,
                item_id: 1201,
                item_type: ItemType::Weapon,
                count: 1,
                is_identified: true,
                is_damaged: false,
                refining_level: 0,
                slot: [4001, 0, 0, 0],
                location: 0,
                wear_state: 0,
                name: "Blade".into(),
                resource_name: None,
            };
            let data = &self.game.data_table;
            let info = &mut self.windows.item_info_window;
            info.show(&item, data, &Default::default(), false);
            self.frame();
            self.frame();
            assert!(self.up());
        }

        fn up(&self) -> bool {
            self.windows.item_info_window.takes_keys()
        }
    }

    /// An item's details lie over the talk or the menu that opened them: A and B are the details'
    #[test]
    fn an_items_details_take_the_keys_from_what_is_under_them() {
        let mut s = Details::new();
        s.windows.npc_dialog.dialog.open_text(1, "Hello");
        s.windows.npc_dialog.dialog.next_button = true;
        s.open();
        let events = s.press(|c| c.key_enter = true);
        let card = |e: &GameEvent| matches!(e, GameEvent::ShowCardInfo { item_id: 4001 });
        assert!(events.len() == 1 && events.iter().all(card), "{events:?}");
        s.press(|c| c.key_escape = true);
        assert!(!s.up());
        assert!(!s.press(|c| c.key_enter = true).is_empty());

        s.windows.npc_dialog = nostalre_ui_component::game::npc_dialog::NpcDialog::new();
        s.windows.menu.open();
        s.open();
        s.press(|c| c.key_escape = true);
        assert!(!s.up() && s.windows.menu.is_open());
        s.press(|c| c.key_escape = true);
        assert!(!s.windows.menu.is_open());
    }

    /// The pad's Y is Del over the menu: it took off the gear on the page behind the details
    #[test]
    fn nothing_is_removed_on_a_page_under_an_items_details() {
        let mut s = Details::new();
        s.game.character.cart_design = Some(1);
        s.windows.menu.open_on(HotkeyAction::ToggleEquipment);
        s.frame();
        s.press(|c| c.key_up = true);
        s.open();
        assert!(s.press(|c| c.key_delete = true).is_empty());
        s.press(|c| c.key_escape = true);
        let events = s.press(|c| c.key_delete = true);
        assert!(matches!(events[..], [GameEvent::RequestRemoveOption]));
    }

    /// Beside the window it is still the window's: the character does not walk there
    #[test]
    fn a_tap_beside_an_items_details_is_not_the_worlds() {
        let mut s = Details::new();
        s.windows.menu.open();
        s.open();
        (s.ctx.mouse_x, s.ctx.mouse_y) = (4.0, 320.0);
        let atlas = nostalre_ui::layout_check::atlas_at(1.5);
        let mut ui = nostalre_ui::test_support::frame_at(&mut s.ctx, &mut s.state, atlas);
        build_in_game_ui(&mut s.game, &mut s.windows, &mut ui, &|_| None, &[]);
        assert!(ui.any_hovered);
    }

    /// The death menu and the menu claim the whole screen, in front of what was there when they first come
    #[test]
    fn an_items_details_answer_a_tap_whatever_opened_after_them() {
        let mut s = Details::new();
        s.open();
        s.windows.system_menu.open_dead();
        s.frame();
        s.tap_on(DETAILS_CLOSE);
        assert!(!s.up());

        // drawn plain first, then in the look
        let mut s = Details::new();
        let theme = s.ctx.theme.take();
        s.windows
            .item_info_window
            .show_card(4001, &Default::default());
        s.frame();
        s.windows.item_info_window.close_all();
        s.ctx.theme = theme;
        s.windows.menu.open();
        s.frame();
        s.open();
        let events = s.tap_on(DETAILS_CARD);
        assert!(matches!(events[..], [GameEvent::ShowCardInfo { .. }]));
    }

    #[test]
    fn the_huds_menu_line_waits_under_an_items_details() {
        const MENU_LINE: WidgetId = WidgetId(7000);
        let mut s = Details::new();
        let line = s.frame().1.widget(MENU_LINE).unwrap();
        s.open();
        s.tap(line.x + line.w - 2.0, line.y + line.h / 2.0);
        assert!(s.up() && !s.windows.menu.is_open());
    }

    #[test]
    fn the_level_up_buttons_are_not_drawn_on_an_items_details() {
        use nostalre_resources::ui::basic::LV_UP_OFF;
        use nostalre_ui::draw::TextureRef;
        let mut s = Details::new();
        s.windows.levelup_notification.notify_base_level_up();
        s.game.character.status_point = 1;
        s.open();
        let atlas = nostalre_ui::layout_check::atlas_at(1.5);
        let mut ui = nostalre_ui::test_support::frame_at(&mut s.ctx, &mut s.state, atlas);
        build_in_game_ui(&mut s.game, &mut s.windows, &mut ui, &|_| None, &[]);
        let up = |t: &TextureRef| matches!(t, TextureRef::Named(n) if &**n == LV_UP_OFF);
        assert!(!ui.draw_calls.iter().any(|c| up(&c.texture)));
    }

    /// Enter and B went to a line of chat still open behind them
    #[test]
    fn an_items_details_close_the_chat_line() {
        let mut s = Details::new();
        s.windows.chat_window.open();
        s.open();
        assert!(!s.windows.chat_window.is_active());
        s.press(|c| c.key_escape = true);
        assert!(!s.up());
    }

    /// The storage's page has the bag beside it: kRO's inventory window does not peek out behind it
    #[test]
    fn the_frameless_storage_has_no_inventory_window_behind_it() {
        use nostalre_game::display::HudLayout;
        use nostalre_ui_component::game::inventory_window::INV_WINDOW_ID;
        for (layout, shown) in [(HudLayout::Modern, false), (HudLayout::Classic, true)] {
            let (mut game, mut windows, mut state) =
                (GameState::new(), Windows::new(), StateCache::new());
            windows.hud.layout = layout;
            game.character.open_storage(1, 600);
            let mut ctx = UiContext::new(853.0, 640.0);
            let mut ui = test_frame(&mut ctx, &mut state);
            build_in_game_ui(&mut game, &mut windows, &mut ui, &|_| None, &[]);
            assert_eq!(ui.get_z_order().contains(&INV_WINDOW_ID), shown);
        }
    }

    #[test]
    fn the_chat_is_not_drawn_under_the_menu() {
        use nostalre_ui_component::game::chat_window::ChatChannel;
        let (mut game, mut windows, mut state) =
            (GameState::new(), Windows::new(), StateCache::new());
        windows
            .chat_window
            .add_message("Welcome".into(), INK, ChatChannel::System);
        let mut shown =
            |windows: &mut Windows| frame(&mut game, windows, &mut state, INK, |_| {}).1;
        assert!(shown(&mut windows));
        windows.menu.open();
        assert!(!shown(&mut windows));
        windows.menu.close();
        assert!(shown(&mut windows));
    }

    /// kRO's own windows start in the corner: a controller's A, with no cursor yet, must not take hold of them
    #[test]
    fn no_window_is_pointed_at_before_the_cursor_moved() {
        use nostalre_game::display::HudLayout;
        let (mut game, mut windows, mut state) =
            (GameState::new(), Windows::new(), StateCache::new());
        windows.hud.layout = HudLayout::Classic;
        let mut ctx = UiContext::new(853.0, 640.0);
        // windows are pointed at where they were the frame before
        for _ in 0..2 {
            let mut ui = test_frame(&mut ctx, &mut state);
            build_in_game_ui(&mut game, &mut windows, &mut ui, &|_| None, &[]);
            assert_eq!(ui.hovered_window(), None);
        }
        (ctx.mouse_x, ctx.mouse_y) = (0.0, 0.0);
        let mut ui = test_frame(&mut ctx, &mut state);
        build_in_game_ui(&mut game, &mut windows, &mut ui, &|_| None, &[]);
        assert_eq!(ui.hovered_window(), Some(BASIC_INFO_WINDOW_ID));
    }

    /// An invitation comes while the player lies dead, or an NPC talks: A answers the invitation, not what is under it
    #[test]
    fn a_confirmation_takes_enter_alone() {
        let press = |game: &mut GameState, windows: &mut Windows, state: &mut StateCache| {
            frame(game, windows, state, INK, |ctx| ctx.key_enter = true).0
        };
        let dead: fn(&mut Windows) = |w| w.system_menu.open_dead();
        let talking: fn(&mut Windows) = |w| {
            w.npc_dialog.dialog.open_text(1, "Hello");
            w.npc_dialog.dialog.next_button = true;
        };
        for under in [dead, talking] {
            let (mut game, mut windows, mut state) =
                (GameState::new(), Windows::new(), StateCache::new());
            under(&mut windows);
            windows.confirm_dialog.show_confirm("Accept party invite?");
            assert!(press(&mut game, &mut windows, &mut state).is_empty());
            assert!(windows.confirm_dialog.state.is_none(), "answered");
            // the next press is for what was under it
            assert!(!press(&mut game, &mut windows, &mut state).is_empty());
        }
    }

    /// A priest offers to resurrect the player lying dead: the answer is given over the death menu, which stays
    #[test]
    fn a_resurrection_is_answered_over_the_death_menu() {
        use nostalre_ui_component::game::confirm_dialog::ConfirmResult;
        for (refuse, answer) in [(false, ConfirmResult::Ok), (true, ConfirmResult::Cancel)] {
            let (mut game, mut windows, mut state) =
                (GameState::new(), Windows::new(), StateCache::new());
            let given = std::rc::Rc::new(std::cell::Cell::new(None));
            let result = given.clone();
            windows.system_menu.open_dead();
            windows
                .confirm_dialog
                .show("Accept resurrection?", true, move |r| result.set(Some(r)));
            let mut press =
                |keys: fn(&mut UiContext)| frame(&mut game, &mut windows, &mut state, INK, keys).0;
            if refuse {
                press(|ctx| ctx.key_right = true);
            }
            assert!(press(|ctx| ctx.key_enter = true).is_empty());
            assert_eq!(given.get(), Some(answer));
            assert!(windows.system_menu.death_menu_shown());
        }
    }

    /// The offer comes while the player is asked whether to leave the game: one OK does not do both
    #[test]
    fn an_offer_takes_the_place_of_the_death_menus_own_question() {
        let (mut game, mut windows, mut state) =
            (GameState::new(), Windows::new(), StateCache::new());
        windows.world_map_window.open();
        windows.system_menu.open_dead();
        let mut press = |windows: &mut Windows, keys: fn(&mut UiContext)| {
            frame(&mut game, windows, &mut state, INK, keys).0
        };
        for _ in 0..3 {
            press(&mut windows, |ctx| ctx.key_down = true);
        }
        assert!(
            !windows.world_map_window.is_open(),
            "it would keep the chat shut"
        );
        press(&mut windows, |ctx| ctx.key_enter = true);
        assert!(!windows.system_menu.death_menu_shown(), "asks");
        windows.confirm_dialog.show_confirm("Accept resurrection?");
        press(&mut windows, |_| {});
        assert!(windows.system_menu.death_menu_shown() && windows.confirm_dialog.asks());
    }

    #[test]
    fn a_locked_players_name_is_asked_for_once() {
        use nostalre_game::entity::EntityType;
        let mut game = GameState::new();
        let player = |id| {
            Entity::new(
                id,
                EntityType::Player,
                8,
                1,
                1,
                0,
                0,
                0,
                0,
                0,
                100,
                100,
                100,
                0,
                150,
            )
        };
        game.world.entities.insert(player(7));
        game.world.entities.insert(player(8));
        assert!(names_to_ask(&game).is_empty(), "nobody is shown");
        game.combat.locked_target = Some(7);
        assert_eq!(names_to_ask(&game), [7]);
        // the one it acts on stands beside it on the bar
        game.world.entities.get_mut(7).unwrap().target_gid = Some(8);
        assert_eq!(names_to_ask(&game), [7, 8]);
        game.world.entities.get_mut(7).unwrap().name_requested = true;
        game.world.entities.get_mut(8).unwrap().name = Some("Gllien".into());
        assert!(names_to_ask(&game).is_empty());
    }

    fn member(aid: u32, name: &str, map: &str, leader: bool, live: bool) -> PartyMember {
        PartyMember {
            aid,
            name: name.to_string(),
            map: map.to_string(),
            leader,
            online: true,
            hp: None,
            max_hp: None,
            x: 100,
            y: 120,
            has_live_position: live,
            ..Default::default()
        }
    }

    #[test]
    fn only_same_map_party_members_guilds_and_server_marks_are_marked() {
        let mut party = Party::new("Adventurers".to_string());
        party.members = vec![
            member(1, "Me", "prontera.gat", false, true),
            member(2, "Leader", "prontera.gat", true, true),
            member(3, "Lidia", "prontera.gat", false, true),
            // Left our map: the server cleared their position.
            member(4, "Garm", "prontera.gat", false, false),
            member(5, "Sohee", "payon.gat", false, true),
        ];
        let mut offline = member(6, "Afk", "prontera.gat", false, true);
        offline.online = false;
        party.members.push(offline);

        let mut marks = MinimapMarks::default();
        marks.apply(0, MarkAction::Show, 134, 221, 0xFF0000, 0.0);

        let mut quest_markers = HashMap::new();
        quest_markers.insert(
            900,
            QuestMarker {
                x: 50,
                y: 60,
                effect: 1,
                color: 2,
            },
        );

        let boss = BossMark {
            x: 100,
            y: 100,
            name: "Baphomet".to_string(),
        };
        let mut crimson = CrimsonMarks::default();
        crimson.apply(77, 30, 40);
        // Ended early: rAthena's -1, -1, kept by its count but not drawn
        crimson.apply(78, -1, -1);
        let navigation = Navigation {
            map: "prontera".into(),
            target: NavTarget::Cell { x: 150, y: 180 },
            services: NavServices::default(),
            hide_window: true,
        };
        let markers = collect_minimap_markers(
            Some(&party),
            None,
            ServerMarks {
                quest_markers: &quest_markers,
                marks: &marks,
                crimson_marks: &crimson,
                boss_mark: Some(&boss),
                navigation: Some(&navigation),
            },
            Some("prontera"),
            1,
        );

        let party_names: Vec<(&str, bool)> = markers
            .iter()
            .filter_map(|m| match (m.marker_type, &m.name) {
                (MarkerType::PartyMember { leader }, Some(name)) => Some((name.as_str(), leader)),
                _ => None,
            })
            .collect();
        assert_eq!(party_names, vec![("Leader", true), ("Lidia", false)]);

        let mark_colors: Vec<[f32; 3]> = markers
            .iter()
            .filter_map(|m| match m.marker_type {
                MarkerType::Mark(c) => Some(c),
                _ => None,
            })
            .collect();
        assert_eq!(
            mark_colors,
            vec![
                quest_marker_color(2),
                [1.0, 0.0, 0.0],
                NAVIGATION_MARK_COLOR,
                BOSS_MARK_COLOR
            ],
            "quest marker, the viewpoint mark, the navigation guide's cell and the MVP, all on the mark channel"
        );
        let squares: Vec<(f32, f32)> = markers
            .iter()
            .filter(|m| matches!(m.marker_type, MarkerType::Square(c) if c == CRIMSON_MARK_COLOR))
            .map(|m| (m.x, m.y))
            .collect();
        assert_eq!(squares, vec![(30.0, 40.0)], "the shown Crimson Marker only");
        assert_eq!(markers.len(), 7, "no NPC or portal markers");
    }
}
