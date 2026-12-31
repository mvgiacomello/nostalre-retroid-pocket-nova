use crate::Window;
use crate::hud::forge;
use nostalre_game::character::Character;
use nostalre_ui::draw::{self, DrawCall, TextureRef};
use nostalre_ui::frame::{UiFrame, WidgetId};
use nostalre_ui::rect::Rect;

pub const LEVELUP_NOTIFY_WINDOW_ID: WidgetId = WidgetId(2710);
const BASE_BTN_ID: WidgetId = WidgetId(2711);
const JOB_BTN_ID: WidgetId = WidgetId(2712);

const LV_UP_OFF: &str = nostalre_resources::ui::basic::LV_UP_OFF;
const LV_UP_ON: &str = nostalre_resources::ui::basic::LV_UP_ON;

const MARGIN: f32 = 0.0;
const BOTTOM_MARGIN: f32 = 8.0;
const DEFAULT_SIZE: (f32, f32) = (52.0, 20.0);
/// Between the two where the frameless HUD puts them
const GAP: f32 = 8.0;
/// In the Dwarven Forge look, whose own buttons these are
const FORGE_SIZE: (f32, f32) = (50.0, 46.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelUpClick {
    None,
    Base,
    Job,
}

pub struct LevelUpNotificationWindow {
    pub has_grf_textures: bool,
    show_base: bool,
    show_job: bool,
    icon_size: (f32, f32),
}

impl Default for LevelUpNotificationWindow {
    fn default() -> Self {
        Self::new()
    }
}

impl LevelUpNotificationWindow {
    pub fn new() -> Self {
        Self {
            has_grf_textures: false,
            show_base: false,
            show_job: false,
            icon_size: DEFAULT_SIZE,
        }
    }

    pub fn notify_base_level_up(&mut self) {
        self.show_base = true;
    }

    pub fn notify_job_level_up(&mut self) {
        self.show_job = true;
    }

    fn draw_icon(&self, ui: &mut UiFrame, rect: Rect, hovered: bool) {
        let path = if hovered { LV_UP_ON } else { LV_UP_OFF };
        let (v, idx) = draw::quad_vertices(rect.x, rect.y, rect.w, rect.h, [1.0, 1.0, 1.0, 1.0]);
        ui.draw_calls.push(DrawCall {
            vertices: v.into(),
            indices: idx.into(),
            texture: TextureRef::Named(path.into()),
        });
    }

    /// Each shows only while the player has points to spend on its page. `at`: the frameless HUD's place, the middle
    /// and the bottom of the two; kRO's corners without it
    pub fn build(
        &mut self,
        ui: &mut UiFrame,
        character: &Character,
        at: Option<(f32, f32)>,
    ) -> LevelUpClick {
        let (icon_w, icon_h) = if forge::chosen(ui) {
            FORGE_SIZE
        } else {
            self.icon_size
        };
        let show_job = self.show_job && character.skill_point > 0;
        let show_base =
            self.show_base && (character.status_point > 0 || character.traits.points > 0);
        let (job_x, base_x, y) = match at {
            Some((middle, bottom)) => {
                let count = if show_job && show_base { 2.0 } else { 1.0 };
                let left = (middle - (count * (icon_w + GAP) - GAP) / 2.0).floor();
                let base = left + (count - 1.0) * (icon_w + GAP);
                (left, base, (bottom - icon_h).floor())
            }
            None => (
                MARGIN,
                ui.ctx.screen_width - icon_w - MARGIN,
                ui.ctx.screen_height - icon_h - BOTTOM_MARGIN,
            ),
        };
        let mut result = LevelUpClick::None;

        if show_job {
            let rect = Rect::new(job_x, y, icon_w, icon_h);
            if self.icon(ui, JOB_BTN_ID, rect, "Skills") {
                self.show_job = false;
                result = LevelUpClick::Job;
            }
        }

        if show_base {
            let rect = Rect::new(base_x, y, icon_w, icon_h);
            if self.icon(ui, BASE_BTN_ID, rect, "Status") {
                self.show_base = false;
                result = LevelUpClick::Base;
            }
        }

        result
    }

    /// Drawn in a popup layer so the icon stays clickable over any window it
    /// overlaps, and swallows the click instead of sharing it with that window.
    fn icon(&self, ui: &mut UiFrame, id: WidgetId, rect: Rect, page: &str) -> bool {
        ui.begin_floating_layer(rect);
        let resp = ui.interact(id, rect);
        if resp.hovered() {
            ui.any_interactive_hovered = true;
        }
        if forge::chosen(ui) {
            forge::up_button(ui, rect, page, resp.hovered());
        } else {
            self.draw_icon(ui, rect, resp.hovered());
        }
        ui.end_popup_layer();
        resp.clicked()
    }
}

impl Window for LevelUpNotificationWindow {
    fn has_grf_textures(&self) -> bool {
        self.has_grf_textures
    }
    fn set_has_grf_textures(&mut self, value: bool) {
        self.has_grf_textures = value;
    }
    fn set_texture_sizes(&mut self, size_fn: &dyn Fn(&str) -> Option<(u32, u32)>) {
        if let Some((w, h)) = size_fn(LV_UP_OFF) {
            self.icon_size = (w as f32, h as f32);
        }
    }
    fn grf_texture_paths() -> Vec<&'static str> {
        vec![LV_UP_OFF, LV_UP_ON]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use nostalre_ui::context::UiContext;
    use nostalre_ui::state::StateCache;
    use nostalre_ui::test_support::test_frame;

    #[test]
    fn clicking_base_icon_returns_base_and_dismisses() {
        let mut win = LevelUpNotificationWindow::new();
        win.notify_base_level_up();

        let mut state = StateCache::new();
        let mut ctx = UiContext::new(800.0, 600.0);
        let (w, h) = DEFAULT_SIZE;
        ctx.mouse_x = 800.0 - w - MARGIN + w / 2.0;
        ctx.mouse_y = 600.0 - h - BOTTOM_MARGIN + h / 2.0;
        ctx.mouse_clicked = true;

        let mut ui = test_frame(&mut ctx, &mut state);
        let mut c = Character::new();
        assert_eq!(
            win.build(&mut ui, &c, None),
            LevelUpClick::None,
            "no points"
        );
        c.status_point = 3;
        assert_eq!(win.build(&mut ui, &c, None), LevelUpClick::Base);
        assert_eq!(win.build(&mut ui, &c, None), LevelUpClick::None);
    }

    #[test]
    fn job_icon_is_clickable_over_another_window() {
        const CHAT_ID: WidgetId = WidgetId(9000);
        const MINIMAP_ID: WidgetId = WidgetId(9001);
        let chat_rect = Rect::new(0.0, 400.0, 500.0, 200.0);
        let minimap_rect = Rect::new(700.0, 0.0, 100.0, 100.0);
        let z_order = [CHAT_ID, MINIMAP_ID];

        let mut win = LevelUpNotificationWindow::new();
        win.notify_job_level_up();
        let mut c = Character::new();
        c.skill_point = 1;

        let mut state = StateCache::new();
        let mut ctx = UiContext::new(800.0, 600.0);
        let (w, h) = DEFAULT_SIZE;
        ctx.mouse_x = MARGIN + w / 2.0;
        ctx.mouse_y = 600.0 - h - BOTTOM_MARGIN + h / 2.0;

        {
            let mut ui = test_frame(&mut ctx, &mut state);
            ui.compute_hovered_window(&z_order);
            ui.enter_window(CHAT_ID, chat_rect);
            ui.enter_window(MINIMAP_ID, minimap_rect);
            win.build(&mut ui, &c, None);
        }
        // and does not hold the D-pad to itself, away from the window under it
        assert!(!ctx.spots.is_empty() && ctx.spots.iter().all(|s| !s.popup));

        ctx.mouse_clicked = true;
        let mut ui = test_frame(&mut ctx, &mut state);
        ui.compute_hovered_window(&z_order);
        assert_eq!(ui.hovered_window(), Some(CHAT_ID));
        ui.enter_window(CHAT_ID, chat_rect);
        ui.enter_window(MINIMAP_ID, minimap_rect);
        assert_eq!(win.build(&mut ui, &c, None), LevelUpClick::Job);
    }

    /// kRO's blue pictures are for its own HUD and the plain look
    #[test]
    fn the_forge_look_has_its_own_buttons_named_by_their_page() {
        use nostalre_ui::layout_check::{Shot, atlas_at, forge_at};
        use nostalre_ui::test_support::frame_at;
        for forge in [true, false] {
            let mut ctx = UiContext::new(800.0, 600.0);
            (ctx.frameless, ctx.theme) = (true, forge.then(|| forge_at(1.0)));
            let mut state = StateCache::new();
            let mut win = LevelUpNotificationWindow::new();
            win.notify_base_level_up();
            win.notify_job_level_up();
            let mut c = Character::new();
            (c.status_point, c.skill_point) = (3, 1);
            let mut ui = frame_at(&mut ctx, &mut state, atlas_at(1.0));
            win.build(&mut ui, &c, Some((200.0, 400.0)));
            let kro = ui.draw_calls.iter().any(
                |d| matches!(&d.texture, TextureRef::Named(n) if [LV_UP_OFF, LV_UP_ON].contains(&&**n)),
            );
            assert_eq!(kro, !forge);
            let shot = Shot::take(ui, atlas_at(1.0));
            let pages = [(JOB_BTN_ID, "Skills"), (BASE_BTN_ID, "Status")];
            for (id, page) in pages.into_iter().filter(|_| forge) {
                let button = shot.widget(id).expect("drawn");
                let name = shot.texts.iter().find(|t| t.text == page).expect(page);
                let r = name.rect;
                assert!(r.x >= button.x && r.x + r.w <= button.x + button.w, "{r:?}");
                assert!(r.y >= button.y && r.y + r.h <= button.y + button.h, "{r:?}");
            }
        }
    }
}
