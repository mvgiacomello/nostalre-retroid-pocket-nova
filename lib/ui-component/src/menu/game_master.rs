//! Game Master, on a GM's account alone: any item, upgrades and enchants for what is worn, any map, any monster,
//! levels. Each is a server command (`nostalre_game::game_master`), sent past the chat window; what came of it shows in
//! the rows, which read the character. A warp and a spawn close the menu, so their effect shows.
//!
//! The long lists have kinds (left and right) and a search (X). The items' are opened from a list of them and of their
//! sorts, and hold what the character can use until Y widens them. Escape steps back: out of the search, a question,
//! a worn item's slots, a kind.
use super::frame::{self, COLUMN_GAP, Hint, Key, Keys, ROW_H, ROW_TEXT, TABS_H, Textures};
use super::item_detail::{ItemDetail, display_name, item_row};
use super::party::field;
use super::{ACTION_BASE_ID, ROW_BASE_ID};
use crate::BuildCtx;
use crate::helper::format::format_thousands;
use crate::hud::style;
use nostalre_game::character::{Character, job_class_name};
use nostalre_game::data_table::DataTable;
use nostalre_game::era::Era;
use nostalre_game::event::GameEvent;
use nostalre_game::game_master::{
    self as gm, Catalog, CatalogItem, Fit, ItemKind, Rank, SHELVES, Wearer, Who,
};
use nostalre_game::item::{Item, ItemType};
use nostalre_ui::frame::{UiFrame, WidgetId};
use nostalre_ui::rect::Rect;
use nostalre_ui::text_input::TextInput;
use std::collections::HashSet;
use std::ops::Range;

const LIST_SHARE: f32 = 0.52;
const SEARCH_MAX: usize = 23;
const KIND_W: f32 = 220.0;
const ARROW_W: f32 = 28.0;
/// The most levels one command gives: past any job's last
const MOST_LEVELS: i32 = 300;
/// An empty card slot (rAthena's `card[i]` reads 0; kRO also marks 0xffff)
const SLOT_EMPTY: [u32; 2] = [0, 0xffff];
/// How long a worn item being changed may be unworn; after that it was taken off
const UNWORN_FRAMES: u8 = 30;
const NOTHING_WORN: &str = "You wear nothing. Put the item on first, on the Equipment page.";
const NOTHING_FOUND: &str = "Nothing of this name here.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Items,
    Upgrade,
    Enchant,
    Warp,
    Monsters,
    Levels,
}

const TABS: [(Tab, &str); 6] = [
    (Tab::Items, "Items"),
    (Tab::Upgrade, "Upgrade"),
    (Tab::Enchant, "Enchant"),
    (Tab::Warp, "Warp"),
    (Tab::Monsters, "Monsters"),
    (Tab::Levels, "Levels"),
];

/// The kinds of items as the page lists them; their sorts are `gm::SHELVES`'
const ITEM_KINDS: [(&str, ItemKind); 10] = [
    ("Weapons", ItemKind::Weapon),
    ("Gear", ItemKind::Gear),
    ("Cards", ItemKind::Card),
    ("Consumables", ItemKind::Usable),
    ("Boxes and packages", ItemKind::Box),
    ("Ammunition", ItemKind::Ammunition),
    ("Costumes", ItemKind::Costume),
    ("Shadow gear", ItemKind::Shadow),
    ("Pets", ItemKind::Pet),
    ("Materials and others", ItemKind::Etc),
];
/// After `stat_enchant`'s stats, what else an enchant can do
const ENCHANT_KINDS: [&str; 7] = ["STR", "AGI", "VIT", "INT", "DEX", "LUK", "Other"];
const MAP_KINDS: [&str; 4] = ["Towns, indoors", "Fields", "Dungeons", "Instances"];
const MONSTER_KINDS: [&str; 3] = ["Normal", "Bosses", "MVPs"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Base,
    BaseTop,
    Job,
    JobTop,
}

const LEVELS: [(Level, &str, &str); 4] = [
    (
        Level::Base,
        "Base levels…",
        "Base levels, with their status points.",
    ),
    (
        Level::BaseTop,
        "Base level, to the highest",
        "Every base level your job has.",
    ),
    (
        Level::Job,
        "Job levels…",
        "Job levels, with their skill points.",
    ),
    (
        Level::JobTop,
        "Job level, to the highest",
        "Every job level your job has.",
    ),
];

/// One thing of a long list
struct Entry {
    id: u32,
    name: String,
    note: String,
    /// Its place in the list's kinds
    kind: usize,
    /// What the search looks in, lowercase
    find: String,
    item_type: ItemType,
    /// Whom an item is for, and whether that is this character
    who: Option<Who>,
    fit: Fit,
    /// The game files have a picture of it
    pictured: bool,
}

/// How much of a list is shown
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// What the character can use now
    Now,
    /// What its class can use at any level
    Class,
    /// Also what is another class's, and what has no picture
    All,
}

impl Reach {
    fn next(self) -> Self {
        match self {
            Self::Now => Self::Class,
            Self::Class => Self::All,
            Self::All => Self::Now,
        }
    }

    fn has(self, e: &Entry) -> bool {
        match self {
            Self::Now => e.pictured && e.fit == Fit::Now,
            Self::Class => e.pictured && e.fit <= Fit::Level,
            Self::All => true,
        }
    }

    /// The key that goes on to the next one
    fn hint(self) -> Hint {
        let label = match self {
            Self::Now => "any level",
            Self::Class => "show all",
            Self::All => "only mine",
        };
        Hint::tap("Del", label, Key::Remove)
    }
}

/// A part of a long list: the entries' kinds it holds
struct Kind {
    label: &'static str,
    holds: Range<usize>,
}

/// A long list: its kind and search, and what they leave of it
struct Browser {
    entries: Vec<Entry>,
    /// The first is all
    kinds: Vec<Kind>,
    kind: usize,
    /// The kinds left and right go through
    turns: Vec<usize>,
    reach: Reach,
    /// How many entries of each entry's kind the reach has
    counts: Vec<usize>,
    /// How many the search finds beyond the reach
    beyond: usize,
    query: String,
    typing: Option<TextInput>,
    shown: Vec<usize>,
    picked: usize,
    offset: usize,
}

impl Browser {
    /// A list with a kind for each of the labels
    fn new(entries: Vec<Entry>, labels: impl IntoIterator<Item = &'static str>) -> Self {
        let labels = labels.into_iter().enumerate();
        let kinds = labels.map(|(i, label)| Kind {
            label,
            holds: i..i + 1,
        });
        Self::of_kinds(entries, kinds.collect(), Reach::All)
    }

