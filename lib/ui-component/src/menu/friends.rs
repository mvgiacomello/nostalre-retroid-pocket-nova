//! Friends: the list down the left, online ones first, the picked one beside it with what you can do (whisper,
//! remove), and a last row that asks a player to be one. Worked as the Party page is: Enter (A) steps into a
//! friend's actions, Escape (B) back out, a message or a name is typed in a field there.
use super::frame::{self, COLUMN_GAP, Hint, Key, Keys, ROW_H, ROW_TEXT};
use super::party::{MESSAGE_MAX, NAME_MAX, field};
use super::{ACTION_BASE_ID, ROW_BASE_ID};
use crate::BuildCtx;
use crate::hud::style;
use nostalre_game::event::GameEvent;
use nostalre_game::friends::{Friend, FriendList};
use nostalre_ui::frame::{UiFrame, WidgetId};
use nostalre_ui::rect::Rect;
use nostalre_ui::text_input::TextInput;

const LIST_SHARE: f32 = 0.5;
const DOT: f32 = 8.0;
const SECTION_GAP: f32 = 18.0;
const ADD_ROW: &str = "Add a friend…";
const ADD_HELP: &str =
    "Type the name of a player who is online. They are on your list once they accept.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Whisper,
    Remove,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Whisper => "Whisper",
            Self::Remove => "Remove friend…",
        }
    }
}

fn actions(friend: &Friend) -> &'static [Action] {
    if friend.online {
        &[Action::Whisper, Action::Remove]
    } else {
        &[Action::Remove]
    }
}

/// As the page lists them: online first, else as the server sent them
fn listed(friends: &FriendList) -> Vec<&Friend> {
    let mut list: Vec<_> = friends.friends.iter().collect();
    list.sort_by_key(|f| !f.online);
    list
}

/// What is typed, and to whom; a name to add without one
struct Typing {
    whisper_to: Option<String>,
    input: TextInput,
}

impl Typing {
    fn new(whisper_to: Option<String>) -> Self {
        let max = if whisper_to.is_some() {
            MESSAGE_MAX
        } else {
            NAME_MAX
        };
        Self {
            whisper_to,
            input: TextInput::new(max, false),
        }
    }
}

#[derive(Default)]
pub(super) struct Friends {
    /// A friend, by id as the list changes order with who is online; none on the row that adds one
    picked: Option<(u32, u32)>,
    /// The picked row was chosen: until then the list starts on its first
    chosen: bool,
    offset: usize,
    /// The picked action, while the keys walk the picked friend's
    action: Option<usize>,
    typing: Option<Typing>,
    /// To be removed, once Enter says yes
    asking: Option<Friend>,
    note: Option<String>,
}

/// The top line's note
pub(super) fn summary(friends: &FriendList) -> String {
    let online = friends.friends.iter().filter(|f| f.online).count();
    format!("{online} / {} online", friends.friends.len())
}

impl Friends {
    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    pub fn asking(&self) -> bool {
        self.asking.is_some()
    }

    /// Escape: out of a question, a field, a friend's actions; false when there was none
    pub fn back(&mut self) -> bool {
        self.note = None;
        self.asking.take().is_some() || self.typing.take().is_some() || self.action.take().is_some()
    }

    pub fn leave(&mut self) {
        *self = Self::default();
    }

