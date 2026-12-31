//! The frameless HUD (`docs/nostalre-hud.md`): text and bars straight on the world, laid out as FF14
//! places things. `HudLayout::Classic` keeps kRO's windows instead.
mod announce;
mod camera;
mod corner;
pub(crate) mod forge;
#[cfg(test)]
mod layout_tests;
mod party;
mod player;
pub mod style;
mod target;
mod touch;
mod wheel;

use crate::BuildCtx;
use crate::game::chat_window::LEAST_H;
use crate::game::hotkey_bar::{DOCK_W, HotkeyDock};
pub use announce::AnnouncePlace;
pub use camera::{AutoFightPill, CameraReadout};
pub use forge::papered;
use nostalre_game::data_table::DataTable;
pub use nostalre_game::display::HudLayout;
use nostalre_ui::frame::UiFrame;
use nostalre_ui::rect::Rect;
pub use touch::{SlotFace, TouchInput, TouchSlots};
pub use wheel::{WheelEntry, WheelView, icon_textures, wheel_textures};

/// Room between the frameless chat and the HUD's bottom centre
const CHAT_SIDE_GAP: f32 = 24.0;
/// Below this a narrow screen's chat would be no use: it stands over the bottom centre instead
const LEAST_CHAT_W: f32 = 300.0;

fn beside_dock(screen_w: f32) -> f32 {
    ((screen_w - DOCK_W) / 2.0 - CHAT_SIDE_GAP).floor()
}

fn chat_fits_beside(screen_w: f32) -> bool {
    beside_dock(screen_w) >= LEAST_CHAT_W
}

/// The most the frameless chat is wide
pub fn chat_w(screen_w: f32) -> f32 {
    beside_dock(screen_w).max(LEAST_CHAT_W)
}

/// Between the party and the chat under it
const CHAT_GAP: f32 = 14.0;
/// Between the party and the attackers' list beside it
const BESIDE_GAP: f32 = 24.0;
/// Between the party and the minimap, or the announcements go over the minimap for the moment they stand (a small
/// screen at 200%)
const LEAST_ANNOUNCE_W: f32 = 180.0;

/// A cast in progress, read from the caster's entity
#[derive(Debug, Clone, PartialEq)]
pub struct CastInfo {
    pub name: String,
    pub remaining: f32,
    pub total: f32,
}

impl CastInfo {
    pub fn progress(&self) -> f32 {
        if self.total <= 0.0 {
            1.0
        } else {
            (1.0 - self.remaining / self.total).clamp(0.0, 1.0)
        }
    }
}

/// Another unit as the HUD names it: its HP as a ratio when the server has told us
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub name: String,
    pub hp: Option<f32>,
}

/// The HUD's target (`docs/nostalre-hud.md`, "The target")
#[derive(Debug, Clone, PartialEq)]
pub struct TargetInfo {
    /// Its id: a new target starts its HP trail afresh
    pub id: u32,
    pub unit: Unit,
    pub level: Option<u16>,
    pub boss: bool,
    pub cast: Option<CastInfo>,
    /// Whom it is attacking or casting on
    pub target: Option<Unit>,
}

/// Where the player stands
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub map: String,
    pub x: u16,
    pub y: u16,
}

/// A map's name as the player reads it, else its file name
pub fn place_name<'a>(data: &'a DataTable, map: &'a str) -> &'a str {
    data.map_name
        .as_ref()
        .and_then(|t| t.display_name(map))
        .unwrap_or(map)
}

/// What the client knows that `BuildCtx` does not carry, set each frame before `build`
#[derive(Debug, Default)]
pub struct HudInput {
    /// Round trip to the server, once the clock is synced
    pub ping_ms: Option<u32>,
    pub place: Option<Place>,
    /// Where the chat was drawn last frame, for the shade behind it
    pub chat: Option<Rect>,
    pub player_cast: Option<CastInfo>,
    pub target: Option<TargetInfo>,
    /// Monsters whose last attack went at the player
    pub attackers: Vec<Unit>,
    /// The camera, while a controller or the on-screen controls move it
    pub camera: Option<CameraReadout>,
    /// Auto fight is on, or stopped by itself a moment ago
    pub auto_fight: Option<AutoFightPill>,
    /// What the on-screen controls' slot buttons show, while they are on screen
    pub touch_slots: TouchSlots,
    /// The controller's wheel, while Select holds it open: drawn over the windows, either layout
    pub wheel: Option<WheelView>,
    /// The slot letting go of Select opened, for the wheel's closing; taken when the wheel is drawn
    pub wheel_chosen: Option<usize>,
    /// One of the large dialogs is up (`UiContext::panel_up`)
    pub panel_up: bool,
}

