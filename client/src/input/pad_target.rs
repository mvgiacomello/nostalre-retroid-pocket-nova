//! The controller's target lock (`nostalre_game::target_lock`) and what fights by it: the D-pad steps it across
//! the enemies in sight, X attacks it, an armed skill starts its aim on it, a quick press casts at it. And A with no
//! cursor (`pad_act`).

use std::time::{Duration, Instant};

use super::gamepad::{Button, cell_distance};
use crate::App;
use crate::game_state::GameState;
use crate::ui::escape::windows_to_walk;
use nostalre_game::aim::{AimTarget, in_sight};
use nostalre_game::character::job_class_name;
use nostalre_game::entity_collection::TALK_RANGE;
use nostalre_game::keybinding::HotkeyAction;
use nostalre_game::pad::{PadAction, PadAttack};
use nostalre_game::target_lock::{LOCK_REACH, LockKind, holds_lock, lock_candidate, step_lock};
use nostalre_game::targeting::can_attack;
use nostalre_ui_component::menu::Recruit;
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

/// A skill's button let go within this casts at the lock; held longer it is aimed by hand
const QUICK_PRESS: Duration = Duration::from_millis(250);

/// The menu lists this many players to recruit
const MAX_RECRUITS: usize = 12;

/// What a press of X does
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum XPress {
    Attack(u32),
    Lock(u32),
}

/// `locked`: the lock, while it can be attacked; `nearest`: the enemy X takes without one
fn x_press(locked: Option<u32>, nearest: Option<u32>, x: PadAttack) -> Option<XPress> {
    match (locked, x) {
        (Some(id), _) => Some(XPress::Attack(id)),
        (None, PadAttack::Attack) => nearest.map(XPress::Attack),
        (None, PadAttack::LockFirst) => nearest.map(XPress::Lock),
    }
}

/// A does nothing this long after a dialog, a shop or the menu: the press that ends a talk would start it again
const AFTER_KEYS: Duration = Duration::from_millis(400);

/// What A does without a cursor and with nothing locked
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Near {
    Item,
    Npc,
    Monster,
}

/// The nearest thing by its distance in cells; of two as near the first of `Item`, `Npc`, `Monster`
fn nearest(item: Option<i32>, npc: Option<i32>, monster: Option<i32>) -> Option<Near> {
    [
        (Near::Item, item),
        (Near::Npc, npc),
        (Near::Monster, monster),
    ]
    .into_iter()
    .filter_map(|(near, cells)| Some((near, cells?)))
    .min_by_key(|&(_, cells)| cells)
    .map(|(near, _)| near)
}

/// A dialog, a shop or the menu had the buttons (`keys_at`) a moment ago
fn just_talked(keys_at: Option<Instant>, now: Instant) -> bool {
    keys_at.is_some_and(|at| now.duration_since(at) < AFTER_KEYS)
}

/// A hotbar press that may turn out a quick cast: the skill it arms waits only next frame
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct QuickPress {
    button: Button,
    at: Instant,
    released: bool,
}

/// What becomes of a [`QuickPress`] this frame
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Quick {
    Wait,
    Cast,
    /// Held too long: aimed by hand
    Aim,
}

impl QuickPress {
    /// `released`: the button is up again already, pressed and let go between two frames
    pub fn new(button: Button, at: Instant, released: bool) -> Self {
        Self {
            button,
            at,
            released,
        }
    }

    pub fn frame(&mut self, now: Instant, released: &[Button]) -> Quick {
        let quick = now.duration_since(self.at) < QUICK_PRESS;
        // let go counts from the frame it is seen in, not from when the skill was armed
        self.released |= quick && released.contains(&self.button);
        match (self.released, quick) {
            (true, _) => Quick::Cast,
            (false, true) => Quick::Wait,
            (false, false) => Quick::Aim,
        }
    }
}

/// The lock after a step across the targets of `kind` in sight: for the enemies never one of the player's own party,
/// which a PvP map alone would make one
fn next_lock(game: &GameState, yaw: f32, kind: LockKind, forward: bool) -> Option<u32> {
    let entities = &game.world.entities;
    let origin = entities.player()?.movement.position();
    let gat = game.session.gat.as_ref();
    let blocked = |x, y| gat.is_some_and(|g| !g.is_shootable(x, y));
    let in_party = |id| {
        let aid = entities.account_id_of(id);
        game.party.as_ref().is_some_and(|p| p.member(aid).is_some())
    };
    let offered: Vec<(u32, (f32, f32))> = entities
        .iter()
        .filter(|e| lock_candidate(e, kind, &game.session.map_properties, entities.player_id()))
        .map(|e| (e.id, e.movement.position()))
        .filter(|&(id, at)| {
            kind == LockKind::Players || (!in_party(id) && in_sight(origin, at, &blocked))
        })
        .collect();
    step_lock(origin, yaw, game.combat.locked_target, forward, &offered)
}

