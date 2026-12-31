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
    Usable,
    Weapon,
    Armor,
    Headgear,
    Accessory,
    Shadow,
    Costume,
    Ammunition,
    Card,
    /// INT+3 and the like: put into gear, of no use in the bag
    Enchant,
    Pet,
    Etc,
}

impl ItemKind {
    fn from_letter(letter: &str) -> Self {
        match letter {
            "u" => Self::Usable,
            "w" => Self::Weapon,
            "a" => Self::Armor,
            "h" => Self::Headgear,
            "r" => Self::Accessory,
            "s" => Self::Shadow,
            "o" => Self::Costume,
            "m" => Self::Ammunition,
            "c" => Self::Card,
            "n" => Self::Enchant,
            "p" => Self::Pet,
            _ => Self::Etc,
        }
    }

    pub fn item_type(self) -> ItemType {
        match self {
            Self::Usable => ItemType::Usable,
            Self::Weapon => ItemType::Weapon,
            Self::Armor | Self::Headgear | Self::Accessory | Self::Costume => ItemType::Armor,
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
            Self::Usable | Self::Ammunition | Self::Card | Self::Enchant | Self::Etc => MOST_ITEMS,
            _ => MOST_GEAR,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogItem {
    pub id: u32,
    pub kind: ItemKind,
    pub refinable: bool,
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
        let items = lines("item", era).filter_map(|mut f| {
            Some(CatalogItem {
                id: f.next()?.parse().ok()?,
                kind: ItemKind::from_letter(f.next()?),
                refinable: f.next()? == "+",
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
            assert_eq!(
                (glasses.kind, glasses.refinable),
                (ItemKind::Headgear, false)
            );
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
