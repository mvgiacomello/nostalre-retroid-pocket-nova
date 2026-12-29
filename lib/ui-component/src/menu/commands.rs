//! Commands: what a player would otherwise type or right-click for, a press each (`docs/nostalre-menu.md`,
//! "Commands"): taking a player along and sending them off, the emotes, the player's own chat lines, and on a
//! world of one's own the server's player commands. One that ran closes the menu, so its effect shows.
use super::ROW_BASE_ID;
use super::frame::{self, Hint, Key, Keys, ROW_H, ROW_TEXT, TABS_H, Textures};
use crate::BuildCtx;
use crate::hud::style;
use nostalre_game::emotion::EMOTION_TABLE;
use nostalre_game::event::GameEvent;
use nostalre_ui::draw::{self, DrawCall, EMOTION_ICON_PREFIX, TextureRef};
use nostalre_ui::frame::{UiFrame, WidgetId};
use nostalre_ui::rect::Rect;

/// Loading one loads every emote's picture
const ANY_EMOTE: &str = "@emo/0";
const EMOTE_W: f32 = 128.0;
const EMOTE_H: f32 = 44.0;
const EMOTE_ICON: f32 = 32.0;

/// A player near enough to take along
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recruit {
    pub aid: u32,
    /// Their name, or their job until the server has told it
    pub name: String,
    /// The controller's target lock is on them: listed first
    pub locked: bool,
}

/// What the client knows that this page lists, set before `build` while it is open
#[derive(Debug, Clone, Default)]
pub struct CommandsInfo {
    pub recruits: Vec<Recruit>,
    /// The player's chat lines (Settings, Chat Lines)
    pub lines: Vec<String>,
    /// The server takes the player's @ commands
    pub server_commands: bool,
    /// The emotes' picture sizes, in `EMOTION_TABLE`'s order, once loaded
    pub emote_sizes: Vec<Option<(f32, f32)>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Companions,
    Emotes,
    Lines,
    World,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Self::Companions => "Companions",
            Self::Emotes => "Emotes",
            Self::Lines => "Chat Lines",
            Self::World => "World",
        }
    }
}

/// The World tab: a name, its command, what it does. The towns go by their number in rAthena's `@go`, the same in
/// every era; one an era has no map for is refused by the server, in chat
const WORLD: [(&str, &str); 39] = [
    ("Pick up loot by itself", "@autoloot 100"),
    ("Leave loot on the ground", "@autoloot 0"),
    ("Show the world's rates", "@rates"),
    ("Refresh what is around you", "@refresh"),
    ("Go to Prontera", "@go 0"),
    ("Go to Morroc", "@go 1"),
    ("Go to Geffen", "@go 2"),
    ("Go to Payon", "@go 3"),
    ("Go to Alberta", "@go 4"),
    ("Go to Izlude", "@go 5"),
    ("Go to Al De Baran", "@go 6"),
    ("Go to Lutie", "@go 7"),
    ("Go to Comodo", "@go 8"),
    ("Go to Juno", "@go 9"),
    ("Go to Amatsu", "@go 10"),
    ("Go to Gonryun", "@go 11"),
    ("Go to Umbala", "@go 12"),
    ("Go to Niflheim", "@go 13"),
    ("Go to Louyang", "@go 14"),
    ("Go to Jawaii", "@go 17"),
    ("Go to Ayothaya", "@go 18"),
    ("Go to Einbroch", "@go 19"),
    ("Go to Lighthalzen", "@go 20"),
    ("Go to Einbech", "@go 21"),
    ("Go to Hugel", "@go 22"),
    ("Go to Rachel", "@go 23"),
    ("Go to Veins", "@go 24"),
    ("Go to Moscovia", "@go 25"),
    ("Go to Midgard Camp", "@go 26"),
    ("Go to Manuk", "@go 27"),
    ("Go to Splendide", "@go 28"),
    ("Go to Brasilis", "@go 29"),
    ("Go to El Dicastes", "@go 30"),
    ("Go to Mora", "@go 31"),
    ("Go to Dewata", "@go 32"),
    ("Go to Malangdo", "@go 33"),
    ("Go to Port Malaya", "@go 34"),
    ("Go to Eclage", "@go 35"),
    ("Go to Lasagna", "@go 36"),
];