impl App {
    /// The lock goes when its target dies, leaves or fades
    pub(super) fn check_lock(&mut self) {
        let entities = &self.game.world.entities;
        let held = self
            .game
            .combat
            .locked_target
            .and_then(|id| entities.get(id))
            .is_some_and(|e| holds_lock(e, entities.player_id()));
        if !held {
            self.game.combat.locked_target = None;
        }
    }

    /// The lock, while an attack or an offensive skill may go at it
    pub(super) fn locked_enemy(&self) -> Option<u32> {
        let entities = &self.game.world.entities;
        self.game.combat.locked_target.filter(|&id| {
            entities.get(id).is_some_and(|e| {
                can_attack(e, &self.game.session.map_properties, entities.player_id())
            })
        })
    }

    /// The lock to the next target on the right (`forward`) or the left
    pub(super) fn step_target(&mut self, kind: LockKind, forward: bool) {
        let yaw = self.renderer.as_ref().map_or(0.0, |r| r.camera.yaw);
        let next = next_lock(&self.game, yaw, kind, forward);
        if next.is_some() {
            self.game.combat.locked_target = next;
        }
    }

    /// The players near enough to take along, the locked one first, then the nearest. A shop's keeper stays with it
    pub(crate) fn recruits(&self) -> Vec<Recruit> {
        let entities = &self.game.world.entities;
        let Some(player) = entities.player() else {
            return Vec::new();
        };
        let map = &self.game.session.map_properties;
        let from = player.movement.cell_position();
        let mut near: Vec<_> = entities
            .iter()
            .filter(|e| lock_candidate(e, LockKind::Players, map, entities.player_id()))
            .filter(|e| e.vending_board.is_none())
            .map(|e| (cell_distance(from, e.movement.cell_position()), e))
            .filter(|&(distance, _)| distance <= LOCK_REACH)
            .collect();
        let locked = self.game.combat.locked_target;
        near.sort_by_key(|&(distance, e)| (Some(e.id) != locked, distance, e.id));
        near.into_iter()
            .take(MAX_RECRUITS)
            .map(|(_, e)| Recruit {
                aid: entities.account_id_of(e.id),
                name: match e.name.as_deref() {
                    Some(name) if !name.is_empty() => name.to_string(),
                    _ => job_class_name(e.job).to_string(),
                },
                locked: Some(e.id) == locked,
            })
            .collect()
    }

    /// Lets the lock go, and the attack on it
    pub(super) fn clear_lock(&mut self) {
        if self.game.combat.locked_target.take().is_some() {
            self.stop_attacking();
        }
    }

    /// X, and the on-screen Attack: the lock, else the closest monster
    pub(super) fn pad_attack(&mut self) {
        match x_press(
            self.locked_enemy(),
            self.closest_monster().map(|(id, _)| id),
            self.config.pad_combat.x,
        ) {
            Some(XPress::Attack(id)) => self.initiate_attack(id),
            Some(XPress::Lock(id)) => self.game.combat.locked_target = Some(id),
            None => {}
        }
    }

    /// A with no cursor: what lies at hand, never a click on the world
    pub(super) fn pad_act(&mut self, event_loop: &ActiveEventLoop, window: WindowId) {
        if self.game.companions.pet_roulette.is_some() {
            self.try_pet_modal_click();
            return;
        }
        // M1 sent the cursor away a click waits for
        if self.click_waits() || self.game.session.player_dead {
            return;
        }
        if self.windows.context_menu.is_open()
            || !windows_to_walk(&mut self.windows, &mut self.game).is_empty()
        {
            self.cursor_to_window(event_loop, window);
            return;
        }
        if just_talked(self.gamepad.keys_at, Instant::now()) {
            return;
        }
        if self.game.combat.locked_target.is_some() {
            if self.locked_enemy().is_some() {
                self.pad_attack();
            }
            return;
        }
        let item = self.closest_item().map(|(_, cells)| cells);
        let monster = self.closest_monster().map(|(_, cells)| cells);
        match nearest(item, self.npc_distance(), monster) {
            Some(Near::Item) => {
                self.pick_up_closest_item();
            }
            Some(Near::Npc) => {
                self.talk_to_nearest_npc();
            }
            Some(Near::Monster) => self.pad_attack(),
            None => {}
        }
    }

    /// How many cells off the NPC is that the player can talk to
    fn npc_distance(&self) -> Option<i32> {
        let entities = &self.game.world.entities;
        let from = entities.player()?.movement.cell_position();
        let npc = entities.nearest_talkable_npc(from, TALK_RANGE)?;
        Some(cell_distance(from, npc.movement.cell_position()))
    }

    /// Casts the skill waiting for its target at the lock, as a click on it does. One that cannot go out now (a
    /// cooldown) is dropped, not left waiting: the button is up
    pub(super) fn quick_cast(&mut self, target: u32) {
        // the frozen cursor may lie on a chat room's board, which a click would join instead
        self.game.hover = self.game.hover.aimed(AimTarget::Entity(target));
        self.handle_left_click();
        self.game.pending_casts.pending_skill_target = None;
    }