    fn friend<'a>(&self, friends: &'a FriendList) -> Option<&'a Friend> {
        let list = listed(friends);
        match self.picked {
            Some((aid, gid)) => list.into_iter().find(|f| (f.aid, f.gid) == (aid, gid)),
            None if self.chosen => None,
            None => list.first().copied(),
        }
    }

    pub fn footer(&self, ctx: &BuildCtx) -> (String, Vec<Hint>) {
        if let Some(friend) = &self.asking {
            let question = format!("Take {} off your friends?", friend.name);
            return (question, vec![Hint::ENTER_YES, Hint::ESC_NO]);
        }
        let enter = |verb| Hint::tap("Enter", verb, Key::Enter);
        if let Some(t) = &self.typing {
            let (help, verb) = match &t.whisper_to {
                Some(name) => (format!("Whisper to {name}: type it, Enter sends."), "send"),
                None => ("The name of the player to ask.".to_string(), "ask"),
            };
            // "Sent to …" stays until the next message is begun
            let note = self.note.clone().filter(|_| t.input.text.is_empty());
            return (note.unwrap_or(help), vec![enter(verb), Hint::CANCEL]);
        }
        let friend = self.friend(ctx.friends);
        let (help, verb) = match (friend, self.action) {
            (Some(f), Some(i)) => match actions(f).get(i) {
                Some(Action::Whisper) => (format!("Send {} a private message.", f.name), "choose"),
                _ => (format!("Take {} off your friends.", f.name), "choose"),
            },
            (Some(f), None) if f.online => (format!("{} is online.", f.name), "actions"),
            (Some(f), None) => (format!("{} is offline.", f.name), "actions"),
            (None, _) => ("Ask a player to be your friend, by name.".into(), "add"),
        };
        let hints = vec![Hint::MOVE, enter(verb), Hint::BACK];
        (self.note.clone().unwrap_or(help), hints)
    }

    pub fn build(
        &mut self,
        ui: &mut UiFrame,
        ctx: &BuildCtx,
        area: Rect,
        keys: &Keys,
        events: &mut Vec<GameEvent>,
    ) {
        // a question or a field has the keys to itself
        let busy = self.typing.is_some() || self.asking.is_some();
        let free = if busy { Keys::default() } else { *keys };
        self.answer(keys, events);
        self.type_keys(ui, keys, events);

        let list = listed(ctx.friends);
        // the friends, then the row that adds one
        let rows = list.len() + 1;
        let friend = self.friend(ctx.friends);
        let before = friend.map_or(list.len(), |f| {
            list.iter()
                .position(|l| (l.aid, l.gid) == (f.aid, f.gid))
                .unwrap_or(0)
        });
        let mut picked = before;
        let mut open = false;
        let mut chosen = None;
        match self.action.zip(friend) {
            Some((i, f)) => {
                let acts = actions(f);
                let i = frame::step(&free, i, acts.len());
                self.action = Some(i);
                chosen = free.enter.then_some(i);
                if free.up || free.down {
                    self.note = None;
                }
            }
            None => {
                self.action = None;
                picked = frame::step(&free, before, rows);
                open = free.enter;
            }
        }

        let column = Rect::new(area.x, area.y, (area.w * LIST_SHARE).floor(), area.h);
        let visible = (column.h / ROW_H).floor() as usize;
        let follow = before != picked;
        frame::scroll(ui, column, &mut self.offset, picked, rows, visible, follow);
        for slot in 0..visible.min(rows.saturating_sub(self.offset)) {
            let i = self.offset + slot;
            let rect = Rect::new(column.x, column.y + slot as f32 * ROW_H, column.w, ROW_H);
            let id = WidgetId(ROW_BASE_ID + slot as u32);
            let resp = frame::row(ui, id, rect, i == picked);
            friend_row(ui, rect, list.get(i).copied());
            if (resp.clicked() || resp.double_clicked()) && !self.asking() {
                picked = i;
                open |= resp.double_clicked();
            }
        }
        if picked != before {
            (self.action, self.typing, self.note) = (None, None, None);
        }
        let friend = list.get(picked).copied();
        self.picked = friend.map(|f| (f.aid, f.gid));
        self.chosen = true;

        let x = column.x + column.w + COLUMN_GAP;
        let detail = Rect::new(x, column.y, area.x + area.w - x, column.h);
        let Some(friend) = friend else {
            if (self.add_detail(ui, detail) || open) && self.typing.is_none() && !self.asking() {
                self.typing = Some(Typing::new(None));
                self.note = None;
            }
            return;
        };
        if let Some(i) = self.friend_detail(ui, friend, detail) {
            self.action = Some(i);
            chosen = Some(i);
        }
        if open && self.typing.is_none() {
            self.action = Some(0);
            self.note = None;
        }
        match chosen.and_then(|i| actions(friend).get(i)) {
            Some(Action::Whisper) => {
                self.typing = Some(Typing::new(Some(friend.name.clone())));
                self.note = None;
            }
            Some(Action::Remove) => {
                self.asking = Some(friend.clone());
                self.typing = None;
            }
            None => {}
        }
    }

    fn answer(&mut self, keys: &Keys, events: &mut Vec<GameEvent>) {
        if keys.enter
            && let Some(friend) = self.asking.take()
        {
            self.action = None;
            let (aid, gid) = (friend.aid, friend.gid);
            events.push(GameEvent::RequestDeleteFriend { aid, gid });
        }
    }

    fn type_keys(&mut self, ui: &mut UiFrame, keys: &Keys, events: &mut Vec<GameEvent>) {
        let Some(t) = &mut self.typing else {
            return;
        };
        ui.typing(false);
        t.input.process_keys(ui.ctx);
        if !keys.enter {
            return;
        }
        let text = t.input.text.trim().to_string();
        match &t.whisper_to {
            _ if text.is_empty() => self.typing = None,
            // the field stays for the next message; an empty one closes
            Some(name) => {
                self.note = Some(format!("Sent to {name}."));
                let name = name.clone();
                events.push(GameEvent::RequestSendWhisper {
                    name,
                    message: text,
                });
                t.input = TextInput::new(MESSAGE_MAX, false);
            }
            None => {
                self.note = Some(format!("Asked {text}. They are listed once they accept."));
                events.push(GameEvent::RequestAddFriend { name: text });
                self.typing = None;
            }
        }
    }

    /// The picked friend: who, online or not, their actions, the message being typed; returns the action tapped
    fn friend_detail(&self, ui: &mut UiFrame, f: &Friend, area: Rect) -> Option<usize> {
        let line = style::line(ui);
        let name = style::fit_bold(ui, &f.name, area.w);
        let baseline = style::baseline(ui, area.y);
        style::text_bold(ui, area.x, baseline, &name, style::TEXT);
        let mut y = area.y + line + 4.0;
        style::text(ui, area.x, style::baseline(ui, y), state(f), style::DIM);
        y += line + SECTION_GAP;

        let mut tapped = None;
        y = frame::section(ui, area.x, y, area.w, "Actions");
        for (i, action) in actions(f).iter().enumerate() {
            let rect = Rect::new(area.x, y, area.w, ROW_H);
            let picked = self.action == Some(i);
            let resp = frame::row(ui, WidgetId(ACTION_BASE_ID + i as u32), rect, picked);
            let color = if picked || resp.hovered() {
                style::TEXT
            } else {
                style::DIM
            };
            let baseline = frame::row_baseline(ui, rect);
            style::text(ui, rect.x + ROW_TEXT, baseline, action.label(), color);
            if resp.clicked() && !self.asking() {
                tapped = Some(i);
            }
            y += ROW_H;
        }
        let message = self
            .typing
            .as_ref()
            .filter(|t| t.whisper_to.as_ref() == Some(&f.name));
        if let Some(t) = message {
            y = frame::section(ui, area.x, y + SECTION_GAP, area.w, "Message");
            let rect = Rect::new(area.x, y, area.w, ROW_H);
            field(ui, rect, Some(&t.input), "", "");
        }
        tapped
    }

    /// The row that adds a friend, picked: what it does and the name's field; whether that was tapped
    fn add_detail(&self, ui: &mut UiFrame, area: Rect) -> bool {
        let mut y = frame::section(ui, area.x, area.y, area.w, "Add a friend");
        for row in style::wrap(ui, ADD_HELP, area.w) {
            style::text(ui, area.x, style::baseline(ui, y), &row, style::DIM);
            y += style::line(ui);
        }
        let rect = Rect::new(area.x, y + SECTION_GAP, area.w, ROW_H);
        let resp = ui.interact(WidgetId(ACTION_BASE_ID), rect);
        let input = self.typing.as_ref().map(|t| &t.input);
        field(ui, rect, input, "", "Enter to type a name");
        resp.clicked()
    }
}

