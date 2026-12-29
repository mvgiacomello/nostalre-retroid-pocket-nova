//! Auto fight: while on, the player fights the nearest monster it is told to hunt, picks up what lies close by
//! between fights, and drinks a healing potion when HP runs low. Select+X turns it on and off, `/autofight`
//! sets which monsters it hunts (by name or monster id; none listed hunts all), Select+Y adds the targeted
//! monster's kind to the list. A monster attacking the player is fought whatever the list says; a boss is never
//! started on. Off until the Controller page allows it (`PadCombat::auto_fight`), and off again at every start.
//!
//! It stops by itself, and says why, where going on would cost the player something: HP under `STOP_PERCENT` (the
//! potions did not keep up), the bag full or too heavy to fight, death, another map, the game off the screen.
//! Walking stops it too: that is the player taking over.
//!
//! The client only knows a monster's name once it asked the server, so while a list of names is set, names of
//! nearby monsters are asked for and learned per kind (`job`), and every monster of a learned kind matches.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::gamepad::cell_distance;
use crate::App;
use nostalre_game::ailment;
use nostalre_game::app_state::AppState;
use nostalre_game::character::Character;
use nostalre_game::entity::{Entity, EntityState, EntityType};
use nostalre_game::event::GameEvent;
use nostalre_game::pad::PadButton;
use nostalre_ui_component::hud::AutoFightPill;

/// How often auto fight looks around
const THINK_EVERY: Duration = Duration::from_millis(250);
/// Cells around the player a monster to hunt is looked for in
const HUNT_CELLS: i32 = 14;
/// Cells around the player loot is picked up from, between fights
const LOOT_CELLS: i32 = 4;
/// HP percent under which a potion is drunk
const HEAL_PERCENT: u64 = 35;
/// HP percent under which it stops: the potions ran out or do not keep up
const STOP_PERCENT: u64 = 20;
/// Weight percent from which the server lets nobody attack (rAthena's `pc_is90overweight`)
const STOP_WEIGHT_PERCENT: i64 = 90;
/// How long the HUD keeps saying why it stopped
const SAY_STOPPED_FOR: Duration = Duration::from_secs(8);
/// An item walked to this long is given up on
const LOOT_FOR: Duration = Duration::from_secs(8);
/// Time between two potions, so one still on its way is not followed by another
const POTION_EVERY: Duration = Duration::from_millis(1200);
/// A monster fought this long is given up on (it cannot be reached or hit)
const GIVE_UP_AFTER: Duration = Duration::from_secs(20);
/// A monster given up on is left alone this long
const SKIP_FOR: Duration = Duration::from_secs(30);
/// Names asked for each look around, at most
const NAME_REQUESTS: usize = 3;

/// Healing potions, the cheapest first: Red, Orange, Yellow, White Potion, then the condensed ones
const HEAL_ITEMS: [u32; 7] = [501, 502, 503, 504, 545, 546, 547];

/// One monster to hunt: a name (lower case) or a monster id
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Prey {
    Name(String),
    Id(u16),
}

impl Prey {
    /// `"Poring"` or `"1002"`
    fn parse(word: &str) -> Option<Self> {
        let word = word.trim();
        if word.is_empty() {
            return None;
        }
        Some(match word.parse::<u16>() {
            Ok(id) => Prey::Id(id),
            Err(_) => Prey::Name(word.to_lowercase()),
        })
    }
}

impl std::fmt::Display for Prey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Prey::Name(name) => f.write_str(name),
            Prey::Id(id) => write!(f, "#{id}"),
        }
    }
}

/// What `/autofight` asked for
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AutoFightCommand {
    /// No argument: turn it on or off
    Toggle,
    /// `all`: hunt every monster
    HuntAll,
    /// `list`: say what it hunts
    Show,
    /// Names or ids, comma separated: hunt only these
    Hunt(Vec<Prey>),
}