/// A row of a list tab
struct Row {
    label: String,
    /// On the right, dimmed: the line a row sends
    note: String,
    help: String,
    event: GameEvent,
}

fn say(message: &str) -> GameEvent {
    GameEvent::RequestSendChat {
        message: message.to_string(),
    }
}

#[derive(Default)]
pub(super) struct Commands {
    pub info: CommandsInfo,
    tab: Tab,
    picked: usize,
    offset: usize,
    /// How many emotes a row held when last drawn, for the up and down keys
    columns: usize,
}

impl Commands {
    fn tabs(&self) -> Vec<Tab> {
        let mut tabs = vec![Tab::Companions, Tab::Emotes, Tab::Lines];
        if self.info.server_commands {
            tabs.push(Tab::World);
        }
        tabs
    }

    /// Whom to take along, then whom of the party its leader can send off
    fn companions(&self, ctx: &BuildCtx) -> Vec<Row> {
        let members = ctx.party.map_or(&[][..], |p| p.members.as_slice());
        let in_party = |aid| members.iter().any(|m| m.aid == aid);
        let recruits = self.info.recruits.iter().filter(|r| !in_party(r.aid));
        let mut rows: Vec<Row> = recruits
            .map(|r| Row {
                label: format!("Recruit {}", r.name),
                note: if r.locked {
                    "target".into()
                } else {
                    String::new()
                },
                help: format!(
                    "Ask {} into your party; it is made if you have none.",
                    r.name
                ),
                event: GameEvent::RequestPartyInvite { target_aid: r.aid },
            })
            .collect();
        if ctx.party.and_then(|p| p.leader_aid()) == Some(ctx.local_aid) {
            rows.extend(
                members
                    .iter()
                    .filter(|m| m.aid != ctx.local_aid)
                    .map(|m| Row {
                        label: format!("Dismiss {}", m.name),
                        note: "in your party".into(),
                        help: format!("{} leaves the party and goes their own way.", m.name),
                        event: GameEvent::RequestExpelMember {
                            aid: m.aid,
                            name: m.name.clone(),
                        },
                    }),
            );
        }
        rows
    }

    fn rows(&self, ctx: &BuildCtx) -> Vec<Row> {
        match self.tab {
            Tab::Companions => self.companions(ctx),
            Tab::Emotes => Vec::new(),
            Tab::Lines => self
                .info
                .lines
                .iter()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .map(|line| Row {
                    label: line.to_string(),
                    note: String::new(),
                    help: "Your own lines: change them in Settings, Chat Lines.".into(),
                    event: say(line),
                })
                .collect(),
            Tab::World => WORLD
                .iter()
                .map(|(label, command)| Row {
                    label: label.to_string(),
                    note: command.to_string(),
                    help: format!("Sends {command} to the server."),
                    event: say(command),
                })
                .collect(),
        }
    }