/// The windows the HUD draws in its own places: the skill rows (or the controller's row), the minimap; a tap
/// on its menu line
#[derive(Debug, Clone, Copy)]
pub struct HudPlacement {
    pub hotkeys: HotkeyDock,
    /// The on-screen controls are drawn where the skill rows would be
    pub hotkeys_hidden: bool,
    pub minimap: Rect,
    /// "Esc  Menu" was tapped
    pub menu_tapped: bool,
    /// Kept clear under the chat: the on-screen stick and turn buttons, the gauges it reaches over
    pub chat_reserve: f32,
    /// The top left corner down to the chat's highest place: the party and the companions, when there are any
    pub party: Option<Rect>,
    /// The middle and the bottom of the "up" buttons (status and skill points to spend)
    pub up: (f32, f32),
    /// The top of the screen between the party and the minimap (`LEAST_ANNOUNCE_W`): the server's announcements
    pub announce: AnnouncePlace,
}

#[derive(Debug, Default)]
pub struct Hud {
    pub layout: HudLayout,
    pub input: HudInput,
    /// Draw the on-screen controls while no controller was used last (a handheld)
    pub touch_controls: bool,
    touch: touch::TouchControls,
    touch_input: TouchInput,
    auto_fight_tapped: bool,
    hp_trail: style::Trail,
    target_trail: style::Trail,
    wheel: wheel::Wheel,
}

impl Hud {
    pub fn is_modern(&self) -> bool {
        self.layout == HudLayout::Modern
    }

    /// The on-screen controls are drawn: a frameless HUD on a touch screen, no controller used last
    pub fn shows_touch(&self, pad_labels: bool) -> bool {
        self.is_modern() && self.touch_controls && !pad_labels
    }

    /// The on-screen controls take the skill rows' place: the screen has no room for both
    fn crowded(&self, ui: &UiFrame) -> Option<touch::Room> {
        let (w, h) = (ui.ctx.screen_width, ui.ctx.screen_height);
        touch::Room::on(w, h, player::gauges_h(ui))
    }

    /// The room the on-screen controls take at the bottom left; none while they are not drawn
    fn touch_left_column_h(&self, ui: &UiFrame) -> f32 {
        if !self.shows_touch(ui.ctx.pad_labels) {
            return 0.0;
        }
        touch::left_column_h(ui.ctx.screen_height, self.crowded(ui))
    }

    /// What the on-screen controls asked in the last frame the HUD was drawn; nothing once it is not
    pub fn touch_input(&self) -> TouchInput {
        self.touch_input
    }

    /// Where the on-screen controls were last drawn: a finger landing there is theirs, not the mouse
    pub fn touch_zones(&self) -> &[Rect] {
        self.touch.zones()
    }

    /// The controller's wheel is on the screen: open, or fading away
    pub fn wheel_shows(&self) -> bool {
        self.wheel.shows()
    }

    /// The controller's wheel (`HudInput::wheel`), over every window: open, following the stick, or still
    /// closing
    pub fn build_wheel(&mut self, ui: &mut UiFrame) {
        let chosen = self.input.wheel_chosen.take();
        self.wheel.build(ui, self.input.wheel.as_ref(), chosen);
    }

    /// The auto fight pill under what ends at `plate`: the HUD's own, or alone over the classic layout. Returns
    /// its bottom edge, while there is one
    pub fn build_auto_fight(&mut self, ui: &mut UiFrame, plate: Option<f32>) -> Option<f32> {
        let pill = self.input.auto_fight.as_ref()?;
        let (bottom, tapped) = camera::auto_fight(ui, pill, plate);
        self.auto_fight_tapped |= tapped;
        Some(bottom)
    }

    /// The pill was tapped since the last call: auto fight is to stop
    pub fn take_auto_fight_tap(&mut self) -> bool {
        std::mem::take(&mut self.auto_fight_tapped)
    }

    /// The HUD is not drawn this frame (the menu covers it, the classic layout): no control stays held
    pub fn hidden(&mut self) {
        self.touch_input = TouchInput::default();
        self.touch.hide();
    }

