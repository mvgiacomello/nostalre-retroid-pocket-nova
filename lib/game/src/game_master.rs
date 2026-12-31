//! What the menu's Game Master page offers, and the server commands behind it. The lists are the server's own
//! (`data/game_master.tsv`, written by the launcher's `scripts/game-master.py`): the game files know items no server
//! has. The server takes the commands from a GM's account alone.
use crate::era::Era;
use crate::item::{Item, ItemType};

const LISTS: &str = include_str!("../data/game_master.tsv");

/// The most of a stack one command asks for (rAthena's `MAX_AMOUNT`)
pub const MOST_ITEMS: i32 = 30_000;
/// Of what does not stack each takes a slot of the bag
pub const MOST_GEAR: i32 = 10;
/// Under the server's own limit (`atcommand_spawn_quantity_limit`): more than this no handheld draws well
pub const MOST_MONSTERS: i32 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Weapon,
    Gear,
    Card,
    Usable,
    /// What gives other items
    Box,
    Ammunition,
    Costume,
    Shadow,
    Pet,
    Etc,
    /// INT+3 and the like: put into gear, of no use in the bag
    Enchant,
}

impl ItemKind {
    pub fn item_type(self) -> ItemType {
        match self {
            Self::Usable | Self::Box => ItemType::Usable,
            Self::Weapon => ItemType::Weapon,
            Self::Gear | Self::Costume => ItemType::Armor,
            Self::Shadow => ItemType::ShadowGear,
            Self::Ammunition => ItemType::Ammo,
            Self::Card | Self::Enchant => ItemType::Card,
            Self::Pet => ItemType::PetEgg,
            Self::Etc => ItemType::Etc,
        }
    }

    /// How many one command may ask for
    pub fn most(self) -> i32 {
        match self {
            Self::Weapon | Self::Gear | Self::Costume | Self::Shadow | Self::Pet => MOST_GEAR,
            _ => MOST_ITEMS,
        }
    }
}

/// A sort of items within a kind: the lists' word for it, and the player's
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shelf {
    word: &'static str,
    pub kind: ItemKind,
    pub label: &'static str,
}

impl Shelf {
    const fn new(word: &'static str, kind: ItemKind, label: &'static str) -> Self {
        Self { word, kind, label }
    }
}