    fn of_kinds(entries: Vec<Entry>, mut kinds: Vec<Kind>, reach: Reach) -> Self {
        let len = kinds.iter().map(|k| k.holds.end).max().unwrap_or(0);
        kinds.insert(
            0,
            Kind {
                label: "All",
                holds: 0..len,
            },
        );
        let mut list = Self {
            entries,
            turns: (0..kinds.len()).collect(),
            kinds,
            kind: 0,
            reach,
            counts: vec![0; len],
            beyond: 0,
            query: String::new(),
            typing: None,
            shown: Vec::new(),
            picked: 0,
            offset: 0,
        };
        list.recount();
        list
    }

    /// After a change of the reach, or of what is in it: the picked entry stays picked if it is still there
    fn recount(&mut self) {
        self.counts.fill(0);
        for e in self.entries.iter().filter(|e| self.reach.has(e)) {
            self.counts[e.kind] += 1;
        }
        let picked = self.shown.get(self.picked).copied();
        self.sift();
        let place = picked.and_then(|p| self.shown.binary_search(&p).ok());
        self.picked = place.unwrap_or(0);
        self.offset = self.picked;
    }

    fn count(&self, kind: usize) -> usize {
        self.counts[self.kinds[kind].holds.clone()].iter().sum()
    }

    /// A kind opened, `turns` its neighbours; the search is over
    fn open(&mut self, kind: usize, turns: Vec<usize>) {
        (self.kind, self.turns) = (kind, turns);
        self.query.clear();
        self.sift();
    }

    fn search(&mut self) {
        let mut input = TextInput::new(SEARCH_MAX, false);
        input.text.clone_from(&self.query);
        // typing starts the search anew, a cursor key keeps it
        input.select_all();
        self.typing = Some(input);
    }

    fn sift(&mut self) {
        let query = self.query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let holds = &self.kinds[self.kind].holds;
        let entries = self.entries.iter().enumerate();
        let found = entries
            .filter(|(_, e)| holds.contains(&e.kind) && words.iter().all(|w| e.find.contains(w)));
        let (shown, beyond): (Vec<_>, Vec<_>) = found.partition(|(_, e)| self.reach.has(e));
        self.shown = shown.into_iter().map(|(i, _)| i).collect();
        self.beyond = beyond.len();
        (self.picked, self.offset) = (0, 0);
    }

    fn entry(&self) -> Option<&Entry> {
        self.entries.get(*self.shown.get(self.picked)?)
    }

    fn turn_kind(&mut self, forward: bool) {
        let len = self.turns.len();
        let at = self.turns.iter().position(|k| *k == self.kind).unwrap_or(0);
        // past those with nothing to show
        let next = (1..len)
            .map(|by| self.turns[(at + if forward { by } else { len - by }) % len])
            .find(|&kind| self.count(kind) > 0);
        if let Some(kind) = next {
            self.kind = kind;
            self.sift();
        }
    }

    /// The kind and the search over the list, and their keys; the area under them, and the keys left for the list
    fn head(&mut self, ui: &mut UiFrame, area: Rect, keys: &Keys) -> (Rect, Keys) {
        let row = Rect::new(area.x, area.y, area.w, ROW_H);
        let kind_w = KIND_W.min(area.w * 0.4);
        let x = row.x + kind_w + COLUMN_GAP;
        let w = row.x + row.w - 8.0 - style::measure(ui, "00,000") - 16.0 - x;
        let search = Rect::new(x, row.y, w.max(0.0), ROW_H);
        let tapped = ui.interact(WidgetId(ACTION_BASE_ID + 2), search).clicked();

        let mut left = *keys;
        if let Some(input) = &mut self.typing {
            ui.typing(tapped);
            input.process_keys(ui.ctx);
            let text = input.text.clone();
            // the letters are the field's; the arrows still walk what it finds
            left = Keys {
                up: keys.up,
                down: keys.down,
                ..Keys::default()
            };
            if keys.enter {
                self.typing = None;
            }
            if text != self.query {
                self.query = text;
                self.sift();
            }
        }

        let baseline = frame::row_baseline(ui, row);
        let mut turned = None;
        for (i, (x, sign)) in [(row.x, "<"), (row.x + kind_w - ARROW_W, ">")]
            .into_iter()
            .enumerate()
        {
            let arrow = Rect::new(x, row.y, ARROW_W, ROW_H);
            let resp = ui.interact(WidgetId(ACTION_BASE_ID + i as u32), arrow);
            let color = if resp.hovered() {
                style::TEXT
            } else {
                style::DIM
            };
            style::text_centered(ui, x + ARROW_W / 2.0, baseline, sign, color);
            if resp.clicked() {
                turned = Some(i == 1);
            }
        }
        let kind = self.kinds[self.kind].label;
        let kind = style::fit(ui, kind, kind_w - 2.0 * ARROW_W);
        style::text_centered(ui, row.x + kind_w / 2.0, baseline, &kind, style::TEXT);

        let count = format_thousands(self.shown.len() as i64);
        style::text_right(ui, row.x + row.w - 8.0, baseline, &count, style::DIM);
        field(ui, search, self.typing.as_ref(), &self.query, "Search…");

        if let Some(forward) = turned
            .or(left.right.then_some(true))
            .or(left.left.then_some(false))
        {
            self.turn_kind(forward);
        }
        if (left.to_bar || tapped) && self.typing.is_none() {
            self.search();
        }
        let below = Rect::new(area.x, area.y + ROW_H + 8.0, area.w, area.h - ROW_H - 8.0);
        (below, left)
    }

    /// What an empty list says: how many it leaves out, and how to see them
    fn nothing(&self) -> String {
        if self.beyond == 0 {
            return NOTHING_FOUND.to_string();
        }
        let first = match self.typing {
            Some(_) => "finish the search, then choose",
            None => "choose",
        };
        format!(
            "Nothing shown, but {} left out: {first} \"{}\" below.",
            format_thousands(self.beyond as i64),
            self.reach.hint().label
        )
    }