    /// What a tab with no rows says
    fn empty(&self) -> &'static str {
        match self.tab {
            Tab::Companions => {
                "No player near you. Walk up to one; Select with D-pad left or right picks among several."
            }
            _ => "No chat lines set. Write them in Settings, Chat Lines.",
        }
    }

    pub fn footer(&self, ctx: &BuildCtx) -> (String, Vec<Hint>) {
        let run = |label| Hint::tap("Enter", label, Key::Enter);
        if self.tab == Tab::Emotes {
            let command = EMOTION_TABLE.get(self.picked).map_or("", |e| e.command);
            let hints = vec![Hint::MOVE, Hint::TABS, run("show"), Hint::BACK];
            return (format!("/{command}"), hints);
        }
        match self.rows(ctx).get(self.picked) {
            Some(row) => (row.help.clone(), vec![
                Hint::MOVE,
                Hint::TABS,
                run("do it"),
                Hint::BACK,
            ]),
            None => (String::new(), vec![Hint::TABS, Hint::BACK]),
        }
    }

    /// True when a command ran: the menu closes
    pub fn build(
        &mut self,
        ui: &mut UiFrame,
        ctx: &BuildCtx,
        area: Rect,
        keys: &Keys,
        textures: &mut Textures,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        let tabs = self.tabs();
        let labels: Vec<&str> = tabs.iter().map(|t| t.label()).collect();
        let at = tabs.iter().position(|&t| t == self.tab).unwrap_or(0);
        let clicked = frame::tabs(ui, area.x, area.y, &labels, at);
        let tab = tabs[frame::switch_tab(keys, at, tabs.len(), clicked)];
        if tab != self.tab {
            self.tab = tab;
            self.picked = 0;
            self.offset = 0;
        }
        let body = Rect::new(area.x, area.y + TABS_H, area.w, area.h - TABS_H);
        let event = if self.tab == Tab::Emotes {
            textures.want(ANY_EMOTE);
            self.emotes(ui, body, keys)
        } else {
            self.list(ui, ctx, body, keys)
        };
        let ran = event.is_some();
        events.extend(event);
        ran
    }

    fn list(
        &mut self,
        ui: &mut UiFrame,
        ctx: &BuildCtx,
        area: Rect,
        keys: &Keys,
    ) -> Option<GameEvent> {
        let mut rows = self.rows(ctx);
        if rows.is_empty() {
            self.picked = 0;
            let mut y = area.y;
            for text in style::wrap(ui, self.empty(), area.w) {
                style::text(ui, area.x, style::baseline(ui, y), &text, style::DIM);
                y += style::line(ui);
            }
            return None;
        }
        let before = self.picked;
        self.picked = frame::step(keys, self.picked, rows.len());
        let visible = (area.h / ROW_H).floor() as usize;
        let follow = before != self.picked;
        frame::scroll(
            ui,
            area,
            &mut self.offset,
            self.picked,
            rows.len(),
            visible,
            follow,
        );
        let mut run = keys.enter.then_some(self.picked);
        for (slot, row) in rows.iter().skip(self.offset).take(visible).enumerate() {
            let i = self.offset + slot;
            let rect = Rect::new(area.x, area.y + slot as f32 * ROW_H, area.w, ROW_H);
            let id = WidgetId(ROW_BASE_ID + slot as u32);
            let resp = frame::row(ui, id, rect, i == self.picked);
            let baseline = frame::row_baseline(ui, rect);
            let right = rect.x + rect.w - 8.0;
            let note_w = style::measure(ui, &row.note);
            style::text_right(ui, right, baseline, &row.note, style::DIM);
            let x = rect.x + ROW_TEXT;
            let label = style::fit(ui, &row.label, (right - note_w - 16.0 - x).max(0.0));
            style::text(ui, x, baseline, &label, style::TEXT);
            if resp.clicked() {
                self.picked = i;
                run = Some(i);
            }
        }
        run.filter(|&i| i < rows.len())
            .map(|i| rows.swap_remove(i).event)
    }

    /// The emotes in a grid, the arrows walking it
    fn emotes(&mut self, ui: &mut UiFrame, area: Rect, keys: &Keys) -> Option<GameEvent> {
        let n = EMOTION_TABLE.len();
        self.columns = ((area.w / EMOTE_W).floor() as usize).max(1);
        let before = self.picked;
        self.picked = grid_step(keys, self.picked, n, self.columns);
        let visible = (area.h / EMOTE_H).floor() as usize;
        frame::scroll(
            ui,
            area,
            &mut self.offset,
            self.picked / self.columns,
            n.div_ceil(self.columns),
            visible,
            before != self.picked,
        );
        let mut run = keys.enter.then_some(self.picked);
        let first = self.offset * self.columns;
        let cell_w = (area.w / self.columns as f32).floor();
        for (slot, entry) in EMOTION_TABLE
            .iter()
            .skip(first)
            .take(visible * self.columns)
            .enumerate()
        {
            let i = first + slot;
            let rect = Rect::new(
                area.x + (slot % self.columns) as f32 * cell_w,
                area.y + (slot / self.columns) as f32 * EMOTE_H,
                cell_w,
                EMOTE_H,
            );
            let id = WidgetId(ROW_BASE_ID + slot as u32);
            let resp = frame::row(ui, id, rect, i == self.picked);
            if let Some(size) = self.info.emote_sizes.get(i).copied().flatten() {
                emote_icon(ui, rect, entry.sprite_action, size);
            }
            let baseline = frame::row_baseline(ui, rect);
            let x = rect.x + EMOTE_ICON + 14.0;
            let name = format!("/{}", entry.command);
            let name = style::fit(ui, &name, rect.x + rect.w - 4.0 - x);
            style::text(ui, x, baseline, &name, style::TEXT);
            if resp.clicked() {
                self.picked = i;
                run = Some(i);
            }
        }
        run.map(|i| GameEvent::RequestEmotion {
            emote_type: EMOTION_TABLE[i].emote_type,
        })
    }
}

