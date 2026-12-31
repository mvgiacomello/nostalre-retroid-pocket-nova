//! Top right: ping, the round minimap, where you are, the quests you follow.
use super::HudInput;
use super::touch::Room;
use super::{forge, style};
use crate::BuildCtx;
use crate::helper::format::format_thousands;
use nostalre_ui::frame::{UiFrame, WidgetId};
use nostalre_ui::rect::Rect;

const RIGHT: f32 = 16.0;
const TOP: f32 = 14.0;
const MAP: f32 = 190.0;
const QUESTS_W: f32 = 270.0;
const MAX_QUESTS: usize = 3;
const QUEST_GAP: f32 = 10.0;
const OBJECTIVE_INDENT: f32 = 16.0;
const DOT: f32 = 6.0;
/// How far the place's name reaches left of the minimap, short of the on-screen buttons there
const BESIDE_MINIMAP_GAP: f32 = 4.0;
const MENU_BTN_ID: WidgetId = WidgetId(7000);

/// Draws the corner and returns the minimap's square; the on-screen controls of a narrow screen want a smaller
/// one, and leave the quests no place. `touch`: those controls are drawn, some of them left of the minimap and
/// further down than it
pub fn build(
    ui: &mut UiFrame,
    ctx: &BuildCtx,
    input: &HudInput,
    room: Option<Room>,
    touch: bool,
) -> Rect {
    let line = style::line(ui);
    let right = ui.ctx.screen_width - RIGHT;
    let mut y = TOP;
    if let Some(ms) = input.ping_ms {
        style::text_right(
            ui,
            right,
            style::baseline(ui, y),
            &format!("ping {ms} ms"),
            style::DIM,
        );
    }
    y += line + 4.0;

    let size = room.map_or(MAP, |room| (MAP * room.scale * 0.85).floor());
    let map = Rect::new(right - size, y, size, size);
    y += size + 4.0;
    if let Some(place) = &input.place {
        let name = super::place_name(ctx.data, &place.map);
        let coords = format!("{}, {}", place.x, place.y);
        let baseline = style::baseline(ui, y);
        let coords_w = style::measure(ui, &coords);
        style::text_right(ui, right, baseline, &coords, style::DIM);
        let most = if touch {
            size + BESIDE_MINIMAP_GAP
        } else {
            MAP.max(QUESTS_W)
        };
        let name = style::fit(ui, name, most - coords_w - 8.0);
        style::text_right(ui, right - coords_w - 8.0, baseline, &name, style::TEXT);
        y += line;
    }

    let active: Vec<_> = ctx.quest_log.quests.iter().filter(|q| q.active).collect();
    if active.is_empty() || room.is_some() {
        return map;
    }
    y += 16.0;
    let (from, top) = (ui.draw_calls.len(), y);
    let left = right - QUESTS_W;
    style::heading_rule(ui, left, y, QUESTS_W, "Quests");
    y += line + 6.0;
    for quest in active.iter().take(MAX_QUESTS) {
        let title = ctx
            .data
            .quest_display
            .as_ref()
            .map(|t| t.title(quest.id))
            .unwrap_or_else(|| format!("Quest {}", quest.id));
        let title = style::fit(ui, &title, QUESTS_W);
        style::text_bold(ui, left, style::baseline(ui, y), &title, style::ACCENT);
        y += line + 2.0;
        for o in &quest.objectives {
            let done = o.required > 0 && o.current >= o.required;
            let count = if o.required > 0 {
                format!("{} / {}", o.current, o.required)
            } else {
                o.current.to_string()
            };
            let baseline = style::baseline(ui, y);
            let dot_y = y + ((line - DOT) / 2.0).floor();
            style::dot(ui, left + OBJECTIVE_INDENT - DOT - 6.0, dot_y, DOT, done);
            let count_w = style::measure(ui, &count);
            let (name_color, count_color) = if done {
                (style::DIM_MORE, style::GOOD)
            } else {
                (style::DIM, style::TEXT)
            };
            style::text_right(ui, right, baseline, &count, count_color);
            let name_w = QUESTS_W - OBJECTIVE_INDENT - count_w - 10.0;
            let name = style::fit(ui, &o.name, name_w);
            style::text(ui, left + OBJECTIVE_INDENT, baseline, &name, name_color);
            y += line;
        }
        y += QUEST_GAP;
    }
    let h = y - QUEST_GAP - top;
    forge::plate_behind(ui, from, Rect::new(left, top, QUESTS_W, h));
    map
}

const BOTTOM: f32 = 10.0;

/// What opens the menu: the controller's Start, by the button the player put it on, once one is in use; else a
/// handheld's Back button or Escape
fn menu_hint(ctx: &nostalre_ui::context::UiContext) -> String {
    let key = if ctx.pad_labels {
        ctx.pad_caps.start
    } else if crate::menu::HANDHELD {
        "Back"
    } else {
        "Esc"
    };
    format!("{key}  Menu")
}

/// Bottom right: zeny, weight, slots and the menu's key, which a tap opens too; true when tapped,
/// and the left edge of it all
pub fn wallet(ui: &mut UiFrame, ctx: &BuildCtx) -> (bool, Rect) {
    let inv = &ctx.character.inventory;
    let line = style::line(ui);
    let right = ui.ctx.screen_width - RIGHT;
    let mut y = ui.ctx.screen_height - BOTTOM - line;
    let bottom = y + line;
    let menu_line = menu_hint(ui.ctx);
    let menu_w = style::measure(ui, &menu_line);
    let menu = ui.interact(MENU_BTN_ID, Rect::new(right - menu_w, y, menu_w, line));
    let color = if menu.hovered() {
        style::TEXT
    } else {
        style::DIM
    };
    style::text_right(ui, right, style::baseline(ui, y), &menu_line, color);
    y -= line + 4.0;
    let percent = if inv.max_weight > 0 {
        inv.weight * 100 / inv.max_weight
    } else {
        0
    };
    let weight = format!(
        "Weight {percent}% · {} / {}",
        inv.all_items().len(),
        inv.slots
    );
    let color = if inv.is_overweight() {
        style::WARN
    } else {
        style::DIM
    };
    style::text_right(ui, right, style::baseline(ui, y), &weight, color);
    y -= line;
    let zeny = format!("{} z", format_thousands(i64::from(inv.zeny)));
    style::text_right(ui, right, style::baseline(ui, y), &zeny, style::TEXT);
    let widest = [&zeny, &weight, &menu_line]
        .into_iter()
        .map(|text| style::measure(ui, text))
        .fold(0.0, f32::max);
    (
        menu.clicked(),
        Rect::new(right - widest, y, widest, bottom - y),
    )
}

#[cfg(test)]
mod tests {
    use super::menu_hint;
    use nostalre_ui::context::UiContext;

    #[test]
    fn the_menu_hint_names_the_button_start_is_on() {
        let mut ctx = UiContext::new(800.0, 600.0);
        assert!(!menu_hint(&ctx).starts_with("Start"));
        ctx.pad_labels = true;
        assert_eq!(menu_hint(&ctx), "Start  Menu");
        ctx.pad_caps.start = "Select";
        assert_eq!(menu_hint(&ctx), "Select  Menu");
    }
}