    /// The rows, `draw` for each; true when the picked one is chosen, by Enter or a tap on it
    fn rows(
        &mut self,
        ui: &mut UiFrame,
        area: Rect,
        keys: &Keys,
        mut draw: impl FnMut(&mut UiFrame, WidgetId, Rect, bool, &Entry) -> bool,
    ) -> bool {
        if self.shown.is_empty() {
            let text = self.nothing();
            let mut y = area.y;
            for line in style::wrap(ui, &text, area.w - 2.0 * ROW_TEXT) {
                let baseline = style::baseline(ui, y);
                style::text(ui, area.x + ROW_TEXT, baseline, &line, style::DIM);
                y += style::line(ui);
            }
            return false;
        }
        let entries = &self.entries;
        let shown = &self.shown;
        let chosen = list(
            ui,
            area,
            keys,
            shown.len(),
            &mut self.picked,
            &mut self.offset,
            |ui, id, rect, i, picked| draw(ui, id, rect, picked, &entries[shown[i]]),
        );
        // tapped with the search still typed in: what is typed next is the question's
        if chosen {
            self.typing = None;
        }
        chosen
    }
}

/// A list of `len` rows the keys walk, `draw` telling whether one was tapped; true when the picked one is chosen
fn list(
    ui: &mut UiFrame,
    area: Rect,
    keys: &Keys,
    len: usize,
    picked: &mut usize,
    offset: &mut usize,
    mut draw: impl FnMut(&mut UiFrame, WidgetId, Rect, usize, bool) -> bool,
) -> bool {
    let before = *picked;
    *picked = frame::step(keys, before, len);
    let visible = (area.h / ROW_H).floor().max(0.0) as usize;
    frame::scroll(ui, area, offset, *picked, len, visible, before != *picked);
    let mut chosen = keys.enter && len > 0;
    let now = *picked;
    for (slot, i) in (*offset..len).take(visible).enumerate() {
        let rect = Rect::new(area.x, area.y + slot as f32 * ROW_H, area.w, ROW_H);
        if draw(ui, WidgetId(ROW_BASE_ID + slot as u32), rect, i, i == now) {
            chosen = i == now;
            *picked = i;
        }
    }
    chosen
}

/// A row with a note on the right
fn text_row(
    ui: &mut UiFrame,
    id: WidgetId,
    rect: Rect,
    picked: bool,
    label: &str,
    note: &str,
) -> bool {
    let resp = frame::row(ui, id, rect, picked);
    let baseline = frame::row_baseline(ui, rect);
    let right = rect.x + rect.w - 8.0;
    let x = rect.x + ROW_TEXT;
    let note = style::fit(ui, note, (right - x) * 0.5);
    let note_w = style::measure(ui, &note);
    style::text_right(ui, right, baseline, &note, style::DIM);
    let label = style::fit(ui, label, (right - note_w - 16.0 - x).max(0.0));
    style::text(ui, x, baseline, &label, style::TEXT);
    resp.clicked()
}

/// What a number is asked for
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    Give { id: u32, name: String },
    Refine { index: u16 },
    Spawn { id: u32, name: String },
    Base,
    Job,
}

/// A number being chosen: the arrows by one and ten, the shoulders by a hundred, or typed
struct Amount {
    asked: Asked,
    count: i32,
    least: i32,
    most: i32,
    typed: Option<i32>,
}

impl Amount {
    fn new(asked: Asked, count: i32, least: i32, most: i32) -> Self {
        Self {
            asked,
            count: count.clamp(least, most),
            least,
            most,
            typed: None,
        }
    }

    fn update(&mut self, keys: &Keys, typed: &[char]) {
        let steps = [
            (keys.right, 1),
            (keys.left, -1),
            (keys.up, 10),
            (keys.down, -10),
            (keys.next_tab, 100),
            (keys.prev_tab, -100),
        ];
        let step: i32 = steps.iter().filter(|(on, _)| *on).map(|(_, by)| by).sum();
        if step != 0 {
            self.typed = None;
            self.count += step;
        }
        for digit in typed.iter().filter_map(|c| c.to_digit(10)) {
            let number = (self.typed.unwrap_or(0) * 10 + digit as i32).min(self.most);
            self.typed = Some(number);
            self.count = number;
        }
        self.count = self.count.clamp(self.least, self.most);
    }
}

/// A worn item whose slots are open for an enchant
struct Enchanting {
    index: u16,
    item_id: u32,
    slot: usize,
    offset: usize,
    /// The list of enchants is open for the slot
    choosing: bool,
    /// For how many frames it has not been worn
    unworn: u8,
}

/// The Items tab's lists of kinds and sorts, before the items themselves
#[derive(Default)]
struct Aisles {
    /// The kind (in `ITEM_KINDS`) whose sorts are listed
    open: Option<usize>,
    /// The items are on screen
    listing: bool,
    /// The cursor among the kinds, and among a kind's sorts: places among all of them, the empty ones too
    kind: usize,
    kind_offset: usize,
    sort: usize,
    sort_offset: usize,
    /// The row the cursor was last on
    row: usize,
}

#[derive(Default)]
pub(super) struct GameMaster {
    tab: Tab,
    /// The era its lists are of
    catalog: Option<(Era, Catalog)>,
    items: Option<Browser>,
    aisles: Aisles,
    /// Whom the items are measured against: job, level and sex
    me: Option<(u16, u16, u8)>,
    /// The items the game files have a picture of, once the client has told; none when they cannot tell
    pictures: Option<HashSet<u32>>,
    enchants: Option<Browser>,
    warps: Option<Browser>,
    monsters: Option<Browser>,
    /// The maps the server has and the game files too, once the client has told
    maps: Option<Vec<&'static str>>,
    /// The picked worn item, on Upgrade and Enchant alike
    gear: usize,
    gear_offset: usize,
    enchanting: Option<Enchanting>,
    level: usize,
    amount: Option<Amount>,
    detail: ItemDetail,
    /// What was asked of the server last, until the next key
    note: Option<String>,
}

fn say(command: String) -> GameEvent {
    GameEvent::RequestServerCommand { command }
}

/// What is worn but the ammunition, by its place in the bag: an item the server changed comes last in the client's list
fn worn(c: &Character) -> Vec<&Item> {
    let items = c.inventory.all_items().iter();
    let mut worn: Vec<&Item> = items
        .filter(|i| i.is_equipped() && !i.is_ammunition())
        .collect();
    worn.sort_by_key(|i| i.index);
    worn
}

/// An item's name in the game files, else the server's
fn shown_name(data: &DataTable, item: &CatalogItem) -> String {
    let known = data.item_name.as_ref().and_then(|t| t.get_name(item.id));
    known.unwrap_or(item.name).to_string()
}

fn item_entry(data: &DataTable, item: &CatalogItem, kind: usize) -> Entry {
    let name = shown_name(data, item);
    Entry {
        id: item.id,
        find: format!("{name} {} {}", item.name, item.id).to_lowercase(),
        name,
        note: String::new(),
        kind,
        item_type: item.kind.item_type(),
        who: Some(item.who),
        fit: Fit::Now,
        pictured: true,
    }
}