/// Every sort there is but the enchants, those of a kind together
#[rustfmt::skip]
pub const SHELVES: [Shelf; 92] = [
    Shelf::new("weapon-dagger", ItemKind::Weapon, "Daggers"),
    Shelf::new("weapon-1hsword", ItemKind::Weapon, "Swords"),
    Shelf::new("weapon-2hsword", ItemKind::Weapon, "Two-handed swords"),
    Shelf::new("weapon-1hspear", ItemKind::Weapon, "Spears"),
    Shelf::new("weapon-2hspear", ItemKind::Weapon, "Two-handed spears"),
    Shelf::new("weapon-1haxe", ItemKind::Weapon, "Axes"),
    Shelf::new("weapon-2haxe", ItemKind::Weapon, "Two-handed axes"),
    Shelf::new("weapon-mace", ItemKind::Weapon, "Maces"),
    Shelf::new("weapon-staff", ItemKind::Weapon, "Staves"),
    Shelf::new("weapon-2hstaff", ItemKind::Weapon, "Two-handed staves"),
    Shelf::new("weapon-bow", ItemKind::Weapon, "Bows"),
    Shelf::new("weapon-katar", ItemKind::Weapon, "Katars"),
    Shelf::new("weapon-knuckle", ItemKind::Weapon, "Knuckles"),
    Shelf::new("weapon-book", ItemKind::Weapon, "Books"),
    Shelf::new("weapon-musical", ItemKind::Weapon, "Instruments"),
    Shelf::new("weapon-whip", ItemKind::Weapon, "Whips"),
    Shelf::new("weapon-huuma", ItemKind::Weapon, "Huuma shuriken"),
    Shelf::new("weapon-revolver", ItemKind::Weapon, "Revolvers"),
    Shelf::new("weapon-rifle", ItemKind::Weapon, "Rifles"),
    Shelf::new("weapon-gatling", ItemKind::Weapon, "Gatling guns"),
    Shelf::new("weapon-shotgun", ItemKind::Weapon, "Shotguns"),
    Shelf::new("weapon-grenade", ItemKind::Weapon, "Grenade launchers"),
    Shelf::new("armor-head-top", ItemKind::Gear, "Headgear, upper"),
    Shelf::new("armor-head-mid", ItemKind::Gear, "Headgear, middle"),
    Shelf::new("armor-head-low", ItemKind::Gear, "Headgear, lower"),
    Shelf::new("armor-head-several", ItemKind::Gear, "Headgear, several places"),
    Shelf::new("armor-armor", ItemKind::Gear, "Armour"),
    Shelf::new("armor-shield", ItemKind::Gear, "Shields"),
    Shelf::new("armor-garment", ItemKind::Gear, "Garments"),
    Shelf::new("armor-shoes", ItemKind::Gear, "Shoes"),
    Shelf::new("armor-accessory", ItemKind::Gear, "Accessories"),
    Shelf::new("armor-accessory-right", ItemKind::Gear, "Accessories, right only"),
    Shelf::new("armor-accessory-left", ItemKind::Gear, "Accessories, left only"),
    Shelf::new("card-weapon", ItemKind::Card, "For weapons"),
    Shelf::new("card-head", ItemKind::Card, "For headgear"),
    Shelf::new("card-armor", ItemKind::Card, "For armour"),
    Shelf::new("card-shield", ItemKind::Card, "For shields"),
    Shelf::new("card-garment", ItemKind::Card, "For garments"),
    Shelf::new("card-shoes", ItemKind::Card, "For shoes"),
    Shelf::new("card-accessory", ItemKind::Card, "For accessories"),
    Shelf::new("card-accessory-right", ItemKind::Card, "For right accessories"),
    Shelf::new("card-accessory-left", ItemKind::Card, "For left accessories"),
    Shelf::new("card-any", ItemKind::Card, "For any gear"),
    Shelf::new("use-hp", ItemKind::Usable, "HP potions"),
    Shelf::new("use-sp", ItemKind::Usable, "Mana: restores SP"),
    Shelf::new("use-hpsp", ItemKind::Usable, "Restores HP and SP"),
    Shelf::new("use-food", ItemKind::Usable, "Food: restores HP"),
    Shelf::new("use-statfood", ItemKind::Usable, "Food: raises stats"),
    Shelf::new("use-battle", ItemKind::Usable, "Speed and attack potions"),
    Shelf::new("use-element", ItemKind::Usable, "Elements and resistance"),
    Shelf::new("use-cure", ItemKind::Usable, "Cures"),
    Shelf::new("use-buff", ItemKind::Usable, "Other boosts"),
    Shelf::new("use-boost", ItemKind::Usable, "More experience and drops"),
    Shelf::new("use-scroll", ItemKind::Usable, "Scrolls"),
    Shelf::new("use-skill", ItemKind::Usable, "Casts a skill"),
    Shelf::new("use-travel", ItemKind::Usable, "Wings and travel"),
    Shelf::new("use-summon", ItemKind::Usable, "Summons monsters"),
    Shelf::new("use-mercenary", ItemKind::Usable, "Mercenaries"),
    Shelf::new("use-taming", ItemKind::Usable, "Pet taming"),
    Shelf::new("use-transform", ItemKind::Usable, "Transformations"),
    Shelf::new("use-upgrade", ItemKind::Usable, "Upgrades and enchants"),
    Shelf::new("use-other", ItemKind::Usable, "Others"),
    Shelf::new("box-potion", ItemKind::Box, "Potions and food"),
    Shelf::new("box-ammo", ItemKind::Box, "Ammunition"),
    Shelf::new("box-card", ItemKind::Box, "Cards"),
    Shelf::new("box-costume", ItemKind::Box, "Costumes"),
    Shelf::new("box-shadow", ItemKind::Box, "Shadow gear"),
    Shelf::new("box-pet", ItemKind::Box, "Pet eggs"),
    Shelf::new("box-rent", ItemKind::Box, "Rented gear"),
    Shelf::new("box-other", ItemKind::Box, "Others"),
    Shelf::new("ammo-arrow", ItemKind::Ammunition, "Arrows"),
    Shelf::new("ammo-bullet", ItemKind::Ammunition, "Bullets"),
    Shelf::new("ammo-grenade", ItemKind::Ammunition, "Grenades"),
    Shelf::new("ammo-cannonball", ItemKind::Ammunition, "Cannonballs"),
    Shelf::new("ammo-shuriken", ItemKind::Ammunition, "Shuriken"),
    Shelf::new("ammo-kunai", ItemKind::Ammunition, "Kunai"),
    Shelf::new("ammo-dagger", ItemKind::Ammunition, "Throwing daggers"),
    Shelf::new("ammo-throwweapon", ItemKind::Ammunition, "Things to throw"),
    Shelf::new("costume-head-top", ItemKind::Costume, "Headgear, upper"),
    Shelf::new("costume-head-mid", ItemKind::Costume, "Headgear, middle"),
    Shelf::new("costume-head-low", ItemKind::Costume, "Headgear, lower"),
    Shelf::new("costume-head-several", ItemKind::Costume, "Headgear, several places"),
    Shelf::new("costume-garment", ItemKind::Costume, "Garments"),
    Shelf::new("shadow-weapon", ItemKind::Shadow, "Weapons"),
    Shelf::new("shadow-shield", ItemKind::Shadow, "Shields"),
    Shelf::new("shadow-armor", ItemKind::Shadow, "Armour"),
    Shelf::new("shadow-shoes", ItemKind::Shadow, "Shoes"),
    Shelf::new("shadow-right-accessory", ItemKind::Shadow, "Earrings"),
    Shelf::new("shadow-left-accessory", ItemKind::Shadow, "Pendants"),
    Shelf::new("pet-egg", ItemKind::Pet, "Eggs"),
    Shelf::new("pet-gear", ItemKind::Pet, "Pet gear"),
    Shelf::new("etc", ItemKind::Etc, "Others"),
];