    /// What the player put on a back button or a direction of the D-pad
    pub(super) fn run_pad_action(&mut self, action: PadAction, button: Button) {
        match action {
            PadAction::Nothing => {}
            PadAction::NextTarget => self.step_target(LockKind::Enemies, true),
            PadAction::PreviousTarget => self.step_target(LockKind::Enemies, false),
            PadAction::ClearTarget => self.clear_lock(),
            PadAction::Attack => self.pad_attack(),
            PadAction::PickUp => self.pick_up_or_talk(),
            PadAction::ChatLine => self.windows.chat_window.open(),
            PadAction::Menu if self.windows.hud.is_modern() => self.windows.menu.open(),
            PadAction::Menu => self.windows.system_menu.open = true,
            PadAction::ToggleCursor => self.toggle_cursor(),
            PadAction::SwitchCamera => self.switch_camera(),
            PadAction::AutoFight => self.toggle_auto_fight(),
            PadAction::Hotbar(slot) => self.press_hotbar_slot(usize::from(slot), button),
            PadAction::Say(line) => self.trigger_shortcut(usize::from(line)),
            // sitting down is no window: it leaves an open one alone
            PadAction::Open(HotkeyAction::SitStand) => self.run_action(HotkeyAction::SitStand),
            PadAction::Open(action) => self.dispatch_action(action),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x_attacks_the_lock_before_the_nearest() {
        for x in [PadAttack::Attack, PadAttack::LockFirst] {
            assert_eq!(x_press(Some(7), Some(1), x), Some(XPress::Attack(7)));
            assert_eq!(x_press(None, None, x), None);
        }
        let nearest = |x| x_press(None, Some(1), x);
        assert_eq!(nearest(PadAttack::Attack), Some(XPress::Attack(1)));
        assert_eq!(nearest(PadAttack::LockFirst), Some(XPress::Lock(1)));
    }

    #[test]
    fn a_takes_the_nearest_thing_and_of_two_as_near_the_first() {
        let all = |item, npc, monster| nearest(Some(item), Some(npc), Some(monster));
        assert_eq!(all(3, 3, 3), Some(Near::Item));
        assert_eq!(all(4, 3, 3), Some(Near::Npc));
        assert_eq!(all(4, 4, 3), Some(Near::Monster));
        assert_eq!(nearest(None, None, Some(20)), Some(Near::Monster));
        assert_eq!(nearest(None, None, None), None);
    }

    #[test]
    fn the_press_that_ends_a_talk_does_not_start_another() {
        let t = Instant::now();
        assert!(!just_talked(None, t));
        assert!(just_talked(Some(t), t + Duration::from_millis(399)));
        assert!(!just_talked(Some(t), t + Duration::from_millis(400)));
    }

    #[test]
    fn only_select_locks_a_player_who_is_no_enemy() {
        use nostalre_game::entity::{Entity, EntityType};
        use nostalre_game::party::{Party, PartyMember};
        use nostalre_game::targeting::{MapKind, MapProperties};
        let mut game = GameState::new();
        let stand = |game: &mut GameState, id, entity_type, job, x| {
            let e = Entity::new(id, entity_type, job, 1, 1, 0, 0, 0, 0, 0, 0, x, 100, 0, 150);
            game.world.entities.insert(e);
        };
        stand(&mut game, 1, EntityType::Player, 0, 100);
        stand(&mut game, 2, EntityType::Player, 8, 101);
        stand(&mut game, 3, EntityType::Player, 8, 103);
        game.world.entities.set_player_id(1);
        // the companion is known to the party by its account
        game.world.entities.register_account_id(20, 2);
        let mut party = Party::new("Ours".into());
        party.upsert_member(PartyMember {
            aid: 20,
            ..Default::default()
        });
        game.party = Some(party);

        let next = |game: &GameState, kind| next_lock(game, 0.0, kind, true);
        assert_eq!(
            next(&game, LockKind::Enemies),
            None,
            "a town has no enemies"
        );
        assert_eq!(next(&game, LockKind::Players), Some(2));
        game.session.map_properties = MapProperties::from_kind(MapKind::FreePvp);
        assert_eq!(next(&game, LockKind::Enemies), Some(3), "not the companion");
        stand(&mut game, 4, EntityType::Monster, 1002, 102);
        assert_eq!(next(&game, LockKind::Enemies), Some(4));
    }

    #[test]
    fn a_quick_press_casts_and_a_held_one_aims() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut quick = QuickPress::new(Button::A, t, false);
        assert_eq!(quick.frame(at(16), &[]), Quick::Wait);
        // another button let go is not this one's
        assert_eq!(quick.frame(at(100), &[Button::B]), Quick::Wait);
        assert_eq!(quick.frame(at(200), &[Button::A]), Quick::Cast);
        // let go before the skill was armed: still a quick press on the next frame, however late it comes
        assert_eq!(quick.frame(at(400), &[]), Quick::Cast);

        let mut held = QuickPress::new(Button::A, t, false);
        assert_eq!(held.frame(at(249), &[]), Quick::Wait);
        assert_eq!(held.frame(at(250), &[]), Quick::Aim);
        assert_eq!(held.frame(at(260), &[Button::A]), Quick::Aim);
    }
}
