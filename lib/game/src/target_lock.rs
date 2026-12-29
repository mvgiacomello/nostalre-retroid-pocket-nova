//! The controller's target lock: the enemy (or, with Select, the player) the D-pad picked. It is kept apart from
//! the attack target, so picking one attacks nothing.

use crate::entity::{Entity, EntityCategory, EntityType};
use crate::targeting::{MapProperties, can_attack};

/// How far the D-pad reaches for a target, in cells: what the server shows around the player (rAthena's
/// `area_size`)
pub const LOCK_REACH: i32 = 14;

/// Whom a step of the lock goes through
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockKind {
    /// What a plain attack may hit here
    Enemies,
    /// Every other player: to recruit, to put out of the party
    Players,
}

/// Whether the lock may stay on `target`: alive, in sight of the client, something a player deals with
pub fn holds_lock(target: &Entity, player_id: Option<u32>) -> bool {
    Some(target.id) != player_id
        && target.is_alive()
        && !target.is_fading()
        && !target.is_pet
        && matches!(
            target.category(),
            EntityCategory::Monster | EntityCategory::Player
        )
}

/// Whether a step of the lock offers `target`
pub fn lock_candidate(
    target: &Entity,
    kind: LockKind,
    map: &MapProperties,
    player_id: Option<u32>,
) -> bool {
    holds_lock(target, player_id)
        && match kind {
            LockKind::Enemies => can_attack(target, map, player_id),
            LockKind::Players => target.entity_type == EntityType::Player,
        }
}

/// The lock after a step to the right (`forward`) or to the left: the next of `candidates` (id, drawn position in
/// cells) as they stand across the screen under the camera's `yaw`, wrapping round. With no lock among them, the
/// one nearest to `origin`. Only within [`LOCK_REACH`]
pub fn step_lock(
    origin: (f32, f32),
    yaw: f32,
    current: Option<u32>,
    forward: bool,
    candidates: &[(u32, (f32, f32))],
) -> Option<u32> {
    let (sin, cos) = yaw.sin_cos();
    // the screen's right and up on the map, as `aim::aim_dir` turns the stick, the other way round
    let mut across: Vec<(u32, f32, f32, f32)> = candidates
        .iter()
        .map(|&(id, (x, y))| (id, x - origin.0, y - origin.1))
        .filter(|(_, dx, dy)| dx.abs().max(dy.abs()) <= LOCK_REACH as f32 + 0.5)
        .map(|(id, dx, dy)| {
            (
                id,
                dx * cos + dy * sin,
                dy * cos - dx * sin,
                dx * dx + dy * dy,
            )
        })
        .collect();
    // the id last: two on one cell keep their order from press to press
    across.sort_by(|a, b| {
        a.1.total_cmp(&b.1)
            .then(a.2.total_cmp(&b.2))
            .then(a.0.cmp(&b.0))
    });
    let n = across.len();
    match across.iter().position(|c| Some(c.0) == current) {
        Some(at) if forward => Some(across[(at + 1) % n].0),
        Some(at) => Some(across[(at + n - 1) % n].0),
        None => across
            .iter()
            .min_by(|a, b| a.3.total_cmp(&b.3).then(a.0.cmp(&b.0)))
            .map(|c| c.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::EntityState;
    use crate::targeting::MapKind;

    const FIELD: [(u32, (f32, f32)); 3] =
        [(1, (95.0, 100.0)), (2, (102.0, 101.0)), (3, (108.0, 97.0))];
    const HERE: (f32, f32) = (100.0, 100.0);

    fn step(current: Option<u32>, forward: bool) -> Option<u32> {
        step_lock(HERE, 0.0, current, forward, &FIELD)
    }

    #[test]
    fn the_first_press_takes_the_nearest_whichever_way() {
        assert_eq!(step(None, true), Some(2));
        assert_eq!(step(None, false), Some(2));
        // a lock that is not offered any more counts as none
        assert_eq!(step(Some(99), true), Some(2));
        assert_eq!(step_lock(HERE, 0.0, None, true, &[]), None);
    }

    #[test]
    fn right_and_left_walk_across_the_screen_and_wrap() {
        assert_eq!(step(Some(2), true), Some(3));
        assert_eq!(step(Some(3), true), Some(1));
        assert_eq!(step(Some(2), false), Some(1));
        assert_eq!(step(Some(1), false), Some(3));
    }

    #[test]
    fn right_is_the_screens_right_when_the_camera_is_turned() {
        // half a turn: the map's west is on the screen's right
        let turned = |current| step_lock(HERE, std::f32::consts::PI, current, true, &FIELD);
        assert_eq!(turned(Some(2)), Some(1));
        assert_eq!(turned(Some(3)), Some(2));
    }

    #[test]
    fn one_out_of_reach_is_passed_over() {
        let far = [(1, (101.0, 100.0)), (2, (120.0, 100.0))];
        assert_eq!(step_lock(HERE, 0.0, Some(1), true, &far), Some(1));
    }

    fn entity(id: u32, entity_type: EntityType, job: u16) -> Entity {
        Entity::new(
            id,
            entity_type,
            job,
            1,
            1,
            0,
            0,
            0,
            0,
            0,
            0,
            100,
            100,
            0,
            150,
        )
    }

    #[test]
    fn enemies_are_what_can_be_attacked_players_the_other_players() {
        let map = MapProperties::from_kind(MapKind::Normal);
        let offered = |e: &Entity, kind| lock_candidate(e, kind, &map, Some(1));
        let poring = entity(10, EntityType::Monster, 1002);
        assert!(offered(&poring, LockKind::Enemies));
        assert!(!offered(&poring, LockKind::Players));
        let priest = entity(11, EntityType::Player, 8);
        assert!(!offered(&priest, LockKind::Enemies));
        assert!(offered(&priest, LockKind::Players));
        // on a PvP map another player is an enemy
        let pvp = MapProperties::from_kind(MapKind::FreePvp);
        assert!(lock_candidate(&priest, LockKind::Enemies, &pvp, Some(1)));
        // never the player
        assert!(!offered(
            &entity(1, EntityType::Player, 8),
            LockKind::Players
        ));
    }

    #[test]
    fn a_dead_one_loses_the_lock() {
        let mut poring = entity(10, EntityType::Monster, 1002);
        assert!(holds_lock(&poring, Some(1)));
        poring.set_state(EntityState::Dead);
        assert!(!holds_lock(&poring, Some(1)));
    }
}
