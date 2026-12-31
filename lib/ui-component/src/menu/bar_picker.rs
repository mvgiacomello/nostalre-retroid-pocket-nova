//! Putting a skill or an item on the skill bar from the menu: the bar drawn over the screen, a slot picked with the
//! arrows or a tap. To a keyboard it is four rows of nine under their keys, to a controller its three sets of twelve, by
//! the shoulders held and the face button pressed. What it sends is what a drop on the bar sends (`hotkey_bar::assign_*`).
//! A skill whose level can be picked (Teleport, Heal...) goes on at the level shown by the heading, stepped with
//! the shoulders or a tap on its arrows, as kRO's skill window picks it before a drag.
use super::SLOT_BASE_ID;
use super::frame::{self, Hint, Key, Keys, Textures};
use crate::BuildCtx;
use crate::game::hotkey_bar::{
    DOCK_GAP, DOCK_ICON, DOCK_SLOT, assign_item, assign_skill, assign_skill_at, clear_slot,
    slot_key,
};
use crate::hud::forge;
use crate::hud::style;
use nostalre_game::data_table::skill_name_table::format_skill_display_name;
use nostalre_game::event::GameEvent;
use nostalre_game::hotkey::{
    HOTKEY_COLS, HOTKEY_TOTAL, HotkeySlotContent, PAD_GROUPS, PAD_SET_SLOTS,
};
use nostalre_game::skill::{SkillEnum, skill_icon_path};
use nostalre_ui::draw;
use nostalre_ui::frame::{UiFrame, WidgetId};
use nostalre_ui::rect::Rect;

/// A slot whose item is not in the bag or whose skill is not learnt: still shown, so it is not put over blind
const ABSENT: [f32; 4] = [1.0, 1.0, 1.0, 0.35];
const KEY_GAP: f32 = 4.0;
const ROW_GAP: f32 = 22.0;
/// Between a controller's groups of four, and between its sets
const GROUP_GAP: f32 = 18.0;
const SET_GAP: f32 = 12.0;
/// The level's arrows, past the slots in the picker's range
const LEVEL_DOWN_ID: WidgetId = WidgetId(SLOT_BASE_ID + 40);
const LEVEL_UP_ID: WidgetId = WidgetId(SLOT_BASE_ID + 41);
const LEVEL_GAP: f32 = 10.0;

/// What goes on the bar
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ToBar {
    /// An inventory item, as long as that index still holds it
    Item {
        index: u16,
        item_id: u32,
    },
    Skill(SkillEnum),
}

/// Where the slots go: a row of the keyboard's nine keys, or a controller's set with its groups' names over it
struct Grid {
    pad: bool,
    cols: usize,
    x: f32,
    top: f32,
    w: f32,
    slot: f32,
    row_h: f32,
    /// Over a row's slots, for a controller's groups
    head_h: f32,
}

impl Grid {
    fn new(ui: &UiFrame, area: Rect) -> Self {
        let pad = ui.ctx.pad_labels;
        let (cols, slot, w, head_h, row_h, gap) = if pad {
            let gaps = (PAD_SET_SLOTS - PAD_GROUPS) as f32 * DOCK_GAP
                + (PAD_GROUPS - 1) as f32 * GROUP_GAP;
            let cols = PAD_SET_SLOTS as f32;
            let slot = ((area.w - gaps) / cols).floor().clamp(DOCK_ICON, DOCK_SLOT);
            let head_h = style::tag_height(ui) + KEY_GAP;
            let row_h = head_h + slot + KEY_GAP + style::line(ui) + SET_GAP;
            let w = cols * slot + gaps;
            (PAD_SET_SLOTS, slot, w, head_h, row_h, SET_GAP)
        } else {
            let w = HOTKEY_COLS as f32 * (DOCK_SLOT + DOCK_GAP) - DOCK_GAP;
            let row_h = DOCK_SLOT + KEY_GAP + ui.atlas.line_height + ROW_GAP;
            (HOTKEY_COLS, DOCK_SLOT, w, 0.0, row_h, ROW_GAP)
        };
        let h = (HOTKEY_TOTAL / cols) as f32 * row_h - gap;
        let heading = style::line(ui) + 12.0;
        Self {
            pad,
            cols,
            x: area.x + ((area.w - w) / 2.0).floor().max(0.0),
            top: area.y + ((area.h - h - heading) / 2.0).floor().max(0.0) + heading,
            w,
            slot,
            row_h,
            head_h,
        }
    }