impl AutoFightCommand {
    pub(crate) fn parse(args: &str) -> Self {
        let args = args.trim();
        match args.to_lowercase().as_str() {
            "" => Self::Toggle,
            "all" | "any" | "clear" => Self::HuntAll,
            "list" | "show" => Self::Show,
            _ => {
                let prey: Vec<_> = args.split(',').filter_map(Prey::parse).collect();
                if prey.is_empty() {
                    Self::Toggle
                } else {
                    Self::Hunt(prey)
                }
            }
        }
    }
}

/// Why auto fight went off
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// Turned off, or walked away from
    Player,
    LowHp,
    TooHeavy,
    BagFull,
    Dead,
    MapChanged,
    Away,
}

impl Stop {
    fn reason(self) -> Option<&'static str> {
        Some(match self {
            Stop::Player => return None,
            Stop::LowHp => "HP low",
            Stop::TooHeavy => "carrying too much",
            Stop::BagFull => "bag full",
            Stop::Dead => "you died",
            Stop::MapChanged => "another map",
            Stop::Away => "you were away",
        })
    }
}

/// What the player can no longer fight on with; death comes first
fn stop_for(character: &Character, dead: bool) -> Option<Stop> {
    let bag = &character.inventory;
    let (hp, max_hp) = (u64::from(character.hp), u64::from(character.max_hp));
    if dead {
        Some(Stop::Dead)
    } else if hp * 100 < max_hp * STOP_PERCENT {
        Some(Stop::LowHp)
    } else if bag.max_weight > 0
        && i64::from(bag.weight) * 100 >= i64::from(bag.max_weight) * STOP_WEIGHT_PERCENT
    {
        Some(Stop::TooHeavy)
    } else if bag.all_items().len() >= usize::from(bag.slots) {
        Some(Stop::BagFull)
    } else {
        None
    }
}

/// The potion to drink now: the cheapest carried, once HP is low
fn potion(character: &Character) -> Option<u16> {
    let (hp, max_hp) = (u64::from(character.hp), u64::from(character.max_hp));
    if hp * 100 >= max_hp * HEAL_PERCENT {
        return None;
    }
    HEAL_ITEMS
        .iter()
        .find_map(|&id| character.inventory.find_by_item_id(id))
        .map(|item| item.index)
}

#[derive(Debug, Default)]
pub(crate) struct AutoFight {
    pub(crate) on: bool,
    /// It waits for the player: a window, a skill waiting for its target, sitting
    waiting: bool,
    /// Why it stopped by itself, and until when the HUD says so
    stopped: Option<(Stop, Instant)>,
    /// Monsters to hunt; empty hunts all
    prey: Vec<Prey>,
    /// Monster names learned so far, lower case, by kind
    names: HashMap<u16, String>,
    next_think: Option<Instant>,
    last_potion: Option<Instant>,
    /// The monster fought now, and since when
    fighting: Option<(u32, Instant)>,
    /// Monsters given up on, until when
    skipped: HashMap<u32, Instant>,
    /// The item walked to now, and since when
    looting: Option<(u32, Instant)>,
    /// Items tried once (another's, out of reach), left alone until when
    left_items: HashMap<u32, Instant>,
    /// The map it was turned on in
    map: Option<String>,
}

impl AutoFight {
    /// Whether a monster of kind `job` is hunted: `None` while that depends on a name not known yet
    fn hunts(&self, job: u16) -> Option<bool> {
        if self.prey.is_empty() {
            return Some(true);
        }
        let mut unknown = false;
        for prey in &self.prey {
            match prey {
                Prey::Id(id) if *id == job => return Some(true),
                Prey::Id(_) => {}
                Prey::Name(name) => match self.names.get(&job) {
                    Some(known) if known == name => return Some(true),
                    Some(_) => {}
                    None => unknown = true,
                },
            }
        }
        if unknown { None } else { Some(false) }
    }

    fn learn(&mut self, job: u16, name: &str) {
        self.names
            .entry(job)
            .or_insert_with(|| name.trim().to_lowercase());
    }

    /// Adds a kind to the list, or takes it off when it is there; true when it was added
    fn toggle_prey(&mut self, prey: Prey) -> bool {
        if let Some(i) = self.prey.iter().position(|p| *p == prey) {
            self.prey.remove(i);
            false
        } else {
            self.prey.push(prey);
            true
        }
    }