/// Who an item is for, as the server's item database has it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Who {
    jobs: u32,
    tiers: u8,
    pub least_level: u16,
    /// 0 is no limit
    pub most_level: u16,
    sex: Option<u8>,
}

impl Who {
    const EVERYBODY: Self = Self {
        jobs: u32::MAX,
        tiers: u8::MAX,
        least_level: 0,
        most_level: 0,
        sex: None,
    };

    /// `jobs/tiers/least/most/sex`, or `-`
    fn parse(text: &str) -> Option<Self> {
        if text == "-" {
            return Some(Self::EVERYBODY);
        }
        let mut f = text.split('/');
        Some(Self {
            jobs: u32::from_str_radix(f.next()?, 16).ok()?,
            tiers: u8::from_str_radix(f.next()?, 16).ok()?,
            least_level: f.next()?.parse().ok()?,
            most_level: f.next()?.parse().ok()?,
            sex: match f.next()? {
                "f" => Some(0),
                "m" => Some(1),
                _ => None,
            },
        })
    }

    /// As the server decides it (`pc_isequip`, `pc_isUseitem`)
    pub fn fit(&self, me: &Wearer) -> Fit {
        let class = me
            .job
            .is_none_or(|(job, tier)| self.jobs >> job & 1 == 1 && self.tiers >> tier & 1 == 1);
        if !class || self.sex.is_some_and(|sex| sex != me.sex) {
            return Fit::Never;
        }
        let low = me.level < self.least_level;
        if low || (self.most_level > 0 && me.level > self.most_level) {
            return Fit::Level;
        }
        Fit::Now
    }
}