    fn rect(&self, slot: usize) -> Rect {
        let (row, col) = (slot / self.cols, slot % self.cols);
        let mut x = self.x + col as f32 * (self.slot + DOCK_GAP);
        if self.pad {
            x += (col / 4) as f32 * (GROUP_GAP - DOCK_GAP);
        }
        let y = self.top + row as f32 * self.row_h + self.head_h;
        Rect::new(x, y, self.slot, self.slot)
    }

    /// The slot an arrow goes to from `slot`, wrapping round
    fn step(&self, slot: usize, keys: &Keys) -> usize {
        let rows = HOTKEY_TOTAL / self.cols;
        let (mut row, mut col) = (slot / self.cols, slot % self.cols);
        if keys.up {
            row = (row + rows - 1) % rows;
        } else if keys.down {
            row = (row + 1) % rows;
        }
        if keys.left {
            col = (col + self.cols - 1) % self.cols;
        } else if keys.right {
            col = (col + 1) % self.cols;
        }
        row * self.cols + col
    }

    /// A controller's sets by number, their groups by the shoulders to hold; `picked`'s own is lit
    fn draw_heads(&self, ui: &mut UiFrame, picked: usize) {
        if !self.pad {
            return;
        }
        let caps = ui.ctx.pad_caps;
        let both = format!("{}+{}", caps.l1, caps.r1);
        let shoulders = [caps.l1, &both, caps.r1];
        for first in (0..HOTKEY_TOTAL).step_by(4) {
            let (left, right) = (self.rect(first), self.rect(first + 3));
            let top = left.y - self.head_h;
            let group = first % PAD_SET_SLOTS / 4;
            if group == 0 {
                let set = format!("Set {}", first / PAD_SET_SLOTS + 1);
                style::text(ui, left.x, style::baseline(ui, top - 1.0), &set, style::DIM);
            }
            let centre = (left.x + right.x + right.w) / 2.0;
            style::tag(ui, centre, top, shoulders[group], picked / 4 == first / 4);
        }
    }

    /// What fires `slot`, under it: its key, or the face button
    fn draw_key(&self, ui: &mut UiFrame, slot: usize, rect: Rect) {
        let top = rect.y + rect.h + KEY_GAP;
        if self.pad {
            let caps = &ui.ctx.pad_caps;
            let cap = [caps.y, caps.x, caps.b, caps.a][slot % 4];
            let w = style::key_cap_width(ui, cap);
            style::key_cap(ui, rect.x + ((rect.w - w) / 2.0).floor(), top, cap);
        } else if let Some(code) = slot_key(slot) {
            let label = ui.ctx.key_labels.display(code);
            let w = ui.atlas.measure_text(&label);
            let x = rect.x + ((rect.w - w) / 2.0).floor();
            style::outlined(ui, x, top + ui.atlas.ascent, &label, style::DIM);
        }
    }
}

pub(super) struct BarPicker {
    what: ToBar,
    slot: usize,
    /// The level the skill goes on at and the highest learnt, where its level can be picked
    level: Option<(i16, i16)>,
}

impl BarPicker {
    pub fn new(what: ToBar, ctx: &BuildCtx) -> Self {
        let level = match what {
            ToBar::Skill(skill) => pickable_levels(ctx, skill),
            ToBar::Item { .. } => None,
        };
        Self {
            what,
            slot: 0,
            level,
        }
    }