    /// The monster to fight: one attacking the player first, else the nearest hunted one. One given up on that
    /// attacks the player still is what is left when there is nothing else: better hit back than stand there
    fn pick<'a>(
        &self,
        entities: impl Iterator<Item = &'a Entity>,
        me: u32,
        from: (u16, u16),
    ) -> Option<u32> {
        entities
            .filter(|e| {
                e.entity_type == EntityType::Monster
                    && !e.is_pet
                    && e.is_alive()
            })
            .filter_map(|e| {
                let distance = cell_distance(from, e.movement.cell_position());
                let attacking = e.target_gid == Some(me);
                let skipped = self.skipped.contains_key(&e.id);
                let hunted = !skipped && !e.is_boss && self.hunts(e.job) == Some(true);
                (distance <= HUNT_CELLS && (attacking || hunted))
                    .then_some((skipped, !attacking, distance, e.id))
            })
            .min()
            .map(|(_, _, _, id)| id)
    }

    /// No swing and no way to `id`. While the player is `held` that says nothing about the monster: it is tried
    /// again at the next look around
    fn out_of_reach(&mut self, id: u32, held: bool, now: Instant) {
        if !held {
            self.skipped.insert(id, now + SKIP_FOR);
        }
    }

    /// The closest item within `LOOT_CELLS` that was not tried yet, of (id, cell)
    fn pick_loot(
        &self,
        items: impl Iterator<Item = (u32, (u16, u16))>,
        from: (u16, u16),
    ) -> Option<u32> {
        items
            .filter(|(id, _)| !self.left_items.contains_key(id))
            .map(|(id, at)| (cell_distance(from, at), id))
            .filter(|&(distance, _)| distance <= LOOT_CELLS)
            .min()
            .map(|(_, id)| id)
    }

    fn turn_on(&mut self, map: Option<String>) {
        *self = Self {
            on: true,
            map,
            prey: std::mem::take(&mut self.prey),
            names: std::mem::take(&mut self.names),
            last_potion: self.last_potion,
            ..Self::default()
        };
    }

    /// False when it was off already
    fn turn_off(&mut self, why: Stop, now: Instant) -> bool {
        if !std::mem::take(&mut self.on) {
            return false;
        }
        self.fighting = None;
        self.looting = None;
        self.stopped = why.reason().map(|_| (why, now + SAY_STOPPED_FOR));
        true
    }

    /// What the HUD says: that it is on, or for a moment why it stopped. `stops` is the way to turn it off
    fn pill(&self, now: Instant, stops: &str) -> Option<AutoFightPill> {
        if self.on {
            let state = if self.waiting { "Waiting" } else { "Fighting" };
            return Some(AutoFightPill {
                text: format!("{state}  ·  {stops}"),
                stopped: false,
            });
        }
        let (why, until) = self.stopped?;
        let reason = why.reason().filter(|_| now < until)?;
        Some(AutoFightPill {
            text: format!("Stopped: {reason}"),
            stopped: true,
        })
    }

    fn describe(&self) -> String {
        if self.prey.is_empty() {
            "every monster".to_string()
        } else {
            self.prey
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        }
    }
}

/// The player can take no step for a moment: the swing that killed the last monster or a pickup still plays, a
/// skill does, or an ailment holds them
fn held_in_place(player: &Entity) -> bool {
    player.is_move_locked()
        || matches!(
            player.state(),
            EntityState::SkillExec | EntityState::Casting
        )
        || ailment::movement_blocked(player.body_state, player.rooted)
}

impl App {
    fn auto_fight_say(&mut self, text: String) {
        self.windows.chat_window.add_system(text);
    }

