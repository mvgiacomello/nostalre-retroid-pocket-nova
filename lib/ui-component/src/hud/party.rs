//! Top left, down the screen: the party's other members, the companions (homunculus, mercenary, pet
//! last), what is attacking you. The chat stands under it, so on a small screen the rows get smaller.
use super::Unit;
use super::forge;
use super::style::{self, Fill};
use crate::BuildCtx;
use nostalre_game::character::job_class_name;
use nostalre_game::pet::IntimacyState;
use nostalre_ui::frame::UiFrame;
use nostalre_ui::rect::Rect;

const LEFT: f32 = 16.0;
pub(super) const TOP: f32 = 14.0;
const WIDTH: f32 = 270.0;
pub(super) const RIGHT_EDGE: f32 = LEFT + WIDTH;
const NUMBER_W: f32 = 16.0;
const BADGE: f32 = 36.0;
const BADGE_GAP: f32 = 8.0;
const TEXT_X: f32 = LEFT + NUMBER_W + BADGE + BADGE_GAP;
const NOTE_GAP: f32 = 8.0;
const ROW_GAP: f32 = 11.0;
const SECTION_GAP: f32 = 18.0;
const HP_H: f32 = 8.0;
const SP_H: f32 = 5.0;
const BAR_GAP: f32 = 2.0;
const HEADING_GAP: f32 = 2.0;
const MAX_ATTACKERS: usize = 6;
/// Named at least, or the list goes beside the party
const LEAST_ATTACKERS: usize = 3;
const SMALL_ROW_GAP: f32 = 2.0;
const SMALL_LEAD_W: f32 = 34.0;
const SMALL_BAR_W: f32 = 54.0;

/// One row: who, a right-hand note, and the bars under the name
struct Row<'a> {
    number: Option<usize>,
    badge: String,
    name: &'a str,
    note: String,
    note_color: [f32; 4],
    bars: Vec<(f32, Fill, f32)>,
    dim: bool,
}

impl<'a> Row<'a> {
    /// A homunculus or a mercenary: its level, HP and SP
    fn companion(
        badge: &str,
        name: &'a str,
        level: i16,
        hp: [u32; 2],
        sp: [u32; 2],
        dim: bool,
    ) -> Self {
        Row {
            number: None,
            badge: badge.into(),
            name,
            note: format!("Lv {level}"),
            note_color: style::DIM,
            bars: vec![
                (style::ratio(hp[0], hp[1]), style::HP, HP_H),
                (style::ratio(sp[0], sp[1]), style::SP, SP_H),
            ],
            dim,
        }
    }
}

/// A job's badge: the initials of its name, or its first two letters
fn job_badge(job: u16) -> String {
    let name = job_class_name(job);
    let words: Vec<&str> = name.split_whitespace().collect();
    if words.len() > 1 {
        words
            .iter()
            .filter_map(|w| w.chars().next())
            .take(3)
            .collect()
    } else {
        name.chars().take(2).collect()
    }
}