    /// What is going on the bar, by name; `None` once the item has gone from the bag
    fn name<'a>(&self, ctx: &'a BuildCtx) -> Option<&'a str> {
        match self.what {
            ToBar::Item { index, item_id } => ctx
                .character
                .inventory
                .get_item(index)
                .filter(|i| i.item_id == item_id)
                .map(|i| i.name.as_str()),
            ToBar::Skill(skill) => Some(format_skill_display_name(
                skill,
                ctx.data.skill_name.as_ref(),
            )),
        }
    }

    pub fn footer(&self, ctx: &BuildCtx) -> (String, Vec<Hint>) {
        let name = self.name(ctx).unwrap_or_default();
        let mut hints = vec![Hint::MOVE];
        let help = match self.level {
            Some((level, _)) => {
                hints.push(Hint::LEVEL);
                format!("Put {name} Lv {level} on a slot.")
            }
            None => format!("Put {name} on a slot."),
        };
        hints.extend([
            Hint::tap("Enter", "put", Key::Enter),
            Hint::tap("Del", "empty slot", Key::Remove),
            Hint::CANCEL,
        ]);
        (help, hints)
    }

    /// Draws the bar over `area`; true once the skill or item is on it, or the item is gone
    pub fn build(
        &mut self,
        ui: &mut UiFrame,
        ctx: &mut BuildCtx,
        area: Rect,
        keys: &Keys,
        textures: &mut Textures,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        if self.name(ctx).is_none() {
            return true;
        }
        frame::shade(ui, area);

        let grid = Grid::new(ui, area);
        self.slot = grid.step(self.slot, keys);

        let y0 = grid.top - style::line(ui) - 12.0;
        let stepper_w = self.level_stepper(ui, keys, grid.x + grid.w, y0);
        let rule_w = if stepper_w > 0.0 {
            grid.w - stepper_w - LEVEL_GAP
        } else {
            grid.w
        };
        style::heading_rule(ui, grid.x, y0, rule_w, "Skill bar");
        grid.draw_heads(ui, self.slot);

        let mut put = keys.enter.then_some(self.slot);
        for slot in 0..HOTKEY_TOTAL {
            let rect = grid.rect(slot);
            let resp = ui.interact(WidgetId(SLOT_BASE_ID + slot as u32), rect);
            if slot == self.slot {
                style::push_white(
                    ui,
                    draw::rounded_rect(
                        rect.x - 2.0,
                        rect.y - 2.0,
                        rect.w + 4.0,
                        rect.h + 4.0,
                        7.0,
                        style::ACCENT,
                    ),
                );
            }
            // the ring hides behind this look's irons: the slot itself lights up
            let lit = slot == self.slot && forge::chosen(ui);
            style::slot(ui, rect, resp.hovered() || lit);
            if let Some((path, tint)) = slot_icon(ctx, ctx.character.hotkeys.get_slot(slot)) {
                textures.want(&path);
                let pad = ((rect.w - DOCK_ICON) / 2.0).floor();
                let icon = Rect::new(rect.x + pad, rect.y + pad, DOCK_ICON, DOCK_ICON);
                frame::image(ui, icon, path, tint);
            }
            if let HotkeySlotContent::Skill { level, .. } = ctx.character.hotkeys.get_slot(slot)
                && level > 0
            {
                // the level the slot casts at, in the corner as the bar shows it
                let (right, baseline) = (rect.x + rect.w - 5.0, rect.y + rect.h - 5.0);
                style::text_right(ui, right, baseline, &level.to_string(), style::TEXT);
            }
            grid.draw_key(ui, slot, rect);
            if resp.clicked() {
                self.slot = slot;
                put = Some(slot);
            }
        }

        if keys.remove {
            events.push(clear_slot(ctx.character, self.slot));
        }
        let Some(slot) = put else {
            return false;
        };
        let character = &mut *ctx.character;
        let use_levels = ctx.data.skill_use_level.as_ref();
        let event = match (self.what, self.level) {
            (ToBar::Item { index, .. }, _) => assign_item(character, slot, index),
            (ToBar::Skill(skill), Some((level, _))) => {
                // kept as the skill's level, as kRO's skill window keeps the one picked
                if let Some(learned) = character.skills.get_skill_mut(skill) {
                    learned.selected_level = level;
                }
                assign_skill_at(character, use_levels, slot, skill, level)
            }
            (ToBar::Skill(skill), None) => assign_skill(character, use_levels, slot, skill),
        };
        events.extend(event);
        true
    }

    /// The level, stepped by the shoulders or a tap on its arrows, drawn ending at `right` on the heading's
    /// line; returns its width, 0 without a level to pick
    fn level_stepper(&mut self, ui: &mut UiFrame, keys: &Keys, right: f32, top: f32) -> f32 {
        let Some((level, max)) = &mut self.level else {
            return 0.0;
        };
        let (mut down, mut up) = (keys.prev_tab, keys.next_tab);

        let line = style::line(ui);
        let size = (line * 0.5).floor();
        let caret_w = (size * 0.8).round();
        // as wide as its widest label, so the arrows stay put as the level steps
        let label_w = style::measure(ui, &format!("Lv {max} / {max}"));
        let w = caret_w + LEVEL_GAP + label_w + LEVEL_GAP + caret_w;
        let x = right - w;
        let half = (w / 2.0).floor();
        let (hit_top, hit_h) = (top - 4.0, line + 8.0);
        down |= ui
            .interact(LEVEL_DOWN_ID, Rect::new(x, hit_top, half, hit_h))
            .clicked();
        up |= ui
            .interact(LEVEL_UP_ID, Rect::new(x + half, hit_top, w - half, hit_h))
            .clicked();
        if down {
            *level = (*level - 1).max(1);
        } else if up {
            *level = (*level + 1).min(*max);
        }

        let shade = |on: bool| if on { style::ACCENT } else { style::DIM_MORE };
        let y = top + ((line - size) / 2.0).floor();
        style::caret_left(ui, x, y, size, shade(*level > 1));
        let label = format!("Lv {level} / {max}");
        let centre = x + caret_w + LEVEL_GAP + label_w / 2.0;
        style::text_centered(ui, centre, style::baseline(ui, top), &label, style::TEXT);
        style::caret(ui, right - caret_w, y, size, shade(*level < *max));
        w
    }
}