/// By name, those of letters first: "(Event) ..." and "+10 ..." are not what a list is opened for
fn by_name(entry: &Entry) -> (bool, &str) {
    let letter = entry.find.starts_with(char::is_alphabetic);
    (!letter, &entry.find)
}

/// The level an item asks for, as a row notes it
fn level_note(who: &Who) -> String {
    match (who.least_level, who.most_level) {
        (0 | 1, 0) => String::new(),
        (least, 0) => format!("Lv {least}"),
        (least, most) => format!("Lv {least} to {most}"),
    }
}

fn item_list(
    data: &DataTable,
    catalog: &Catalog,
    pictures: Option<&HashSet<u32>>,
    reach: Reach,
) -> Browser {
    let items = catalog.items.iter();
    let mut entries: Vec<Entry> = items
        .filter_map(|i| {
            Some(Entry {
                note: level_note(&i.who),
                pictured: pictures.is_none_or(|p| p.contains(&i.id)),
                ..item_entry(data, i, i.shelf?)
            })
        })
        .collect();
    entries.sort_by(|a, b| by_name(a).cmp(&by_name(b)));
    let mut kinds = Vec::new();
    for (label, kind) in ITEM_KINDS {
        let holds = shelves_of(kind);
        kinds.push(Kind {
            label,
            holds: holds.clone(),
        });
        for i in holds {
            kinds.push(Kind {
                label: SHELVES[i].label,
                holds: i..i + 1,
            });
        }
    }
    Browser::of_kinds(entries, kinds, reach)
}

fn shelves_of(kind: ItemKind) -> Range<usize> {
    let first = SHELVES.iter().position(|s| s.kind == kind).unwrap_or(0);
    first..first + SHELVES.iter().filter(|s| s.kind == kind).count()
}

/// Where in the item list's kinds one of `ITEM_KINDS` is, and its sorts after it: none for a kind of one sort
fn aisle(at: usize) -> (usize, Range<usize>) {
    let before = ITEM_KINDS[..at].iter();
    let first = 1 + before
        .map(|(_, kind)| 1 + shelves_of(*kind).len())
        .sum::<usize>();
    match shelves_of(ITEM_KINDS[at].1).len() {
        1 => (first, first..first),
        len => (first, first + 1..first + 1 + len),
    }
}

/// The stats' enchants first, by amount; of several alike the first one the server has
fn enchant_list(data: &DataTable, catalog: &Catalog) -> Browser {
    let other = ENCHANT_KINDS.len() - 1;
    let mut seen = std::collections::HashSet::new();
    let items = catalog.items.iter().filter(|i| i.kind == ItemKind::Enchant);
    let mut entries: Vec<(u32, Entry)> = items
        .filter_map(|i| {
            let stat = gm::stat_enchant(i.name);
            if stat.is_some_and(|s| !seen.insert(s)) {
                return None;
            }
            let (kind, amount) = stat.unwrap_or((other, 0));
            Some((amount, item_entry(data, i, kind)))
        })
        .collect();
    entries.sort_by(|(a, x), (b, y)| (x.kind, a, &x.find).cmp(&(y.kind, b, &y.find)));
    Browser::new(entries.into_iter().map(|(_, e)| e).collect(), ENCHANT_KINDS)
}

/// Dungeons whose maps are not called one
const DUNGEONS: [&str; 32] = [
    "abbey",
    "abyss_",
    "anthell",
    "bl_",
    "c_tower",
    "ein_d",
    "gef_tower",
    "gefenia",
    "gl_ch",
    "gl_knt",
    "gl_prison",
    "gl_sew",
    "gl_step",
    "ice_d",
    "in_sphinx",
    "iz_d",
    "jupe_",
    "juperos_",
    "kh_",
    "lhz_d",
    "moc_pryd",
    "prt_maze",
    "prt_sewb",
    "ra_san",
    "tha_t0",
    "tha_t1",
    "thana_",
    "thor_v",
    "treasure",
    "tur_d",
    "odin_tem",
    "ygg_",
];

fn map_kind(map: &str) -> usize {
    if map.contains('@') {
        3
    } else if map.contains("dun") || DUNGEONS.iter().any(|d| map.starts_with(d)) {
        2
    } else if map.contains("fild") || map.contains("_fd") || map.starts_with("mjolnir_") {
        1
    } else {
        0
    }
}