/// Draws the party and the companions and returns the y under them, if there are any; they get a line each when they
/// would reach below `lowest`, where the chat needs its place
pub fn build(ui: &mut UiFrame, ctx: &BuildCtx, lowest: f32) -> Option<f32> {
    let mut members = Vec::new();
    if let Some(party) = ctx.party {
        let others = party.members.iter().filter(|m| m.aid != ctx.local_aid);
        for (i, m) in others.enumerate() {
            let (note, note_color) = if !m.online {
                ("offline".to_string(), style::DIM)
            } else if m.dead {
                ("dead".to_string(), style::WARN)
            } else {
                (format!("Lv {}", m.base_level), style::DIM)
            };
            let bars = match (m.hp, m.max_hp) {
                (Some(hp), Some(max)) if m.online => vec![(style::ratio(hp, max), style::HP, HP_H)],
                _ => Vec::new(),
            };
            members.push(Row {
                number: Some(i + 1),
                badge: job_badge(m.class),
                name: &m.name,
                note,
                note_color,
                bars,
                dim: !m.online,
            });
        }
    }

    let mut companions = Vec::new();
    if let Some(h) = ctx.homunculus {
        let (hp, sp) = ([h.hp, h.max_hp], [h.sp, h.max_sp]);
        companions.push(Row::companion(
            "HOM",
            &h.name,
            h.level,
            hp,
            sp,
            !h.is_alive(),
        ));
    }
    if let Some(m) = ctx.mercenary {
        let (hp, sp) = ([m.hp, m.max_hp], [m.sp, m.max_sp]);
        companions.push(Row::companion("MER", &m.name, m.level, hp, sp, false));
    }
    if ctx.pet.gid.is_some() {
        let fullness = f32::from(ctx.pet.hunger.clamp(0, 100)) / 100.0;
        companions.push(Row {
            number: None,
            badge: "PET".into(),
            name: &ctx.pet.name,
            note: IntimacyState::from_value(ctx.pet.intimacy).label().into(),
            note_color: style::DIM,
            bars: vec![(fullness, style::HUNGER, SP_H)],
            dim: false,
        });
    }
    if members.is_empty() && companions.is_empty() {
        return None;
    }
    let mut sections = Vec::new();
    if let Some(party) = ctx.party.filter(|_| !members.is_empty()) {
        sections.push((format!("Party · {}", party.name), members));
    }
    if !companions.is_empty() {
        sections.push(("Pet & Helpers".to_string(), companions));
    }
    let tall: f32 = sections
        .iter()
        .map(|(_, rows)| SECTION_GAP + section_h(ui, rows))
        .sum();
    let small = TOP - SECTION_GAP + tall > lowest;
    let mut y = TOP - SECTION_GAP;
    for (heading, rows) in &sections {
        let (from, top) = (ui.draw_calls.len(), y + SECTION_GAP);
        y = section(ui, top, heading, rows, small);
        forge::plate_behind(ui, from, Rect::new(LEFT, top, WIDTH, y - top));
    }
    Some(y)
}

/// The place for the monsters attacking the player: under the party down to `lowest`, else beside it, from
/// `beside` (its top left corner) with `beside_w` for the names
pub struct AttackersPlace {
    pub top: f32,
    pub lowest: f32,
    pub beside: (f32, f32),
    pub beside_w: f32,
}

impl AttackersPlace {
    /// Where the list goes and how wide it is, and how many of `count` it names
    fn list(&self, line: f32, count: usize) -> (f32, f32, f32, usize) {
        let want = count.min(MAX_ATTACKERS);
        let room = self.lowest - self.top - line - HEADING_GAP;
        let rows = (room / line).max(0.0) as usize;
        if rows >= want.min(LEAST_ATTACKERS) {
            (LEFT, self.top, WIDTH, want.min(rows))
        } else {
            let (x, y) = self.beside;
            (x, y, self.beside_w.min(WIDTH), want.min(LEAST_ATTACKERS))
        }
    }
}

/// "Attacking you" and their names, with how many there are when not all are named. Returns the y under them when
/// they stand beside the party
pub fn attackers(ui: &mut UiFrame, attackers: &[Unit], place: AttackersPlace) -> Option<f32> {
    if attackers.is_empty() {
        return None;
    }
    let line = style::line(ui);
    let (x, mut y, w, shown) = place.list(line, attackers.len());
    let heading = if shown < attackers.len() {
        let all = format!("Attacking you · {}", attackers.len());
        // this look cuts what does not fit, and how many there are is at the end
        if forge::chosen(ui) && style::heading_width(ui, &all) > w {
            format!("Foes · {}", attackers.len())
        } else {
            all
        }
    } else {
        "Attacking you".to_string()
    };
    let (from, top) = (ui.draw_calls.len(), y);
    style::heading_rule(ui, x, y, w, &heading);
    y += line + HEADING_GAP;
    for unit in attackers.iter().take(shown) {
        let baseline = style::baseline(ui, y);
        let pct = unit.hp.map(style::percent);
        let pct_w = pct
            .as_deref()
            .map_or(0.0, |p| style::measure(ui, p) + NOTE_GAP);
        let name = style::fit(ui, &unit.name, w - pct_w);
        style::text(ui, x, baseline, &name, style::TEXT);
        if let Some(pct) = pct {
            style::text_right(ui, x + w, baseline, &pct, style::DIM);
        }
        y += line;
    }
    forge::plate_behind(ui, from, Rect::new(x, top, w, y - top));
    (x > LEFT).then_some(y)
}