    fn start_auto_fight(&mut self) {
        if self.gamepad.auto_fight.on {
            return;
        }
        if !self.config.pad_combat.auto_fight {
            self.auto_fight_say(
                "Auto-fight is off: allow it in Menu > Settings > Controller.".to_string(),
            );
            return;
        }
        if let Some(why) = stop_for(&self.game.character, self.game.session.player_dead) {
            let reason = why.reason().unwrap_or_default();
            self.auto_fight_say(format!("Auto fight can't start: {reason}."));
            return;
        }
        let map = self.game.session.current_map.clone();
        self.gamepad.auto_fight.turn_on(map);
        let hunts = self.gamepad.auto_fight.describe();
        self.auto_fight_say(format!("Auto fight on: hunting {hunts}."));
    }

    pub(crate) fn stop_auto_fight(&mut self, why: Stop) {
        if !self.gamepad.auto_fight.turn_off(why, Instant::now()) {
            return;
        }
        self.game.pending_casts.pending_pickup_item_id = None;
        self.stop_attacking();
        self.auto_fight_say(match why.reason() {
            Some(reason) => format!("Auto fight stopped: {reason}."),
            None => "Auto fight off.".to_string(),
        });
    }

    pub(crate) fn toggle_auto_fight(&mut self) {
        if self.gamepad.auto_fight.on {
            self.stop_auto_fight(Stop::Player);
        } else {
            self.start_auto_fight();
        }
    }

    /// The server gave the player no item (`result` of 0x0a37): another player's, or no room for it
    pub(crate) fn auto_fight_pickup_refused(&mut self, result: u8) {
        match result {
            2 => self.stop_auto_fight(Stop::TooHeavy),
            4 => self.stop_auto_fight(Stop::BagFull),
            // another's, or enough of this one: `left_items` has it already
            _ => {}
        }
    }

    pub(crate) fn auto_fight_command(&mut self, command: AutoFightCommand) {
        match command {
            AutoFightCommand::Toggle => self.toggle_auto_fight(),
            AutoFightCommand::HuntAll => {
                self.gamepad.auto_fight.prey.clear();
                self.auto_fight_say("Auto fight hunts every monster.".to_string());
            }
            AutoFightCommand::Show => {
                let fight = &self.gamepad.auto_fight;
                let state = if fight.on { "on" } else { "off" };
                let hunts = fight.describe();
                self.auto_fight_say(format!("Auto fight is {state}, hunting {hunts}."));
            }
            AutoFightCommand::Hunt(prey) => {
                self.gamepad.auto_fight.prey = prey;
                self.gamepad.auto_fight.fighting = None;
                let hunts = self.gamepad.auto_fight.describe();
                self.auto_fight_say(format!("Auto fight hunts {hunts}."));
                self.start_auto_fight();
            }
        }
    }

    /// Select+Y: the targeted monster's kind (the one fought, else the nearest) goes on the list, or off it
    pub(crate) fn auto_fight_mark_target(&mut self) {
        if !self.config.pad_combat.auto_fight {
            return;
        }
        let entities = &self.game.world.entities;
        let Some(player) = entities.player() else {
            return;
        };
        let from = player.movement.cell_position();
        let target = self
            .game
            .combat
            .attack_target_id
            .and_then(|id| entities.get(id))
            .filter(|e| e.entity_type == EntityType::Monster)
            .or_else(|| {
                entities
                    .iter()
                    .filter(|e| e.entity_type == EntityType::Monster && !e.is_pet && e.is_alive())
                    .min_by_key(|e| cell_distance(from, e.movement.cell_position()))
            });
        let Some(target) = target else {
            self.auto_fight_say("No monster to hunt around.".to_string());
            return;
        };
        let (job, name) = (target.job, target.name.clone());
        let prey = match &name {
            Some(name) => {
                self.gamepad.auto_fight.learn(job, name);
                Prey::Name(name.trim().to_lowercase())
            }
            None => Prey::Id(job),
        };
        let label = name.unwrap_or_else(|| format!("monster #{job}"));
        if self.gamepad.auto_fight.toggle_prey(prey) {
            self.auto_fight_say(format!("Auto fight hunts {label} too."));
        } else {
            let hunts = self.gamepad.auto_fight.describe();
            self.auto_fight_say(format!("{label} taken off the hunt; now {hunts}."));
        }
    }