/// The levels a skill can go on the bar at, from the one last picked: learnt past level 1, and one whose level
/// the player picks (`SkillUseLevelTable`)
fn pickable_levels(ctx: &BuildCtx, skill: SkillEnum) -> Option<(i16, i16)> {
    let learned = ctx.character.skills.get_skill(skill)?;
    let pickable = ctx
        .data
        .skill_use_level
        .as_ref()
        .is_some_and(|t| t.supports_level_select(skill));
    (pickable && learned.level > 1).then(|| (learned.use_level(), learned.level))
}

/// What a slot holds, as its icon: faint when the bar could not use it now (`HotkeyBarWindow` leaves those
/// out; here they show, so a slot is never put over unseen)
fn slot_icon(ctx: &BuildCtx, content: HotkeySlotContent) -> Option<(String, [f32; 4])> {
    let c = &*ctx.character;
    let tint = |there: bool| if there { [1.0; 4] } else { ABSENT };
    match content {
        HotkeySlotContent::Skill { skill, .. } => {
            Some((skill_icon_path(skill), tint(c.skills.knows(skill))))
        }
        HotkeySlotContent::Item { item_id } => {
            let held = c.inventory.find_by_item_id(item_id).is_some();
            Some((ctx.data.item_icon_path(item_id)?, tint(held)))
        }
        HotkeySlotContent::Empty => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostalre_game::character::Character;
    use nostalre_game::data_table::DataTable;
    use nostalre_game::data_table::skill_use_level_table::SkillUseLevelTable;
    use nostalre_game::skill::{SkillData, SkillTargetType};
    use nostalre_ui::context::UiContext;
    use nostalre_ui::state::StateCache;
    use nostalre_ui::test_support::test_frame;

    fn learn(character: &mut Character, skill: SkillEnum, level: i16) {
        character.skills.add_skill(SkillData {
            skill,
            level,
            selected_level: level,
            sp_cost: 10,
            attack_range: 1,
            upgradable: false,
            skill_target_type: SkillTargetType::MySelf,
        });
    }

    /// Teleport picks its level, as the client sets it up with `al_teleport.separate_lvl`
    fn teleport_picks() -> DataTable {
        let mut table = SkillUseLevelTable::from_entries(Default::default());
        table.force_level_select(SkillEnum::AlTeleport);
        let mut data = DataTable::new();
        data.skill_use_level = Some(table);
        data
    }

    fn frame_on(
        picker: &mut BarPicker,
        character: &mut Character,
        data: &DataTable,
        keys: Keys,
    ) -> Vec<GameEvent> {
        frame_with(picker, character, data, keys, false)
    }

    fn frame_with(
        picker: &mut BarPicker,
        character: &mut Character,
        data: &DataTable,
        keys: Keys,
        pad_labels: bool,
    ) -> Vec<GameEvent> {
        let mut ctx = BuildCtx::test(character, data);
        let mut state = StateCache::new();
        let mut ui_ctx = UiContext::new(1280.0, 720.0);
        ui_ctx.pad_labels = pad_labels;
        let mut ui = test_frame(&mut ui_ctx, &mut state);
        let mut events = Vec::new();
        let area = Rect::new(0.0, 0.0, 1280.0, 720.0);
        let mut textures = Textures::default();
        picker.build(&mut ui, &mut ctx, area, &keys, &mut textures, &mut events);
        events
    }

    fn open(what: ToBar, character: &mut Character, data: &DataTable) -> BarPicker {
        BarPicker::new(what, &BuildCtx::test(character, data))
    }

    #[test]
    fn a_skill_goes_on_at_the_level_stepped_to_and_keeps_it() {
        let data = teleport_picks();
        let mut character = Character::new();
        learn(&mut character, SkillEnum::AlTeleport, 2);
        let mut picker = open(ToBar::Skill(SkillEnum::AlTeleport), &mut character, &data);
        assert_eq!(picker.level, Some((2, 2)));

        // never under 1 nor past what is learnt
        for _ in 0..2 {
            let down = Keys {
                prev_tab: true,
                ..Keys::default()
            };
            frame_on(&mut picker, &mut character, &data, down);
        }
        assert_eq!(picker.level, Some((1, 2)));
        let enter = Keys {
            enter: true,
            ..Keys::default()
        };
        let events = frame_on(&mut picker, &mut character, &data, enter);
        assert!(matches!(
            events.as_slice(),
            [GameEvent::RequestHotkeyChange {
                index: 0,
                is_skill: true,
                count: 1,
                ..
            }]
        ));
        let learned = character.skills.get_skill(SkillEnum::AlTeleport).unwrap();
        assert_eq!(learned.use_level(), 1);

        // the next time it starts there; up stops at level 2
        let mut picker = open(ToBar::Skill(SkillEnum::AlTeleport), &mut character, &data);
        assert_eq!(picker.level, Some((1, 2)));
        for _ in 0..2 {
            let up = Keys {
                next_tab: true,
                ..Keys::default()
            };
            frame_on(&mut picker, &mut character, &data, up);
        }
        assert_eq!(picker.level, Some((2, 2)));
    }

    /// With a controller the bar is its own three sets of twelve, and the D-pad goes as they are drawn
    #[test]
    fn a_controllers_bar_is_its_sets_and_groups() {
        let mut character = Character::new();
        learn(&mut character, SkillEnum::SmBash, 5);
        let data = DataTable::new();
        let bash = ToBar::Skill(SkillEnum::SmBash);
        let mut put_after = |pad_labels: bool, presses: &[fn(&mut Keys)]| {
            let mut picker = open(bash, &mut character, &data);
            for press in presses {
                let mut keys = Keys::default();
                press(&mut keys);
                frame_with(&mut picker, &mut character, &data, keys, pad_labels);
            }
            picker.slot
        };
        let down: fn(&mut Keys) = |k| k.down = true;
        let left: fn(&mut Keys) = |k| k.left = true;
        let up: fn(&mut Keys) = |k| k.up = true;
        // under set 1's first slot stands set 2's; a keyboard's rows are nine long
        assert_eq!(put_after(true, &[down]), PAD_SET_SLOTS);
        assert_eq!(put_after(false, &[down]), HOTKEY_COLS);
        // round the row's end: R1 with the group's last button
        assert_eq!(put_after(true, &[left]), PAD_SET_SLOTS - 1);
        assert_eq!(put_after(true, &[up, left]), HOTKEY_TOTAL - 1);
        assert_eq!(put_after(false, &[up, left]), HOTKEY_TOTAL - 1);
    }

    /// Where a finger was, a second slot was lit beside the picked one
    #[test]
    fn only_the_picked_slot_is_lit_once_the_pointer_is_put_away() {
        let mut character = Character::new();
        learn(&mut character, SkillEnum::SmBash, 5);
        let data = DataTable::new();
        let mut picker = open(ToBar::Skill(SkillEnum::SmBash), &mut character, &data);
        let area = Rect::new(0.0, 0.0, 1280.0, 720.0);
        let mut drawn = |at: Option<(f32, f32)>, away: bool| {
            let mut state = StateCache::new();
            let mut ui_ctx = UiContext::new(1280.0, 720.0);
            ui_ctx.pad_labels = true;
            if let Some(at) = at {
                (ui_ctx.mouse_x, ui_ctx.mouse_y) = at;
            }
            if away {
                ui_ctx.put_pointer_away();
            }
            let mut ui = test_frame(&mut ui_ctx, &mut state);
            let slot = Grid::new(&ui, area).rect(5);
            let mut ctx = BuildCtx::test(&mut character, &data);
            let (mut textures, mut events) = (Textures::default(), Vec::new());
            let keys = Keys::default();
            picker.build(&mut ui, &mut ctx, area, &keys, &mut textures, &mut events);
            let colors: Vec<[f32; 4]> = ui
                .draw_calls
                .iter()
                .flat_map(|c| c.vertices.iter().map(|v| v.color))
                .collect();
            (colors, (slot.x + slot.w / 2.0, slot.y + slot.h / 2.0))
        };
        let (plain, slot) = drawn(None, false);
        assert_ne!(drawn(Some(slot), false).0, plain, "a mouse lights it");
        assert_eq!(drawn(Some(slot), true).0, plain);
    }

    #[test]
    fn a_skill_without_a_level_to_pick_goes_on_as_before() {
        let mut character = Character::new();
        learn(&mut character, SkillEnum::AlTeleport, 2);
        learn(&mut character, SkillEnum::AlHeal, 1);

        // Teleport without the setting; Heal picks its level but has only one learnt
        let data = DataTable::new();
        let teleport = open(ToBar::Skill(SkillEnum::AlTeleport), &mut character, &data);
        assert_eq!(teleport.level, None);
        let mut table = SkillUseLevelTable::from_entries(Default::default());
        table.force_level_select(SkillEnum::AlHeal);
        let mut data = DataTable::new();
        data.skill_use_level = Some(table);
        let mut heal = open(ToBar::Skill(SkillEnum::AlHeal), &mut character, &data);
        assert_eq!(heal.level, None);

        let enter = Keys {
            enter: true,
            ..Keys::default()
        };
        let events = frame_on(&mut heal, &mut character, &data, enter);
        assert!(matches!(
            events.as_slice(),
            [GameEvent::RequestHotkeyChange {
                index: 0,
                is_skill: true,
                count: 1,
                ..
            }]
        ));
    }
}