/// Whether a character can use an item
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    Now,
    /// It is for the class, at another level
    Level,
    Never,
}

/// The character an item is measured against
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wearer {
    /// The bits of its job and tier; none for a job the server's list does not have, which nothing is kept from
    job: Option<(u8, u8)>,
    level: u16,
    /// As the server counts: 0 is female
    sex: u8,
}

impl Wearer {
    pub fn new(era: Era, job: u16, level: u16, sex: u8) -> Self {
        let bits = lines("job", era).find_map(|mut f| {
            let own = f.next()?.parse() == Ok(job);
            let bits = (f.next()?.parse().ok()?, f.next()?.parse().ok()?);
            own.then_some(bits)
        });
        Self {
            job: bits,
            level: level.max(1),
            sex,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogItem {
    pub id: u32,
    pub kind: ItemKind,
    /// Its place in [`SHELVES`]; an enchant has none
    pub shelf: Option<usize>,
    pub refinable: bool,
    pub who: Who,
    /// rAthena's name for it, in English
    pub name: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    Normal,
    Boss,
    Mvp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogMonster {
    pub id: u32,
    pub level: u16,
    pub rank: Rank,
    pub name: &'static str,
}

/// An era's items and monsters, by id
#[derive(Debug, Default)]
pub struct Catalog {
    pub items: Vec<CatalogItem>,
    pub monsters: Vec<CatalogMonster>,
}

/// The lines of one kind (`item`, `monster`, `map`) an era has: their fields after the era
fn lines(word: &'static str, era: Era) -> impl Iterator<Item = std::str::Split<'static, char>> {
    let own = match era {
        Era::Renewal => "r",
        Era::Classic => "c",
    };
    LISTS.lines().filter_map(move |line| {
        let mut fields = line.split('\t');
        let here =
            fields.next() == Some(word) && fields.next().is_some_and(|e| e == "b" || e == own);
        here.then_some(fields)
    })
}

impl Catalog {
    pub fn new(era: Era) -> Self {
        let shelves = SHELVES.iter().enumerate();
        let shelves: std::collections::HashMap<_, _> =
            shelves.map(|(i, shelf)| (shelf.word, i)).collect();
        let items = lines("item", era).filter_map(|mut f| {
            let id = f.next()?.parse().ok()?;
            let word = f.next()?;
            let shelf = shelves.get(word).copied();
            Some(CatalogItem {
                id,
                kind: match shelf {
                    Some(shelf) => SHELVES[shelf].kind,
                    None if word == "enchant" => ItemKind::Enchant,
                    None => ItemKind::Etc,
                },
                shelf,
                refinable: f.next()? == "+",
                who: Who::parse(f.next()?)?,
                name: f.next()?,
            })
        });
        let monsters = lines("monster", era).filter_map(|mut f| {
            Some(CatalogMonster {
                id: f.next()?.parse().ok()?,
                level: f.next()?.parse().ok()?,
                rank: match f.next()? {
                    "m" => Rank::Mvp,
                    "b" => Rank::Boss,
                    _ => Rank::Normal,
                },
                name: f.next()?,
            })
        });
        Self {
            items: items.collect(),
            monsters: monsters.collect(),
        }
    }

    pub fn item(&self, id: u32) -> Option<&CatalogItem> {
        let at = self.items.binary_search_by_key(&id, |i| i.id).ok()?;
        Some(&self.items[at])
    }
}

/// The ids of an era's items
pub fn item_ids(era: Era) -> impl Iterator<Item = u32> {
    lines("item", era).filter_map(|mut f| f.next()?.parse().ok())
}

/// The maps an era's server has, by name
pub fn maps(era: Era) -> impl Iterator<Item = &'static str> {
    lines("map", era).filter_map(|mut f| f.next())
}

/// How far the server refines (`MAX_REFINE`)
pub fn most_refine(era: Era) -> i32 {
    match era {
        Era::Renewal => 20,
        Era::Classic => 10,
    }
}

/// The stat an enchant raises and by how much, from its name in rAthena's data: "INT+3", "Int + 3"
pub fn stat_enchant(name: &str) -> Option<(usize, u32)> {
    const STATS: [&str; 6] = ["STR", "AGI", "VIT", "INT", "DEX", "LUK"];
    let (stat, amount) = name.split_once('+')?;
    let stat = STATS
        .iter()
        .position(|s| s.eq_ignore_ascii_case(stat.trim()))?;
    Some((stat, amount.trim().parse().ok()?))
}

/// A worn item an enchant can go into: not one with its maker's name in the card slots
pub fn takes_enchants(item: &Item) -> bool {
    const CARD0_PET: u32 = 0x0100;
    !item.is_ammunition()
        && !matches!(
            item.slot[0],
            crate::item::CARD0_FORGE | crate::item::CARD0_CREATE | CARD0_PET
        )
}

pub fn give(item_id: u32, count: i32) -> String {
    format!("@item {item_id} {count}")
}

/// `worn`: where the item is worn (`Item::wear_state`)
pub fn refine(worn: u32, level: i32) -> String {
    format!("@gearrefine {worn} {level}")
}

/// `slot` from 0; `enchant_id` 0 takes out what is in it
pub fn enchant(worn: u32, slot: usize, enchant_id: u32) -> String {
    format!("@gearenchant {worn} {} {enchant_id}", slot + 1)
}

pub fn warp(map: &str) -> String {
    format!("@warp {map} 0 0")
}

pub fn spawn(monster_id: u32, count: i32) -> String {
    format!("@monster {monster_id} {count}")
}

pub fn base_levels(count: i32) -> String {
    format!("@baselevelup {count}")
}

pub fn job_levels(count: i32) -> String {
    format!("@joblevelup {count}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_era_has_its_own_things() {
        let (renewal, classic) = (Catalog::new(Era::Renewal), Catalog::new(Era::Classic));
        assert!(renewal.items.len() > 25_000 && classic.items.len() > 5_000);
        for catalog in [&renewal, &classic] {
            assert!(catalog.items.is_sorted_by_key(|i| i.id));
            let knife = catalog.item(1201).unwrap();
            assert_eq!(
                (knife.kind, knife.refinable, knife.name),
                (ItemKind::Weapon, true, "Knife")
            );
            let glasses = catalog.item(2201).unwrap();
            assert_eq!((glasses.kind, glasses.refinable), (ItemKind::Gear, false));
            assert_eq!(catalog.item(4712).unwrap().kind, ItemKind::Enchant);
            assert_eq!(catalog.item(4001).unwrap().kind, ItemKind::Card);
        }
        // the Booster Call is Renewal's
        assert!(renewal.item(100337).is_some() && classic.item(100337).is_none());
        let level = |c: &Catalog| c.monsters.iter().find(|m| m.id == 1201).unwrap().level;
        assert_eq!((level(&renewal), level(&classic)), (98, 71));
        let baphomet = renewal.monsters.iter().find(|m| m.id == 1039).unwrap();
        assert_eq!(baphomet.rank, Rank::Mvp);
        // the server does not spawn an Emperium
        assert!(renewal.monsters.iter().all(|m| m.id != 1288));
        assert!(maps(Era::Classic).any(|m| m == "prontera"));
    }

    #[test]
    fn every_item_is_on_a_shelf_and_no_shelf_is_empty() {
        let (renewal, classic) = (Catalog::new(Era::Renewal), Catalog::new(Era::Classic));
        let mut held = [0; SHELVES.len()];
        for item in renewal.items.iter().chain(&classic.items) {
            match item.shelf {
                Some(shelf) => held[shelf] += 1,
                None => assert_eq!(item.kind, ItemKind::Enchant, "{}", item.name),
            }
        }
        for (shelf, count) in SHELVES.iter().zip(held) {
            assert!(count > 0, "{}", shelf.word);
        }
        // the page shows each kind's as one row of neighbours
        let mut kinds: Vec<ItemKind> = SHELVES.iter().map(|s| s.kind).collect();
        kinds.dedup();
        let unique: std::collections::HashSet<_> = kinds.iter().collect();
        assert_eq!(unique.len(), kinds.len());
        for (id, word) in [
            (1201, "weapon-dagger"),
            (1250, "weapon-katar"),
            (2101, "armor-shield"),
            (2401, "armor-shoes"),
            (4001, "card-armor"),
            (501, "use-hp"),
            (505, "use-sp"),
            (601, "use-travel"),
            (603, "box-other"),
            (619, "use-taming"),
        ] {
            let shelf = classic.item(id).unwrap().shelf.unwrap();
            assert_eq!(SHELVES[shelf].word, word, "{id}");
        }
    }

    #[test]
    fn an_item_fits_whom_the_server_lets_wear_it() {
        let (novice, assassin, cross) = (0, 12, 4013);
        let (guillotine_t, shadow_cross) = (4065, 4254);
        let catalog = Catalog::new(Era::Renewal);
        let fit = |id: u32, job: u16, level: u16, sex: u8| {
            let me = Wearer::new(Era::Renewal, job, level, sex);
            catalog.item(id).unwrap().who.fit(&me)
        };
        // a Jur is an Assassin's from level 18, and every later class's of theirs
        assert_eq!(fit(1250, novice, 99, 1), Fit::Never);
        assert_eq!(fit(1250, assassin, 17, 1), Fit::Level);
        for job in [assassin, cross, guillotine_t, shadow_cross] {
            assert_eq!(fit(1250, job, 18, 1), Fit::Now, "{job}");
        }
        // a Thanos Katar is for the third jobs on
        assert_eq!(fit(28000, cross, 175, 1), Fit::Never);
        assert_eq!(fit(28000, guillotine_t, 120, 1), Fit::Now);
        // a Red Potion is anybody's, also at level 0, before the server has told it
        assert_eq!(fit(501, novice, 0, 0), Fit::Now);
        // a job the server's list does not have is kept from nothing
        assert_eq!(fit(1250, 65_000, 99, 1), Fit::Now);
        let womens = catalog.items.iter().find(|i| i.who.sex == Some(0)).unwrap();
        let man = Wearer {
            job: None,
            level: 200,
            sex: 1,
        };
        assert_eq!(womens.who.fit(&man), Fit::Never);
        assert_ne!(womens.who.fit(&Wearer { sex: 0, ..man }), Fit::Never);
    }

    #[test]
    fn an_enchants_stat_is_read_from_its_name() {
        assert_eq!(stat_enchant("INT+3"), Some((3, 3)));
        assert_eq!(stat_enchant("Luk + 2"), Some((5, 2)));
        assert_eq!(stat_enchant("ATK+2%"), None);
        assert_eq!(stat_enchant("Sharp1"), None);
        let catalog = Catalog::new(Era::Classic);
        let stats = catalog.items.iter().filter(|i| i.kind == ItemKind::Enchant);
        assert!(stats.filter(|i| stat_enchant(i.name).is_some()).count() >= 60);
    }

    #[test]
    fn a_makers_name_leaves_no_room_for_an_enchant() {
        let data = crate::data_table::DataTable::new();
        let mut item = Item::from_tables(1201, ItemType::Weapon, &data);
        assert!(takes_enchants(&item));
        item.slot[0] = crate::item::CARD0_FORGE;
        assert!(!takes_enchants(&item));
    }

    #[test]
    fn the_commands_are_as_the_server_reads_them() {
        assert_eq!(give(501, 3), "@item 501 3");
        assert_eq!(refine(2, 7), "@gearrefine 2 7");
        assert_eq!(enchant(2, 3, 4712), "@gearenchant 2 4 4712");
        assert_eq!(warp("prontera"), "@warp prontera 0 0");
        assert_eq!(spawn(1002, 5), "@monster 1002 5");
        assert_eq!(base_levels(10), "@baselevelup 10");
        assert_eq!(job_levels(10), "@joblevelup 10");
    }
}
