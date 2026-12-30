//! A job's skill tree as rAthena merges it (`SkillTreeDatabase::loadingFinished`): the job's own skills, then
//! those of the jobs it inherits that it does not list itself (a later inheritance replacing an earlier one, an
//! excluded skill not passed on), skills at level 0 dropped.
use crate::era::Era;
use crate::skill::SkillEnum;
use crate::skill_tree_classic::{CHANGED, RENEWAL_ONLY};
pub use crate::skill_tree_tables::TreeEntry;
use crate::skill_tree_tables::inherits;

/// A skill of the merged tree, and the job whose page it goes on: the first job in the line that has it, so a
/// skill a later job lists again (Rune Knight T's Berserk) stays with the job that brought it
pub struct TreeSkill {
    pub entry: &'static TreeEntry,
    pub page: u16,
}

/// `job`'s own tree in `era`: the generated Renewal one, with Classic's differences
fn own_tree(job: u16, era: Era) -> Vec<&'static TreeEntry> {
    let mut entries: Vec<_> = crate::skill_tree_tables::own_tree(job).iter().collect();
    if era == Era::Classic {
        entries.retain(|e| !RENEWAL_ONLY.contains(&(job, e.skill)));
        for (_, entry) in CHANGED.iter().filter(|(j, _)| *j == job) {
            match entries.iter_mut().find(|e| e.skill == entry.skill) {
                Some(slot) => *slot = entry,
                None => entries.push(entry),
            }
        }
    }
    entries
}

pub fn tree(job: u16, era: Era) -> Vec<TreeSkill> {
    let own = own_tree(job, era);
    let mut entries = own.clone();
    for &from in inherits(job) {
        for entry in own_tree(from, era).into_iter().filter(|e| !e.exclude) {
            if own.iter().any(|o| o.skill == entry.skill) {
                continue;
            }
            match entries.iter_mut().find(|e| e.skill == entry.skill) {
                Some(slot) => *slot = entry,
                None => entries.push(entry),
            }
        }
    }
    entries
        .into_iter()
        .filter(|e| e.max_level > 0)
        .map(|entry| TreeSkill {
            entry,
            page: page_of(job, entry.skill, era),
        })
        .collect()
}

/// The pages of `job`'s merged `skills` (`tree`), earliest job first: the inherited jobs and the job itself,
/// those with a skill
pub fn pages(job: u16, skills: &[TreeSkill]) -> Vec<u16> {
    inherits(job)
        .iter()
        .copied()
        .chain(std::iter::once(job))
        .filter(|&p| skills.iter().any(|s| s.page == p))
        .collect()
}

/// The first job in the line that passes `skill` on: one that excludes it or lists it at level 0 does not
fn page_of(job: u16, skill: SkillEnum, era: Era) -> u16 {
    inherits(job)
        .iter()
        .copied()
        .find(|&from| {
            own_tree(from, era)
                .iter()
                .any(|e| e.skill == skill && !e.exclude && e.max_level > 0)
        })
        .unwrap_or(job)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNIGHT: u16 = 7;
    const SWORDMAN: u16 = 1;
    const LORD_KNIGHT: u16 = 4008;
    const RUNE_KNIGHT_T: u16 = 4060;

    fn find(job: u16, skill: SkillEnum) -> Option<TreeSkill> {
        tree(job, Era::Renewal)
            .into_iter()
            .find(|s| s.entry.skill == skill)
    }

    #[test]
    fn a_knight_has_the_swordman_skills_on_their_page() {
        let bash = find(KNIGHT, SkillEnum::SmBash).unwrap();
        assert_eq!(bash.page, SWORDMAN);
        let bowling = find(KNIGHT, SkillEnum::KnBowlingbash).unwrap();
        assert_eq!(bowling.page, KNIGHT);
        assert!(bowling.entry.requires.contains(&(SkillEnum::SmBash, 10)));
        assert_eq!(
            pages(KNIGHT, &tree(KNIGHT, Era::Renewal)),
            [0, SWORDMAN, KNIGHT]
        );
    }

    #[test]
    fn classic_has_its_own_skills_and_needs() {
        let find = |job, skill, era| tree(job, era).into_iter().find(|s| s.entry.skill == skill);
        let (creator, clown, high_priest) = (4019, 4020, 4009);
        for (job, skill) in [
            (creator, SkillEnum::CrCultivation),
            (clown, SkillEnum::CgLongingfreedom),
        ] {
            assert_eq!(find(job, skill, Era::Classic).unwrap().page, job);
            assert!(find(job, skill, Era::Renewal).is_none());
        }
        assert!(find(clown, SkillEnum::CgSpecialsinger, Era::Classic).is_none());
        assert!(find(clown, SkillEnum::CgSpecialsinger, Era::Renewal).is_some());
        let poison = find(high_priest, SkillEnum::PrSlowpoison, Era::Classic).unwrap();
        assert_eq!(poison.entry.requires, [(SkillEnum::PrStrecovery, 1)]);
        // the rest of the line stays
        let (a, b) = (tree(clown, Era::Classic), tree(clown, Era::Renewal));
        assert_eq!(a.len(), b.len());
        assert_eq!(pages(clown, &a), pages(clown, &b));
    }

    #[test]
    fn classics_differences_are_differences() {
        for (job, entry) in CHANGED {
            let renewal = crate::skill_tree_tables::own_tree(*job)
                .iter()
                .find(|e| e.skill == entry.skill);
            assert!(
                renewal.is_none_or(|r| {
                    r.requires != entry.requires || r.max_level != entry.max_level
                }),
                "{job} {:?}: the same in both",
                entry.skill
            );
        }
        for &(job, skill) in RENEWAL_ONLY {
            let own = crate::skill_tree_tables::own_tree(job);
            assert!(own.iter().any(|e| e.skill == skill), "{job} {skill:?}");
        }
    }

    #[test]
    fn an_excluded_skill_is_not_passed_on() {
        assert!(find(0, SkillEnum::NvTrickdead).is_some());
        assert!(find(SWORDMAN, SkillEnum::NvTrickdead).is_none());
        // High Novice lists it itself; Novice, which excludes it, does not bring it
        let high_novice = 4001;
        assert_eq!(
            find(high_novice, SkillEnum::NvTrickdead).unwrap().page,
            high_novice
        );
    }

    #[test]
    fn a_skill_listed_again_takes_the_later_rule_and_keeps_its_page() {
        let lk = find(LORD_KNIGHT, SkillEnum::LkBerserk).unwrap();
        assert_eq!(lk.entry.job_level, 50);
        let rk = find(RUNE_KNIGHT_T, SkillEnum::LkBerserk).unwrap();
        assert_eq!(rk.entry.job_level, 0);
        assert_eq!(rk.page, LORD_KNIGHT);
    }
}