fn state(f: &Friend) -> &'static str {
    if f.online { "Online" } else { "Offline" }
}

fn friend_row(ui: &mut UiFrame, rect: Rect, friend: Option<&Friend>) {
    let baseline = frame::row_baseline(ui, rect);
    let x = rect.x + ROW_TEXT;
    let name_x = x + DOT + 10.0;
    let Some(f) = friend else {
        style::text(ui, name_x, baseline, ADD_ROW, style::ACCENT);
        return;
    };
    style::dot(
        ui,
        x,
        rect.y + ((rect.h - DOT) / 2.0).floor(),
        DOT,
        f.online,
    );
    let right = rect.x + rect.w - 8.0;
    let color = if f.online { style::TEXT } else { style::DIM };
    style::text_right(ui, right, baseline, state(f), style::DIM);
    let name_w = right - style::measure(ui, state(f)) - 12.0 - name_x;
    let name = style::fit(ui, &f.name, name_w);
    style::text(ui, name_x, baseline, &name, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostalre_game::character::Character;
    use nostalre_game::data_table::DataTable;
    use nostalre_ui::context::UiContext;
    use nostalre_ui::state::StateCache;
    use nostalre_ui::test_support::test_frame;

    fn friends() -> FriendList {
        let friend = |aid, name: &str, online| Friend {
            aid,
            gid: aid + 100,
            name: name.into(),
            online,
        };
        FriendList {
            friends: vec![friend(1, "Away", false), friend(2, "Here", true)],
        }
    }

    fn press(page: &mut Friends, list: &FriendList, key: fn(&mut Keys)) -> Vec<GameEvent> {
        let mut character = Character::new();
        let data = DataTable::new();
        let mut ctx = BuildCtx::test(&mut character, &data);
        ctx.friends = list;
        let mut state = StateCache::new();
        let mut ui_ctx = UiContext::new(853.0, 640.0);
        let mut ui = test_frame(&mut ui_ctx, &mut state);
        let mut keys = Keys::default();
        key(&mut keys);
        let mut events = Vec::new();
        let area = Rect::new(40.0, 60.0, 770.0, 480.0);
        page.build(&mut ui, &ctx, area, &keys, &mut events);
        page.footer(&ctx);
        events
    }

    #[test]
    fn a_controller_whispers_removes_and_adds() {
        let list = friends();
        let mut page = Friends::default();
        let enter: fn(&mut Keys) = |k| k.enter = true;
        let down: fn(&mut Keys) = |k| k.down = true;
        // the one online is listed first: its actions, Whisper, a message
        press(&mut page, &list, enter);
        press(&mut page, &list, enter);
        assert!(page.is_typing());
        page.typing.as_mut().unwrap().input.text = "hello".into();
        let events = press(&mut page, &list, enter);
        assert!(matches!(&events[..],
            [GameEvent::RequestSendWhisper { name, message }] if name == "Here" && message == "hello"));
        assert!(page.back() && page.back() && !page.back());

        // the one offline can only be removed, once asked
        press(&mut page, &list, down);
        press(&mut page, &list, enter);
        assert!(press(&mut page, &list, enter).is_empty() && page.asking());
        let events = press(&mut page, &list, enter);
        assert!(matches!(
            events[..],
            [GameEvent::RequestDeleteFriend { aid: 1, gid: 101 }]
        ));

        press(&mut page, &list, down);
        press(&mut page, &list, enter);
        page.typing.as_mut().unwrap().input.text = "Gllien".into();
        let events = press(&mut page, &list, enter);
        assert!(matches!(&events[..], [GameEvent::RequestAddFriend { name }] if name == "Gllien"));
        assert!(!page.is_typing());
    }

    /// Someone logging in goes up the list; the pick stays with whom it was on
    #[test]
    fn the_pick_follows_its_friend() {
        let mut list = friends();
        let mut page = Friends::default();
        press(&mut page, &list, |k| k.down = true);
        assert_eq!(page.friend(&list).unwrap().name, "Away");
        list.set_state(1, 101, true);
        press(&mut page, &list, |_| {});
        assert_eq!(page.friend(&list).unwrap().name, "Away");
        list.remove(1, 101);
        press(&mut page, &list, |_| {});
        press(&mut page, &FriendList::default(), |_| {});
        assert!(page.friend(&FriendList::default()).is_none());
    }
}