/// `id` is the map's place in `maps`
fn map_list(data: &DataTable, maps: &[&'static str]) -> Browser {
    let entries = maps.iter().enumerate().map(|(i, &map)| {
        let name = crate::hud::place_name(data, map).to_string();
        Entry {
            id: i as u32,
            find: format!("{name} {map}").to_lowercase(),
            note: if name == map {
                String::new()
            } else {
                map.to_string()
            },
            name,
            kind: map_kind(map),
            item_type: ItemType::Etc,
            who: None,
            fit: Fit::Now,
            pictured: true,
        }
    });
    Browser::new(entries.collect(), MAP_KINDS)
}

fn monster_list(catalog: &Catalog) -> Browser {
    let entries = catalog.monsters.iter().map(|m| {
        let (kind, rank) = match m.rank {
            Rank::Normal => (0, ""),
            Rank::Boss => (1, "Boss · "),
            Rank::Mvp => (2, "MVP · "),
        };
        Entry {
            id: m.id,
            name: m.name.to_string(),
            note: format!("{rank}Lv {}", m.level),
            kind,
            find: format!("{} {}", m.name, m.id).to_lowercase(),
            item_type: ItemType::Etc,
            who: None,
            fit: Fit::Now,
            pictured: true,
        }
    });
    let mut entries: Vec<Entry> = entries.collect();
    entries.sort_by(|a, b| by_name(a).cmp(&by_name(b)));
    Browser::new(entries, MONSTER_KINDS)
}

impl GameMaster {
    /// The Warp tab waits for the maps there are ([`GameMaster::set_maps`])
    pub fn wants_maps(&self) -> bool {
        self.maps.is_none()
    }

    pub fn set_maps(&mut self, maps: Vec<&'static str>) {
        self.maps = Some(maps);
        self.warps = None;
    }

    /// Told with the maps
    pub fn set_pictures(&mut self, pictures: Option<HashSet<u32>>) {
        self.pictures = pictures;
        if let Some(list) = &mut self.items {
            for e in &mut list.entries {
                e.pictured = self.pictures.as_ref().is_none_or(|p| p.contains(&e.id));
            }
            list.recount();
        }
    }

    pub fn is_typing(&self) -> bool {
        self.browser().is_some_and(|b| b.typing.is_some())
    }

    pub fn asking(&self) -> bool {
        self.amount.is_some()
    }

    /// Escape: out of a question, the search, the enchants, a worn item's slots; false when there was none
    pub fn back(&mut self) -> bool {
        self.note = None;
        if self.amount.take().is_some() {
            return true;
        }
        if self
            .browser_mut()
            .is_some_and(|b| b.typing.take().is_some())
        {
            return true;
        }
        if self.tab == Tab::Items {
            return std::mem::take(&mut self.aisles.listing) || self.aisles.open.take().is_some();
        }
        match &mut self.enchanting {
            Some(e) if self.tab == Tab::Enchant => {
                if !std::mem::take(&mut e.choosing) {
                    self.enchanting = None;
                }
                true
            }
            _ => false,
        }
    }

    /// Another page, or the menu closed: the questions go, the lists stay where they were
    pub fn leave(&mut self) {
        for list in [
            &mut self.items,
            &mut self.enchants,
            &mut self.warps,
            &mut self.monsters,
        ] {
            if let Some(list) = list {
                list.typing = None;
            }
        }
        (self.amount, self.enchanting, self.note) = (None, None, None);
    }

    /// The long list on screen
    fn browser(&self) -> Option<&Browser> {
        match self.tab {
            Tab::Items if !self.aisles.listing => None,
            Tab::Items => self.items.as_ref(),
            Tab::Enchant if self.enchanting.as_ref()?.choosing => self.enchants.as_ref(),
            Tab::Warp => self.warps.as_ref(),
            Tab::Monsters => self.monsters.as_ref(),
            _ => None,
        }
    }

    fn browser_mut(&mut self) -> Option<&mut Browser> {
        match self.tab {
            Tab::Items if !self.aisles.listing => None,
            Tab::Items => self.items.as_mut(),
            Tab::Enchant if self.enchanting.as_ref()?.choosing => self.enchants.as_mut(),
            Tab::Warp => self.warps.as_mut(),
            Tab::Monsters => self.monsters.as_mut(),
            _ => None,
        }
    }

    /// The server's lists of this era, and the open tab's
    fn fill(&mut self, ctx: &BuildCtx) {
        if self.catalog.as_ref().is_none_or(|(era, _)| *era != ctx.era) {
            self.catalog = Some((ctx.era, Catalog::new(ctx.era)));
            (self.items, self.enchants, self.monsters) = (None, None, None);
        }
        let Some((_, catalog)) = &self.catalog else {
            return;
        };
        match self.tab {
            Tab::Items => {
                let pictures = self.pictures.as_ref();
                if self.items.is_none() {
                    self.me = None;
                }
                let list = self
                    .items
                    .get_or_insert_with(|| item_list(ctx.data, catalog, pictures, Reach::Now));
                let me = (ctx.job_class, ctx.character.base_level, ctx.sex);
                if self.me.replace(me) != Some(me) {
                    let me = Wearer::new(ctx.era, me.0, me.1, me.2);
                    for e in &mut list.entries {
                        e.fit = e.who.map_or(Fit::Now, |who| who.fit(&me));
                    }
                    list.recount();
                }
            }
            Tab::Enchant => {
                self.enchants
                    .get_or_insert_with(|| enchant_list(ctx.data, catalog));
            }
            Tab::Monsters => {
                self.monsters.get_or_insert_with(|| monster_list(catalog));
            }
            Tab::Warp if self.warps.is_none() => {
                self.warps = self.maps.as_ref().map(|maps| map_list(ctx.data, maps));
            }
            _ => {}
        }
    }

    fn refinable(&self, item: &Item) -> bool {
        let catalog = self.catalog.as_ref().map(|(_, c)| c);
        // one the lists do not have: the server decides
        catalog
            .and_then(|c| c.item(item.item_id))
            .is_none_or(|i| i.refinable)
    }

    /// The worn item whose slots are open, as long as it is worn
    fn enchanted<'a>(&self, c: &'a Character) -> Option<&'a Item> {
        let e = self.enchanting.as_ref()?;
        c.inventory
            .get_item(e.index)
            .filter(|i| i.item_id == e.item_id)
    }

    /// What a slot of a worn item holds: its name, and whether an enchant may go there
    fn slot_content(&self, data: &DataTable, item: &Item, slot: usize) -> (String, bool) {
        let id = item.slot[slot];
        if SLOT_EMPTY.contains(&id) {
            let slots = data
                .item_slot_count
                .as_ref()
                .map_or(0, |t| t.get_slot_count(item.item_id));
            let empty = if slot < usize::from(slots) {
                "empty, a card's place"
            } else {
                "empty"
            };
            return (empty.into(), true);
        }
        let known = self.catalog.as_ref().and_then(|(_, c)| c.item(id));
        let name = known.map_or_else(|| data.item_name_for(id, true), |i| shown_name(data, i));
        let enchant = known.is_some_and(|i| i.kind == ItemKind::Enchant);
        (
            if enchant {
                name
            } else {
                format!("{name} (card)")
            },
            enchant,
        )
    }

    pub fn footer(&self, ctx: &BuildCtx) -> (String, Vec<Hint>) {
        let enter = |verb| Hint::tap("Enter", verb, Key::Enter);
        if let Some(a) = &self.amount {
            let (question, verb) = self.question(ctx, a);
            let mut hints = Hint::STEPS.to_vec();
            if a.most > 100 {
                hints.push(Hint::HUNDRED);
            }
            hints.extend([enter(verb), Hint::CANCEL]);
            return (question, hints);
        }
        if self.is_typing() {
            return (
                "Type a part of the name, or the number.".into(),
                vec![Hint::MOVE, enter("done"), Hint::CANCEL],
            );
        }
        let (help, hints) = self.help(ctx);
        (self.note.clone().unwrap_or(help), hints)
    }

    fn question(&self, ctx: &BuildCtx, a: &Amount) -> (String, &'static str) {
        let c = &*ctx.character;
        let count = format_thousands(i64::from(a.count));
        match &a.asked {
            Asked::Give { name, .. } => (format!("How many?  {count} × {name}"), "give"),
            Asked::Spawn { name, .. } => {
                (format!("How many around you?  {count} × {name}"), "spawn")
            }
            Asked::Refine { index } => {
                let name = c.inventory.get_item(*index).map_or("", |i| i.name.as_str());
                (format!("Upgrade to  +{count}  {name}"), "upgrade")
            }
            Asked::Base => (format!("How many base levels?  {count}"), "give"),
            Asked::Job => (format!("How many job levels?  {count}"), "give"),
        }
    }

    fn help(&self, ctx: &BuildCtx) -> (String, Vec<Hint>) {
        let enter = |verb| Hint::tap("Enter", verb, Key::Enter);
        let c = &*ctx.character;
        let browse = |verb| {
            vec![
                Hint::BROWSE,
                Hint::TABS,
                Hint::SEARCH,
                enter(verb),
                Hint::BACK,
            ]
        };
        let gear = worn(c);
        let gear = gear.get(self.gear);
        let name = |item: &Item| display_name(ctx.data, &c.char_names, item);
        match self.tab {
            Tab::Items if !self.aisles.listing => {
                let reach = self.items.as_ref().map_or(Reach::Now, |l| l.reach);
                let (level, job) = (c.base_level, job_class_name(ctx.job_class));
                let help = match reach {
                    Reach::Now => format!("For you now: {job}, level {level}."),
                    Reach::Class => format!("For your class at any level: {job}."),
                    Reach::All => "Everything, also other classes' and without a picture.".into(),
                };
                let hints = vec![
                    Hint::MOVE,
                    Hint::TABS,
                    Hint::SEARCH,
                    reach.hint(),
                    enter("open"),
                    Hint::BACK,
                ];
                (help, hints)
            }
            Tab::Items => {
                let help = self.browser().and_then(Browser::entry).map(|e| {
                    match c.inventory.count_of(e.id) {
                        0 => e.name.clone(),
                        n => format!("{}: you carry {}", e.name, format_thousands(i64::from(n))),
                    }
                });
                let mut hints = browse("give…");
                if let Some(list) = &self.items {
                    hints.insert(3, list.reach.hint());
                }
                (help.unwrap_or_default(), hints)
            }
            Tab::Warp => (
                "Lands on a spot of the map by chance.".into(),
                browse("warp"),
            ),
            Tab::Monsters => (
                "They come around you, and they fight.".into(),
                browse("spawn…"),
            ),
            Tab::Levels => (
                LEVELS[self.level].2.into(),
                vec![Hint::MOVE, Hint::TABS, enter("give"), Hint::BACK],
            ),
            Tab::Upgrade | Tab::Enchant if gear.is_none() => {
                (NOTHING_WORN.into(), vec![Hint::TABS, Hint::BACK])
            }
            Tab::Upgrade => match gear.filter(|i| self.refinable(i)) {
                Some(item) => (
                    name(item),
                    vec![Hint::MOVE, Hint::TABS, enter("upgrade…"), Hint::BACK],
                ),
                None => (
                    "This item cannot be upgraded.".into(),
                    vec![Hint::MOVE, Hint::TABS, Hint::BACK],
                ),
            },
            Tab::Enchant => match (&self.enchanting, self.enchanted(c)) {
                (Some(e), Some(item)) if e.choosing => (
                    format!("Slot {} of {}", e.slot + 1, item.name),
                    vec![Hint::BROWSE, Hint::SEARCH, enter("enchant"), Hint::BACK],
                ),
                (Some(e), Some(item)) => {
                    let (_, free) = self.slot_content(ctx.data, item, e.slot);
                    let full = !SLOT_EMPTY.contains(&item.slot[e.slot]);
                    let mut hints = vec![Hint::MOVE];
                    if free {
                        hints.push(enter("enchants"));
                    }
                    if free && full {
                        hints.push(Hint::tap("Del", "take out", Key::Remove));
                    }
                    hints.push(Hint::BACK);
                    let help = if free {
                        name(item)
                    } else {
                        "A card stays where it is.".into()
                    };
                    (help, hints)
                }
                _ => match gear.filter(|i| gm::takes_enchants(i)) {
                    Some(item) => (
                        name(item),
                        vec![Hint::MOVE, Hint::TABS, enter("slots"), Hint::BACK],
                    ),
                    None => (
                        "An item with its maker's name takes no enchant.".into(),
                        vec![Hint::MOVE, Hint::TABS, Hint::BACK],
                    ),
                },
            },
        }
    }

    /// True when the menu closes: what was asked for is to be seen on the map
    pub fn build(
        &mut self,
        ui: &mut UiFrame,
        ctx: &BuildCtx,
        area: Rect,
        keys: &Keys,
        textures: &mut Textures,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        let mut keys = *keys;
        // before the keys do anything: what they ask for is noted anew
        let pressed =
            keys.up || keys.down || keys.left || keys.right || keys.next_tab || keys.prev_tab;
        let acted = keys.enter || keys.remove || keys.to_bar || ui.ctx.mouse_clicked;
        if pressed || acted {
            self.note = None;
        }
        if self.asking() {
            if self.answer(ui, ctx, &keys, events) {
                return true;
            }
            keys = Keys::default();
        }
        let at = TABS.iter().position(|(t, _)| *t == self.tab).unwrap_or(0);
        let clicked = frame::tabs(ui, area.x, area.y, &TABS.map(|(_, label)| label), at);
        let tab_keys = if self.is_typing() {
            Keys::default()
        } else {
            keys
        };
        let tab = TABS[frame::switch_tab(&tab_keys, at, TABS.len(), clicked)].0;
        if tab != self.tab {
            self.leave();
            self.tab = tab;
        }
        self.fill(ctx);
        let body = Rect::new(area.x, area.y + TABS_H, area.w, area.h - TABS_H);
        match self.tab {
            Tab::Items => self.item_page(ui, ctx, body, &keys, textures, events),
            Tab::Upgrade => {
                if let Some(item) = self.gear_page(ui, ctx, body, &keys, textures, events)
                    && self.refinable(item)
                {
                    let asked = Asked::Refine { index: item.index };
                    let level = i32::from(item.refining_level);
                    self.amount = Some(Amount::new(asked, level, 0, gm::most_refine(ctx.era)));
                }
            }
            Tab::Enchant => self.enchant_page(ui, ctx, body, &keys, textures, events),
            Tab::Warp => return self.warp_page(ui, body, &keys, events),
            Tab::Monsters => self.monster_page(ui, body, &keys),
            Tab::Levels => self.level_page(ui, ctx, body, &keys, events),
        }
        false
    }

    /// The question's keys; true when the menu closes on its answer
    fn answer(
        &mut self,
        ui: &UiFrame,
        ctx: &BuildCtx,
        keys: &Keys,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        let Some(a) = &mut self.amount else {
            return false;
        };
        a.update(keys, &ui.ctx.typed_chars);
        if !keys.enter {
            return false;
        }
        let count = a.count;
        let asked = a.asked.clone();
        self.amount = None;
        let shown = format_thousands(i64::from(count));
        match asked {
            Asked::Give { id, name } => {
                events.push(say(gm::give(id, count)));
                self.note = Some(format!("Asked for {shown} × {name}."));
            }
            Asked::Spawn { id, .. } => {
                events.push(say(gm::spawn(id, count)));
                return true;
            }
            Asked::Refine { index } => {
                // taken off meanwhile: there is no place to name
                let item = ctx.character.inventory.get_item(index);
                if let Some(item) = item.filter(|i| i.is_equipped()) {
                    events.push(say(gm::refine(item.wear_state, count)));
                    self.note = Some(format!("Asked for +{shown} on {}.", item.name));
                }
            }
            Asked::Base => {
                events.push(say(gm::base_levels(count)));
                self.note = Some(format!("Asked for {shown} base levels."));
            }
            Asked::Job => {
                events.push(say(gm::job_levels(count)));
                self.note = Some(format!("Asked for {shown} job levels."));
            }
        }
        false
    }

    fn item_page(
        &mut self,
        ui: &mut UiFrame,
        ctx: &BuildCtx,
        area: Rect,
        keys: &Keys,
        textures: &mut Textures,
        events: &mut Vec<GameEvent>,
    ) {
        let (Some(list), detail) = (&mut self.items, &mut self.detail) else {
            return;
        };
        if keys.remove && list.typing.is_none() {
            list.reach = list.reach.next();
            list.recount();
        }
        if !self.aisles.listing {
            self.aisles.build(ui, area, keys, list);
            return;
        }
        if browse_items(ui, ctx, list, detail, area, keys, textures, events)
            && let Some(entry) = list.entry()
            && let Some(item) = self.catalog.as_ref().and_then(|(_, c)| c.item(entry.id))
        {
            let asked = Asked::Give {
                id: entry.id,
                name: entry.name.clone(),
            };
            self.amount = Some(Amount::new(asked, 1, 1, item.kind.most()));
        }
    }

    /// What is worn, the picked one beside it; the one chosen
    fn gear_page<'a>(
        &mut self,
        ui: &mut UiFrame,
        ctx: &'a BuildCtx,
        area: Rect,
        keys: &Keys,
        textures: &mut Textures,
        events: &mut Vec<GameEvent>,
    ) -> Option<&'a Item> {
        let c = &*ctx.character;
        let gear = worn(c);
        if gear.is_empty() {
            let mut y = area.y;
            for text in style::wrap(ui, NOTHING_WORN, area.w) {
                style::text(ui, area.x, style::baseline(ui, y), &text, style::DIM);
                y += style::line(ui);
            }
            return None;
        }
        let (left, right) = halves(area);
        let (picked, offset) = (&mut self.gear, &mut self.gear_offset);
        let chosen = list(
            ui,
            left,
            keys,
            gear.len(),
            picked,
            offset,
            |ui, id, rect, i, picked| {
                let item = gear[i];
                let name = display_name(ctx.data, &c.char_names, item);
                item_row(ui, id, rect, picked, item, &name, None).clicked()
            },
        );
        let item = *gear.get(self.gear)?;
        self.detail
            .build(ui, ctx.data, &c.char_names, item, right, textures, events);
        chosen.then_some(item)
    }

    /// The worn items, then the slots of one, then the enchants for a slot
    fn enchant_page(
        &mut self,
        ui: &mut UiFrame,
        ctx: &BuildCtx,
        area: Rect,
        keys: &Keys,
        textures: &mut Textures,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(item) = self.enchanted(ctx.character).filter(|i| i.is_equipped()) else {
            // a changed item comes back into the bag first, and is worn a moment later
            if self.enchanted(ctx.character).is_some()
                && let Some(e) = &mut self.enchanting
                && e.unworn < UNWORN_FRAMES
            {
                e.unworn += 1;
                return;
            }
            self.enchanting = None;
            if let Some(item) = self.gear_page(ui, ctx, area, keys, textures, events)
                && gm::takes_enchants(item)
            {
                // the last empty slot: the first ones are the cards'
                let slot = item.slot.iter().rposition(|id| SLOT_EMPTY.contains(id));
                self.enchanting = Some(Enchanting {
                    index: item.index,
                    item_id: item.item_id,
                    slot: slot.unwrap_or(item.slot.len() - 1),
                    offset: 0,
                    choosing: false,
                    unworn: 0,
                });
            }
            return;
        };
        let contents: Vec<(String, bool)> = (0..item.slot.len())
            .map(|slot| self.slot_content(ctx.data, item, slot))
            .collect();
        let Some(e) = &mut self.enchanting else {
            return;
        };
        e.unworn = 0;
        if e.choosing {
            let (Some(list), detail) = (&mut self.enchants, &mut self.detail) else {
                return;
            };
            if browse_items(ui, ctx, list, detail, area, keys, textures, events)
                && let Some(entry) = list.entry()
            {
                events.push(say(gm::enchant(item.wear_state, e.slot, entry.id)));
                self.note = Some(format!("Asked for {} in slot {}.", entry.name, e.slot + 1));
                e.choosing = false;
            }
            return;
        }
        let (left, right) = halves(area);
        let len = contents.len();
        let chosen = list(
            ui,
            left,
            keys,
            len,
            &mut e.slot,
            &mut e.offset,
            |ui, id, rect, i, picked| {
                text_row(
                    ui,
                    id,
                    rect,
                    picked,
                    &format!("Slot {}", i + 1),
                    &contents[i].0,
                )
            },
        );
        let c = &*ctx.character;
        self.detail
            .build(ui, ctx.data, &c.char_names, item, right, textures, events);
        let free = contents[e.slot].1;
        if chosen && free {
            e.choosing = true;
        } else if keys.remove && free && !SLOT_EMPTY.contains(&item.slot[e.slot]) {
            events.push(say(gm::enchant(item.wear_state, e.slot, 0)));
            self.note = Some(format!("Asked to empty slot {}.", e.slot + 1));
        }
    }

    fn warp_page(
        &mut self,
        ui: &mut UiFrame,
        area: Rect,
        keys: &Keys,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        let Some(list) = &mut self.warps else {
            return false;
        };
        let (rows, keys) = list.head(ui, area, keys);
        let chosen = list.rows(ui, rows, &keys, |ui, id, rect, picked, e| {
            text_row(ui, id, rect, picked, &e.name, &e.note)
        });
        let map = list
            .entry()
            .and_then(|e| self.maps.as_ref()?.get(e.id as usize));
        if let Some(map) = map.filter(|_| chosen) {
            events.push(say(gm::warp(map)));
            return true;
        }
        false
    }

    fn monster_page(&mut self, ui: &mut UiFrame, area: Rect, keys: &Keys) {
        let Some(list) = &mut self.monsters else {
            return;
        };
        let (rows, keys) = list.head(ui, area, keys);
        let chosen = list.rows(ui, rows, &keys, |ui, id, rect, picked, e| {
            text_row(ui, id, rect, picked, &e.name, &e.note)
        });
        if let Some(entry) = list.entry().filter(|_| chosen) {
            let asked = Asked::Spawn {
                id: entry.id,
                name: entry.name.clone(),
            };
            self.amount = Some(Amount::new(asked, 1, 1, gm::MOST_MONSTERS));
        }
    }

    fn level_page(
        &mut self,
        ui: &mut UiFrame,
        ctx: &BuildCtx,
        area: Rect,
        keys: &Keys,
        events: &mut Vec<GameEvent>,
    ) {
        let c = &*ctx.character;
        let mut offset = 0;
        let len = LEVELS.len();
        let chosen = list(
            ui,
            area,
            keys,
            len,
            &mut self.level,
            &mut offset,
            |ui, id, rect, i, picked| {
                let (what, label, _) = LEVELS[i];
                let now = match what {
                    Level::Base | Level::BaseTop => u32::from(c.base_level),
                    Level::Job | Level::JobTop => c.job_level,
                };
                text_row(ui, id, rect, picked, label, &format!("now {now}"))
            },
        );
        if !chosen {
            return;
        }
        match LEVELS[self.level].0 {
            Level::Base => self.amount = Some(Amount::new(Asked::Base, 1, 1, MOST_LEVELS)),
            Level::Job => self.amount = Some(Amount::new(Asked::Job, 1, 1, MOST_LEVELS)),
            // the server stops at the highest
            Level::BaseTop => {
                events.push(say(gm::base_levels(MOST_LEVELS)));
                self.note = Some("Asked for the highest base level.".into());
            }
            Level::JobTop => {
                events.push(say(gm::job_levels(MOST_LEVELS)));
                self.note = Some("Asked for the highest job level.".into());
            }
        }
    }
}