    /// Once per frame, after the pad's buttons: one look around every `THINK_EVERY`
    pub(crate) fn auto_fight_frame(&mut self, now: Instant) {
        if self.windows.hud.take_auto_fight_tap() {
            self.stop_auto_fight(Stop::Player);
        }
        self.auto_fight_step(now);
        let stops = if self.ui_context.as_ref().is_some_and(|ui| ui.pad_labels) {
            let name = |button| self.gamepad.buttons().physical(button).name();
            format!("{}+{} stops", name(PadButton::Select), name(PadButton::X))
        } else {
            "Tap to stop".to_string()
        };
        self.windows.hud.input.auto_fight = self.gamepad.auto_fight.pill(now, &stops);
    }

    fn auto_fight_step(&mut self, now: Instant) {
        if !self.gamepad.auto_fight.on {
            return;
        }
        if !self.config.pad_combat.auto_fight || self.game.session.app_state != AppState::InGame {
            self.stop_auto_fight(Stop::Player);
            return;
        }
        if let Some(why) = stop_for(&self.game.character, self.game.session.player_dead) {
            self.stop_auto_fight(why);
            return;
        }
        if self.game.session.current_map != self.gamepad.auto_fight.map {
            self.stop_auto_fight(Stop::MapChanged);
            return;
        }
        let fight = &mut self.gamepad.auto_fight;
        if fight.next_think.is_some_and(|at| now < at) {
            return;
        }
        fight.next_think = Some(now + THINK_EVERY);
        fight.skipped.retain(|_, until| *until > now);
        fight.left_items.retain(|_, until| *until > now);
        let sitting = self
            .game
            .world
            .entities
            .player()
            .is_some_and(|p| p.state() == EntityState::Sitting);
        // a window that takes the buttons, or a skill waiting for its target: leave the player alone. Low HP is
        // still watched, above
        let waiting = sitting
            || !self.dpad_in_field()
            || self.game.pending_casts.pending_skill_target.is_some()
            || self.player_hidden();
        self.gamepad.auto_fight.waiting = waiting;
        if waiting {
            return;
        }
        self.auto_fight_learn_names();
        self.auto_fight_heal(now);
        if self.auto_fight_busy(now) {
            return;
        }
        if self.auto_fight_loot(now) {
            return;
        }
        self.auto_fight_hunt(now);
    }

    /// Learns the names nearby monsters carry and asks for a few that are missing, while names are hunted
    fn auto_fight_learn_names(&mut self) {
        let mut learned = Vec::new();
        let mut ask = Vec::new();
        let wants_names = self
            .gamepad
            .auto_fight
            .prey
            .iter()
            .any(|p| matches!(p, Prey::Name(_)));
        let entities = &self.game.world.entities;
        let Some(from) = entities.player().map(|p| p.movement.cell_position()) else {
            return;
        };
        for e in entities.iter() {
            if e.entity_type != EntityType::Monster || e.is_pet {
                continue;
            }
            match &e.name {
                Some(name) => learned.push((e.job, name.clone())),
                None if wants_names
                    && !e.name_requested
                    && !self.gamepad.auto_fight.names.contains_key(&e.job)
                    && cell_distance(from, e.movement.cell_position()) <= HUNT_CELLS =>
                {
                    // one request per kind is enough
                    if !ask.iter().any(|&(_, job)| job == e.job) {
                        ask.push((e.id, e.job));
                    }
                }
                None => {}
            }
        }
        for (job, name) in learned {
            self.gamepad.auto_fight.learn(job, &name);
        }
        for (id, _) in ask.into_iter().take(NAME_REQUESTS) {
            if let Some(e) = self.game.world.entities.get_mut(id) {
                e.name_requested = true;
            }
            self.channel
                .send_packet(nostalre_network::build_reqname_packet(
                    id,
                    self.active_packetver,
                ));
        }
    }