/// The picture at the left of an emote's cell, in its own proportions
fn emote_icon(ui: &mut UiFrame, cell: Rect, action: usize, (w, h): (f32, f32)) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let scale = (EMOTE_ICON / w).min(EMOTE_ICON / h).min(1.0);
    let (w, h) = (w * scale, h * scale);
    let x = cell.x + 6.0 + (EMOTE_ICON - w) / 2.0;
    let y = cell.y + (cell.h - h) / 2.0;
    let (v, i) = draw::quad_vertices(x, y, w, h, [1.0; 4]);
    ui.draw_calls.push(DrawCall {
        vertices: v.into(),
        indices: i.into(),
        texture: TextureRef::Named(format!("{EMOTION_ICON_PREFIX}{action}").into()),
    });
}

/// The picked cell of a grid of `n`, `columns` wide, after the arrows: left and right go on into the next row, up
/// and down stop at the ends
fn grid_step(keys: &Keys, picked: usize, n: usize, columns: usize) -> usize {
    let picked = picked.min(n - 1);
    if keys.left {
        (picked + n - 1) % n
    } else if keys.right {
        (picked + 1) % n
    } else if keys.up {
        picked.checked_sub(columns).unwrap_or(picked)
    } else if keys.down && picked + columns < n {
        picked + columns
    } else if keys.down && picked / columns < (n - 1) / columns {
        // the last row is short: its last cell
        n - 1
    } else {
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostalre_game::character::Character;
    use nostalre_game::data_table::DataTable;
    use nostalre_game::party::{Party, PartyMember};
    use nostalre_ui::context::UiContext;
    use nostalre_ui::state::StateCache;
    use nostalre_ui::test_support::test_frame;

    const ME: u32 = 1;

    fn press(set: impl FnOnce(&mut Keys)) -> Keys {
        let mut keys = Keys::default();
        set(&mut keys);
        keys
    }

    fn enter() -> Keys {
        press(|k| k.enter = true)
    }

    fn next_tab() -> Keys {
        press(|k| k.next_tab = true)
    }

    fn page() -> Commands {
        let recruit = |aid, name: &str, locked| Recruit {
            aid,
            name: name.into(),
            locked,
        };
        Commands {
            info: CommandsInfo {
                recruits: vec![recruit(7, "Ayla", true), recruit(8, "Bram", false)],
                lines: vec!["".into(), "/gg".into(), "@go prontera".into()],
                server_commands: true,
                emote_sizes: Vec::new(),
            },
            ..Commands::default()
        }
    }

    fn party(leader: u32) -> Party {
        let mut party = Party::new("Us".into());
        party.members = [(ME, "Me"), (7, "Ayla")]
            .map(|(aid, name)| PartyMember {
                aid,
                name: name.into(),
                online: true,
                leader: aid == leader,
                ..Default::default()
            })
            .into();
        party
    }

    /// One frame: what it sent, whether the menu closes
    fn frame_with(c: &mut Commands, party: Option<&Party>, keys: Keys) -> (Vec<GameEvent>, bool) {
        let (mut character, data) = (Character::new(), DataTable::new());
        let mut ctx = BuildCtx::test(&mut character, &data);
        ctx.party = party;
        ctx.local_aid = ME;
        let mut state = StateCache::new();
        let mut ui_ctx = UiContext::new(1280.0, 720.0);
        let mut ui = test_frame(&mut ui_ctx, &mut state);
        let mut events = Vec::new();
        let area = Rect::new(64.0, 80.0, 760.0, 520.0);
        let mut textures = Textures::default();
        let ran = c.build(&mut ui, &ctx, area, &keys, &mut textures, &mut events);
        (events, ran)
    }

    #[test]
    fn enter_recruits_the_target_first() {
        let mut c = page();
        let (events, ran) = frame_with(&mut c, None, enter());
        assert!(ran);
        assert!(matches!(events.as_slice(), [
            GameEvent::RequestPartyInvite { target_aid: 7 }
        ]));
    }

    #[test]
    fn a_member_is_dismissed_not_recruited_and_only_by_the_leader() {
        let mine = party(ME);
        let mut c = page();
        frame_with(&mut c, Some(&mine), press(|k| k.down = true));
        let (events, _) = frame_with(&mut c, Some(&mine), enter());
        assert!(
            matches!(events.as_slice(), [GameEvent::RequestExpelMember { aid: 7, name }] if name == "Ayla"),
            "{events:?}"
        );
        // Bram is all that is left to recruit; under another's lead nobody can be sent off
        let theirs = party(7);
        let (character, data) = (&mut Character::new(), DataTable::new());
        let mut ctx = BuildCtx::test(character, &data);
        ctx.local_aid = ME;
        ctx.party = Some(&theirs);
        let labels: Vec<String> = c.companions(&ctx).into_iter().map(|r| r.label).collect();
        assert_eq!(labels, ["Recruit Bram"]);
    }

    #[test]
    fn the_players_lines_are_sent_without_the_empty_ones() {
        let mut c = page();
        frame_with(&mut c, None, next_tab());
        frame_with(&mut c, None, next_tab());
        assert_eq!(c.tab, Tab::Lines);
        let (events, ran) = frame_with(&mut c, None, enter());
        assert!(ran);
        assert!(
            matches!(events.as_slice(), [GameEvent::RequestSendChat { message }] if message == "/gg"),
            "{events:?}"
        );
    }

    #[test]
    fn the_world_tab_is_there_only_where_the_server_takes_commands() {
        let mut c = page();
        assert!(c.tabs().contains(&Tab::World));
        c.info.server_commands = false;
        assert!(!c.tabs().contains(&Tab::World));
        // left on it when that changed: the first tab, no panic
        c.tab = Tab::World;
        frame_with(&mut c, None, Keys::default());
        assert_eq!(c.tab, Tab::Companions);
    }

    #[test]
    fn enter_on_an_empty_list_runs_nothing() {
        let mut c = Commands::default();
        let (events, ran) = frame_with(&mut c, None, enter());
        assert!(events.is_empty() && !ran);
    }

    #[test]
    fn enter_shows_the_picked_emote() {
        let mut c = page();
        frame_with(&mut c, None, next_tab());
        frame_with(&mut c, None, press(|k| k.right = true));
        let (events, ran) = frame_with(&mut c, None, enter());
        assert!(ran);
        let expected = EMOTION_TABLE[1].emote_type;
        assert!(matches!(
            events.as_slice(),
            [GameEvent::RequestEmotion { emote_type }] if *emote_type == expected
        ));
    }

    #[test]
    fn the_grid_stops_at_its_ends_and_reaches_a_short_last_row() {
        let down = press(|k| k.down = true);
        let up = press(|k| k.up = true);
        // ten in rows of four: 8 and 9 are the last row
        assert_eq!(grid_step(&down, 1, 10, 4), 5);
        assert_eq!(grid_step(&down, 7, 10, 4), 9);
        assert_eq!(grid_step(&down, 8, 10, 4), 8);
        assert_eq!(grid_step(&up, 2, 10, 4), 2);
        assert_eq!(grid_step(&press(|k| k.left = true), 0, 10, 4), 9);
    }
}