impl Aisles {
    /// The kinds, or the sorts of the open one, with how many items each has: those with none are left out
    fn build(&mut self, ui: &mut UiFrame, area: Rect, keys: &Keys, items: &mut Browser) {
        let all: Vec<usize> = match self.open {
            Some(at) => {
                let (first, sorts) = aisle(at);
                std::iter::once(first).chain(sorts).collect()
            }
            None => std::iter::once(0)
                .chain((0..ITEM_KINDS.len()).map(|at| aisle(at).0))
                .collect(),
        };
        if keys.to_bar {
            items.open(all[0], all);
            items.search();
            self.listing = true;
            return;
        }
        let shown = all.iter().enumerate();
        // the first is all of them
        let shown: Vec<(usize, usize)> = shown
            .filter(|(i, kind)| *i == 0 || items.count(**kind) > 0)
            .map(|(i, kind)| (i, *kind))
            .collect();
        let (picked, offset) = match self.open {
            Some(_) => (&mut self.sort, &mut self.sort_offset),
            None => (&mut self.kind, &mut self.kind_offset),
        };
        let whole = match self.open {
            Some(at) => format!("All: {}", ITEM_KINDS[at].0),
            None => "All items".to_string(),
        };
        // the rows above it come and go with what is shown; the one before it, when it went itself
        let mut row = shown.iter().rposition(|(i, _)| i <= picked).unwrap_or(0);
        if row != self.row {
            *offset = row;
        }
        let chosen = list(
            ui,
            area,
            keys,
            shown.len(),
            &mut row,
            offset,
            |ui, id, rect, row, picked| {
                let (i, kind) = shown[row];
                let label = match i {
                    0 => &whole,
                    _ => items.kinds[kind].label,
                };
                let count = format_thousands(items.count(kind) as i64);
                text_row(ui, id, rect, picked, label, &count)
            },
        );
        let (i, kind) = shown[row];
        (*picked, self.row) = (i, row);
        if !chosen {
            return;
        }
        if self.open.is_none() && i > 0 && !aisle(i - 1).1.is_empty() {
            self.open = Some(i - 1);
            (self.sort, self.sort_offset) = (0, 0);
            return;
        }
        items.open(kind, all);
        self.listing = true;
    }
}