    /// Drinks the cheapest healing potion carried when HP is low
    fn auto_fight_heal(&mut self, now: Instant) {
        let Some(index) = potion(&self.game.character) else {
            return;
        };
        let last = self.gamepad.auto_fight.last_potion;
        if last.is_some_and(|at| now.duration_since(at) < POTION_EVERY) {
            return;
        }
        self.gamepad.auto_fight.last_potion = Some(now);
        self.pending_events.push(GameEvent::RequestUseItem { index });
    }

    /// Still fighting a live monster, or on the way to loot: true. Gives up on a fight that went on too long
    fn auto_fight_busy(&mut self, now: Instant) -> bool {
        let pending = self.game.pending_casts.pending_pickup_item_id;
        if let Some(id) = pending.filter(|id| self.game.world.floor_items.contains_key(id)) {
            let since = match self.gamepad.auto_fight.looting {
                Some((item, since)) if item == id => since,
                _ => now,
            };
            self.gamepad.auto_fight.looting = Some((id, since));
            if now.duration_since(since) < LOOT_FOR {
                return true;
            }
            self.game.pending_casts.pending_pickup_item_id = None;
        }
        self.gamepad.auto_fight.looting = None;
        let target = self.game.combat.attack_target_id.filter(|&id| {
            self.game
                .world
                .entities
                .get(id)
                .is_some_and(|e| e.is_alive())
        });
        let fight = &mut self.gamepad.auto_fight;
        let Some(id) = target else {
            fight.fighting = None;
            return false;
        };
        match fight.fighting {
            Some((fought, since)) if fought == id => {
                if now.duration_since(since) < GIVE_UP_AFTER {
                    return true;
                }
                fight.skipped.insert(id, now + SKIP_FOR);
                fight.fighting = None;
                self.stop_attacking();
                false
            }
            _ => {
                fight.fighting = Some((id, now));
                true
            }
        }
    }

    /// Picks up the closest item lying within `LOOT_CELLS`, once each; false when none does
    fn auto_fight_loot(&mut self, now: Instant) -> bool {
        let Some(player) = self.game.world.entities.player() else {
            return false;
        };
        let items = self.game.world.floor_items.values();
        let Some(id) = self.gamepad.auto_fight.pick_loot(
            items.map(|item| (item.id, (item.x as u16, item.y as u16))),
            player.movement.cell_position(),
        ) else {
            return false;
        };
        let fight = &mut self.gamepad.auto_fight;
        fight.left_items.insert(id, now + SKIP_FOR);
        fight.looting = Some((id, now));
        self.game.combat.attack_target_id = None;
        self.game.pending_casts.pending_pickup_item_id = Some(id);
        self.check_pending_pickup();
        true
    }

