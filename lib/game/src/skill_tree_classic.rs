//! Where the Classic world's skill trees (rAthena's db/pre-re/skill_tree.yml) differ from the Renewal ones in
//! `skill_tree_tables`, for the jobs Classic has. Kept by hand: scripts/skill-tree.py reads Renewal only.
use crate::skill::SkillEnum;
use crate::skill_tree_tables::TreeEntry;

const fn entry(skill: SkillEnum, max_level: u8, requires: &'static [(SkillEnum, u8)]) -> TreeEntry {
    TreeEntry {
        skill,
        max_level,
        base_level: 0,
        job_level: 0,
        exclude: false,
        requires,
    }
}

/// (job, the skill's entry in its own tree): in place of the Renewal one, or new
#[rustfmt::skip]
pub(crate) static CHANGED: &[(u16, TreeEntry)] = &[
    (24, entry(SkillEnum::GsTripleaction, 1, &[(SkillEnum::GsGlittering, 1), (SkillEnum::GsChainaction, 10)])),
    (24, entry(SkillEnum::GsBullseye, 1, &[(SkillEnum::GsGlittering, 5), (SkillEnum::GsTracking, 10)])),
    (24, entry(SkillEnum::GsMadnesscancel, 1, &[(SkillEnum::GsGlittering, 4), (SkillEnum::GsGatlingfever, 10)])),
    (24, entry(SkillEnum::GsAdjustment, 1, &[(SkillEnum::GsGlittering, 4), (SkillEnum::GsDisarm, 5)])),
    (24, entry(SkillEnum::GsIncreasing, 1, &[(SkillEnum::GsGlittering, 2), (SkillEnum::GsSnakeeye, 10)])),
    (24, entry(SkillEnum::GsSpreadattack, 10, &[(SkillEnum::GsFullbuster, 5)])),
    (4008, entry(SkillEnum::LkAurablade, 5, &[(SkillEnum::SmBash, 5), (SkillEnum::SmMagnum, 5), (SkillEnum::SmTwohand, 5)])),
    (4008, entry(SkillEnum::LkSpiralpierce, 5, &[(SkillEnum::KnSpearmastery, 10), (SkillEnum::KnPierce, 5), (SkillEnum::KnSpearstab, 5), (SkillEnum::KnRiding, 1)])),
    (4008, entry(SkillEnum::LkJointbeat, 10, &[(SkillEnum::KnSpearmastery, 9), (SkillEnum::KnCavaliermastery, 3), (SkillEnum::LkHeadcrush, 3)])),
    (4009, entry(SkillEnum::PrSlowpoison, 4, &[(SkillEnum::PrStrecovery, 1)])),
    (4015, entry(SkillEnum::PaSacrifice, 5, &[(SkillEnum::SmEndure, 1), (SkillEnum::CrTrust, 5), (SkillEnum::CrDevotion, 3)])),
    (4016, entry(SkillEnum::ChTigerfist, 5, &[(SkillEnum::MoIronhand, 5), (SkillEnum::MoTripleattack, 5), (SkillEnum::MoCallspirits, 5), (SkillEnum::MoCombofinish, 3)])),
    (4016, entry(SkillEnum::ChSoulcollect, 1, &[(SkillEnum::MoCallspirits, 5), (SkillEnum::MoAbsorbspirits, 1), (SkillEnum::MoExplosionspirits, 5)])),
    (4017, entry(SkillEnum::PfMindbreaker, 5, &[(SkillEnum::MgSrecovery, 3), (SkillEnum::PfSoulburn, 1)])),
    (4018, entry(SkillEnum::StRejectsword, 5, &[(SkillEnum::RgStripweapon, 1)])),
    (4018, entry(SkillEnum::StFullstrip, 5, &[(SkillEnum::RgStripweapon, 5), (SkillEnum::RgStripshield, 5), (SkillEnum::RgStriparmor, 5), (SkillEnum::RgStriphelm, 5)])),
    (4019, entry(SkillEnum::CrCultivation, 2, &[])),
    (4020, entry(SkillEnum::CgArrowvulcan, 10, &[(SkillEnum::AcShower, 5), (SkillEnum::BaMusicalstrike, 1)])),
    (4020, entry(SkillEnum::CgMarionette, 1, &[(SkillEnum::AcConcentration, 5), (SkillEnum::BaMusicallesson, 5)])),
    (4020, entry(SkillEnum::CgLongingfreedom, 5, &[(SkillEnum::BaMusicallesson, 10), (SkillEnum::CgMarionette, 1)])),
    (4021, entry(SkillEnum::CgArrowvulcan, 10, &[(SkillEnum::AcShower, 5), (SkillEnum::DcThrowarrow, 1)])),
    (4021, entry(SkillEnum::CgMarionette, 1, &[(SkillEnum::AcConcentration, 5), (SkillEnum::DcDancinglesson, 5)])),
    (4021, entry(SkillEnum::CgLongingfreedom, 5, &[(SkillEnum::DcDancinglesson, 10), (SkillEnum::CgMarionette, 1)])),
    (4022, entry(SkillEnum::PaSacrifice, 5, &[(SkillEnum::SmEndure, 5), (SkillEnum::CrTrust, 5), (SkillEnum::CrDevotion, 3)])),
    (4045, entry(SkillEnum::AlCure, 1, &[])),
    (4049, entry(SkillEnum::SlSupernovice, 5, &[])),
    (4049, entry(SkillEnum::SlKaahi, 7, &[(SkillEnum::SlPriest, 1), (SkillEnum::SlCrusader, 1)])),
    (4049, entry(SkillEnum::SlKaupe, 3, &[(SkillEnum::SlRogue, 1)])),
    (4049, entry(SkillEnum::SlKaite, 7, &[(SkillEnum::SlWizard, 1)])),
];

/// (job, a skill its own tree only has in Renewal)
pub(crate) const RENEWAL_ONLY: &[(u16, SkillEnum)] = &[
    (4020, SkillEnum::CgSpecialsinger),
    (4021, SkillEnum::CgSpecialsinger),
    (4023, SkillEnum::WeCheerup),
];