/// The list's column, and the picked one's beside it
fn halves(area: Rect) -> (Rect, Rect) {
    let left = Rect::new(area.x, area.y, (area.w * LIST_SHARE).floor(), area.h);
    let x = left.x + left.w + COLUMN_GAP;
    (left, Rect::new(x, area.y, area.x + area.w - x, area.h))
}

/// A long list of items or enchants, the picked one beside it; true when it was chosen
#[allow(clippy::too_many_arguments)]
fn browse_items(
    ui: &mut UiFrame,
    ctx: &BuildCtx,
    list: &mut Browser,
    detail: &mut ItemDetail,
    area: Rect,
    keys: &Keys,
    textures: &mut Textures,
    events: &mut Vec<GameEvent>,
) -> bool {
    let c = &*ctx.character;
    let item_of = |e: &Entry| Item {
        name: e.name.clone(),
        ..Item::from_tables(e.id, e.item_type, ctx.data)
    };
    let (below, keys) = list.head(ui, area, keys);
    let (left, right) = halves(below);
    let chosen = list.rows(ui, left, &keys, |ui, id, rect, picked, e| {
        let item = item_of(e);
        if let Some(icon) = item.icon_path() {
            textures.want(&icon);
        }
        let carried = c.inventory.count_of(e.id);
        let note = match e.fit {
            _ if carried > 0 => format!("× {carried}"),
            Fit::Never => "not for you".into(),
            _ => e.note.clone(),
        };
        let name = display_name(ctx.data, &c.char_names, &item);
        item_row(ui, id, rect, picked, &item, &name, Some(&note)).clicked()
    });
    if let Some(entry) = list.entry() {
        let item = item_of(entry);
        detail.build(ui, ctx.data, &c.char_names, &item, right, textures, events);
    }
    chosen
}

#[cfg(test)]
#[path = "tests/game_master.rs"]
mod tests;