    fn auto_fight_hunt(&mut self, now: Instant) {
        let entities = &self.game.world.entities;
        let Some(player) = entities.player() else {
            return;
        };
        let (me, from) = (player.id, player.movement.cell_position());
        let held = held_in_place(player);
        let Some(id) = self.gamepad.auto_fight.pick(entities.iter(), me, from) else {
            return;
        };
        // locked whatever /noctrl says: else the attack ends with the first swing
        self.begin_attack(id, true);
        if self.game.combat.attack_target_id == Some(id) {
            self.gamepad.auto_fight.fighting = Some((id, now));
        } else {
            self.gamepad.auto_fight.out_of_reach(id, held, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::enums::item::ItemType;

    #[test]
    fn the_command_reads_names_ids_and_words() {
        assert_eq!(AutoFightCommand::parse(""), AutoFightCommand::Toggle);
        assert_eq!(AutoFightCommand::parse(" ALL "), AutoFightCommand::HuntAll);
        assert_eq!(AutoFightCommand::parse("list"), AutoFightCommand::Show);
        assert_eq!(
            AutoFightCommand::parse("Poring, Lunatic ,1063,"),
            AutoFightCommand::Hunt(vec![
                Prey::Name("poring".into()),
                Prey::Name("lunatic".into()),
                Prey::Id(1063),
            ])
        );
        assert_eq!(AutoFightCommand::parse(" , "), AutoFightCommand::Toggle);
    }

    #[test]
    fn an_empty_list_hunts_all() {
        let fight = AutoFight::default();
        assert_eq!(fight.hunts(1002), Some(true));
    }

    #[test]
    fn names_match_once_learned_and_ids_at_once() {
        let mut fight = AutoFight {
            prey: vec![Prey::Name("poring".into()), Prey::Id(1063)],
            ..Default::default()
        };
        assert_eq!(fight.hunts(1063), Some(true));
        // Poring's kind is not known yet
        assert_eq!(fight.hunts(1002), None);
        fight.learn(1002, "Poring ");
        fight.learn(1113, "Drops");
        assert_eq!(fight.hunts(1002), Some(true));
        assert_eq!(fight.hunts(1113), Some(false));
    }

    #[test]
    fn an_id_list_never_waits_on_names() {
        let fight = AutoFight {
            prey: vec![Prey::Id(1063)],
            ..Default::default()
        };
        assert_eq!(fight.hunts(1002), Some(false));
    }

    #[test]
    fn marking_a_kind_twice_takes_it_off() {
        let mut fight = AutoFight::default();
        assert!(fight.toggle_prey(Prey::Name("poring".into())));
        assert_eq!(fight.describe(), "poring");
        assert!(!fight.toggle_prey(Prey::Name("poring".into())));
        assert_eq!(fight.describe(), "every monster");
    }

    fn healthy() -> Character {
        let mut character = Character::new();
        (character.hp, character.max_hp) = (900, 1000);
        (character.inventory.weight, character.inventory.max_weight) = (100, 1000);
        character
    }

    fn carry(character: &mut Character, index: u16, item_id: u32) {
        use nostalre_game::{data_table::DataTable, item::Item};
        let mut item = Item::from_tables(item_id, ItemType::Etc, &DataTable::new());
        item.index = index;
        character.inventory.add_item(item);
    }

    #[test]
    fn it_stops_before_the_player_loses_something() {
        assert_eq!(stop_for(&healthy(), false), None);
        assert_eq!(stop_for(&healthy(), true), Some(Stop::Dead));

        let mut hurt = healthy();
        hurt.hp = 200;
        assert_eq!(stop_for(&hurt, false), None);
        hurt.hp = 199;
        assert_eq!(stop_for(&hurt, false), Some(Stop::LowHp));
        // HP in the hundreds of millions does not wrap round
        (hurt.hp, hurt.max_hp) = (400_000_000, 400_000_000);
        assert_eq!(stop_for(&hurt, false), None);

        let mut loaded = healthy();
        loaded.inventory.weight = 899;
        assert_eq!(stop_for(&loaded, false), None);
        loaded.inventory.weight = 900;
        assert_eq!(stop_for(&loaded, false), Some(Stop::TooHeavy));

        let mut full = healthy();
        full.inventory.slots = 2;
        carry(&mut full, 2, 909);
        assert_eq!(stop_for(&full, false), None);
        carry(&mut full, 3, 910);
        assert_eq!(stop_for(&full, false), Some(Stop::BagFull));
    }

    #[test]
    fn the_cheapest_potion_is_drunk_once_hp_is_low() {
        let mut character = healthy();
        carry(&mut character, 4, 504);
        carry(&mut character, 5, 501);
        assert_eq!(potion(&character), None);
        character.hp = 349;
        assert_eq!(potion(&character), Some(5));
        character.inventory = Default::default();
        assert_eq!(potion(&character), None);
    }

    fn monster(id: u32, job: u16, x: u16) -> Entity {
        let mut e = Entity::new_player(id, job, 0, 0, 0, 0, 0, 0, 0, 0, x, 100, 0);
        e.entity_type = EntityType::Monster;
        e
    }

    #[test]
    fn it_fights_back_first_and_starts_on_no_boss() {
        const ME: u32 = 1;
        let mut fight = AutoFight::default();
        let mut boss = monster(10, 1038, 101);
        boss.is_boss = true;
        let mut world = vec![boss, monster(11, 1002, 103), monster(12, 1063, 105)];
        let far = monster(13, 1002, 200);
        world.push(far);
        let pick = |fight: &AutoFight, world: &[Entity]| fight.pick(world.iter(), ME, (100, 100));
        assert_eq!(pick(&fight, &world), Some(11));
        fight.prey = vec![Prey::Id(1063)];
        assert_eq!(pick(&fight, &world), Some(12));
        // what attacks the player is fought though it is not hunted, the boss too
        world[1].target_gid = Some(ME);
        assert_eq!(pick(&fight, &world), Some(11));
        world[0].target_gid = Some(ME);
        assert_eq!(pick(&fight, &world), Some(10));
        fight.skipped.insert(10, Instant::now());
        assert_eq!(pick(&fight, &world), Some(11));
        assert_eq!(pick(&fight, &world[3..]), None);
    }

    #[test]
    fn a_monster_given_up_on_is_fought_again_while_it_attacks() {
        const ME: u32 = 1;
        let mut fight = AutoFight::default();
        let mut world = vec![monster(11, 1002, 103), monster(12, 1063, 105)];
        world[0].target_gid = Some(ME);
        let pick = |fight: &AutoFight, world: &[Entity]| fight.pick(world.iter(), ME, (100, 100));
        fight.skipped.insert(11, Instant::now());
        assert_eq!(pick(&fight, &world), Some(12), "another one first");
        assert_eq!(pick(&fight, &world[..1]), Some(11), "not left hitting");
        world[0].target_gid = None;
        assert_eq!(pick(&fight, &world[..1]), None);
    }

    #[test]
    fn the_next_monster_is_not_given_up_on_while_the_last_swing_plays() {
        let now = Instant::now();
        let mut player = Entity::new_player(1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 100, 100, 0);
        assert!(!held_in_place(&player));
        let mut fight = AutoFight::default();
        for state in [
            EntityState::Attacking,
            EntityState::Pickup,
            EntityState::SkillExec,
        ] {
            player.set_state(state);
            fight.out_of_reach(11, held_in_place(&player), now);
            assert!(fight.skipped.is_empty(), "{state:?}");
        }
        player.set_state(EntityState::Standing);
        fight.out_of_reach(11, held_in_place(&player), now);
        assert!(fight.skipped.contains_key(&11), "no way there");
    }

    #[test]
    fn an_item_is_tried_once() {
        let mut fight = AutoFight::default();
        let items = [(1, (102, 100)), (2, (101, 100)), (3, (110, 100))];
        let pick = |fight: &AutoFight| fight.pick_loot(items.into_iter(), (100, 100));
        assert_eq!(pick(&fight), Some(2));
        fight.left_items.insert(2, Instant::now());
        assert_eq!(pick(&fight), Some(1));
        fight.left_items.insert(1, Instant::now());
        assert_eq!(pick(&fight), None, "the third is too far");
    }

    #[test]
    fn the_hud_says_it_is_on_and_for_a_moment_why_it_stopped() {
        let now = Instant::now();
        let text = |fight: &AutoFight, now| fight.pill(now, "Tap to stop").map(|p| p.text);
        let mut fight = AutoFight::default();
        assert_eq!(text(&fight, now), None, "off at the start");
        assert!(!fight.turn_off(Stop::Away, now), "it was off");
        assert_eq!(text(&fight, now), None);

        fight.prey = vec![Prey::Id(1063)];
        fight.turn_on(Some("prt_fild08".into()));
        assert_eq!(fight.prey, vec![Prey::Id(1063)]);
        assert_eq!(text(&fight, now).unwrap(), "Fighting  ·  Tap to stop");
        fight.waiting = true;
        assert_eq!(text(&fight, now).unwrap(), "Waiting  ·  Tap to stop");

        assert!(fight.turn_off(Stop::LowHp, now));
        assert_eq!(text(&fight, now).unwrap(), "Stopped: HP low");
        assert_eq!(text(&fight, now + SAY_STOPPED_FOR), None);
        // the player's own stop needs no reason
        fight.turn_on(None);
        fight.turn_off(Stop::Player, now);
        assert_eq!(text(&fight, now), None);
    }
}