fn row_h(ui: &UiFrame, row: &Row) -> f32 {
    let bars_h: f32 = row.bars.iter().map(|(_, _, h)| h + BAR_GAP).sum();
    (style::line(ui) + bars_h).max(BADGE)
}

fn section_h(ui: &UiFrame, rows: &[Row]) -> f32 {
    let rows_h: f32 = rows.iter().map(|row| row_h(ui, row) + ROW_GAP).sum();
    style::line(ui) + 4.0 + rows_h - ROW_GAP
}

/// A heading and its rows; returns the y under them. `small`: a line each, its first bar beside the name
fn section(ui: &mut UiFrame, top: f32, heading: &str, rows: &[Row], small: bool) -> f32 {
    let line = style::line(ui);
    style::heading_rule(ui, LEFT, top, WIDTH, heading);
    let mut y = top + line + 4.0;
    if small {
        for row in rows {
            small_row(ui, y, row);
            y += line + SMALL_ROW_GAP;
        }
        return y - SMALL_ROW_GAP;
    }
    for row in rows {
        let row_h = row_h(ui, row);
        let badge_y = y + ((row_h - BADGE) / 2.0).floor();
        let baseline = style::baseline(ui, y);
        if let Some(n) = row.number {
            let number_baseline = style::baseline(ui, badge_y + ((BADGE - line) / 2.0).floor());
            style::text(ui, LEFT, number_baseline, &n.to_string(), style::ACCENT);
        }
        style::badge(ui, LEFT + NUMBER_W, badge_y, BADGE, &row.badge);
        let name_color = if row.dim { style::DIM } else { style::TEXT };
        let note_w = style::measure(ui, &row.note) + NOTE_GAP;
        let name = style::fit(ui, row.name, RIGHT_EDGE - TEXT_X - note_w);
        style::text(ui, TEXT_X, baseline, &name, name_color);
        style::text_right(ui, RIGHT_EDGE, baseline, &row.note, row.note_color);
        let mut bar_y = y + line;
        for &(ratio, fill, h) in &row.bars {
            style::bar(
                ui,
                Rect::new(TEXT_X, bar_y, RIGHT_EDGE - TEXT_X, h),
                ratio,
                fill,
            );
            bar_y += h + BAR_GAP;
        }
        y += row_h + ROW_GAP;
    }
    y - ROW_GAP
}

fn small_row(ui: &mut UiFrame, y: f32, row: &Row) {
    let line = style::line(ui);
    let baseline = style::baseline(ui, y);
    let lead = row.number.map_or(row.badge.clone(), |n| n.to_string());
    style::text(ui, LEFT, baseline, &lead, style::ACCENT);
    let name_x = LEFT + SMALL_LEAD_W;
    let bar_x = RIGHT_EDGE - SMALL_BAR_W;
    let note_w = style::measure(ui, &row.note);
    let note_right = bar_x - NOTE_GAP;
    style::text_right(ui, note_right, baseline, &row.note, row.note_color);
    let color = if row.dim { style::DIM } else { style::TEXT };
    let name = style::fit(ui, row.name, note_right - note_w - NOTE_GAP - name_x);
    style::text(ui, name_x, baseline, &name, color);
    if let Some(&(ratio, fill, h)) = row.bars.first() {
        let bar_y = y + ((line - h) / 2.0).floor();
        style::bar(ui, Rect::new(bar_x, bar_y, SMALL_BAR_W, h), ratio, fill);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_badge_is_its_initials_or_first_letters() {
        assert_eq!(job_badge(4252), "DK");
        assert_eq!(job_badge(4218), "Su");
    }
}