    /// Draws the HUD and returns where the windows it places go; `dock_h` is the skill rows' height
    pub fn build(&mut self, ui: &mut UiFrame, ctx: &BuildCtx, dock_h: f32) -> HudPlacement {
        if let Some(chat) = self.input.chat {
            style::corner_scrim(ui, chat);
        }
        let crowded = self.crowded(ui);
        let room = crowded.filter(|_| self.shows_touch(ui.ctx.pad_labels));
        let dock_h = if room.is_some() { 0.0 } else { dock_h };
        let from = ui.draw_calls.len();
        let (menu_tapped, wallet) = corner::wallet(ui, ctx);
        let around = player::Around { wallet, from, room };
        let (hotkeys, up) = player::build(ui, ctx, &self.input, dock_h, around, &mut self.hp_trail);
        // a chat that reaches under the bottom centre stands over all of it
        let centre_h = if chat_fits_beside(ui.ctx.screen_width) {
            0.0
        } else {
            ui.ctx.screen_height - up.1
        };
        let chat_reserve = self.touch_left_column_h(ui).max(centre_h);
        let floor = ui.ctx.screen_height - chat_reserve;
        // the chat's lines stand over the on-screen keyboard while there is one
        let chat_floor = floor.min(ui.ctx.typing_bottom());
        let party_bottom = party::build(ui, ctx, chat_floor - CHAT_GAP - LEAST_H);
        let plate = target::build(ui, self.input.target.as_ref(), &mut self.target_trail);
        let touch = self.shows_touch(ui.ctx.pad_labels);
        let minimap = corner::build(ui, ctx, &self.input, room, touch);
        // the auto fight pill under the target's plate, the camera's readout under that
        let plate = self.build_auto_fight(ui, plate).or(plate);
        let plate = match &self.input.camera {
            Some(readout) => Some(camera::readout(ui, readout, plate)),
            None => plate,
        };
        // the chat stands where it did the frame before
        let chat = self.input.chat.filter(|c| c.x < party::RIGHT_EDGE);
        let beside = party::RIGHT_EDGE + BESIDE_GAP;
        let place = party::AttackersPlace {
            top: party_bottom.map_or(party::TOP, |y| y + CHAT_GAP),
            lowest: chat.map_or(floor, |c| c.y) - CHAT_GAP / 2.0,
            beside: (beside, plate.unwrap_or(0.0) + CHAT_GAP),
            beside_w: minimap.x - touch::BESIDE_MINIMAP - beside,
        };
        let under_attackers = party::attackers(ui, &self.input.attackers, place);
        let beside_map = if touch {
            touch::BESIDE_MINIMAP
        } else {
            CHAT_GAP
        };
        let mut right = minimap.x - beside_map;
        if right - beside < LEAST_ANNOUNCE_W {
            right = minimap.x + minimap.w;
        }
        let announce = AnnouncePlace {
            left: beside,
            right,
            top: under_attackers.unwrap_or(plate.unwrap_or(0.0)) + CHAT_GAP,
        };
        // the skill rows and the gauges under them, down to the screen's bottom
        let dock_h = ui.ctx.screen_height - hotkeys.y;
        let dock = Rect::new(hotkeys.x, hotkeys.y, DOCK_W, dock_h);
        self.touch_input = TouchInput::default();
        if self.input.panel_up {
            // under a dialog no thumb steers: a finger is the panel's
            self.touch.hide();
        } else if self.shows_touch(ui.ctx.pad_labels) {
            let slots = &self.input.touch_slots;
            self.touch_input = self.touch.build(ui, minimap, dock, slots, room);
        } else if self.touch_controls {
            self.touch.rest(ui, minimap, dock, crowded);
        } else {
            self.touch.hide();
        }
        HudPlacement {
            hotkeys,
            hotkeys_hidden: room.is_some(),
            minimap,
            menu_tapped,
            chat_reserve,
            party: party_bottom.map(|y| Rect::new(0.0, 0.0, party::RIGHT_EDGE, y + CHAT_GAP)),
            up,
            announce,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cast_fills_as_its_time_runs_out() {
        let cast = |remaining, total| CastInfo {
            name: String::new(),
            remaining,
            total,
        };
        assert_eq!(cast(1.0, 4.0).progress(), 0.75);
        assert_eq!(cast(5.0, 4.0).progress(), 0.0);
        assert_eq!(cast(0.0, 0.0).progress(), 1.0);
    }
}
