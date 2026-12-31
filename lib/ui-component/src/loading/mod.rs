//! The screen over a map change. The transition (`nostalre_game::map_transition`) decides when it shows, how much of
//! the screen it takes and how far the load is; a [`LoadingScreen`] decides what that looks like, so another can
//! take the place of [`ThemedLoadingScreen`], the menus' look. The world keeps rendering under it, so a
//! screen that leaves some of it uncovered (a live view of the map behind a veil) needs nothing more from the game.

use crate::hud::{forge, style};
use nostalre_renderer::font_atlas::{FontAtlas, hud_char};
use nostalre_renderer::ui_theme::{Piece, ThemeArt};
use nostalre_ui::draw::{self, DrawCall, TextureRef};
use nostalre_ui::frame::UiFrame;
use nostalre_ui::rect::Rect;
use nostalre_ui::theme_art;

/// What the transition tells the loading screen each frame
#[derive(Clone, Copy, Debug)]
pub struct LoadingView<'a> {
    /// How much of the screen the loading screen takes: 0, the game untouched, to 1, all of it. A screen fades
    /// itself by it ([`fade`]) or uses it its own way
    pub cover: f32,
    /// Another map is loading; false for a warp within the map, a blink and back
    pub loading_map: bool,
    /// How far the load is, 0 to 1
    pub progress: f32,
    /// The destination's display name, once known
    pub map_name: Option<&'a str>,
    /// Seconds since the game started, for anything that moves
    pub elapsed: f32,
}

/// Where a loading screen draws: the whole screen, over every window
pub struct LoadingCanvas<'a> {
    pub width: f32,
    pub height: f32,
    pub atlas: &'a FontAtlas,
    /// A loaded texture's size, None when it is not loaded
    pub texture_size: &'a dyn Fn(&str) -> Option<(u32, u32)>,
    /// The windows' look, when it is a themed one
    pub theme: Option<&'a ThemeArt>,
    pub draw_calls: Vec<DrawCall>,
}

impl<'a> LoadingCanvas<'a> {
    pub fn new(
        width: f32,
        height: f32,
        atlas: &'a FontAtlas,
        texture_size: &'a dyn Fn(&str) -> Option<(u32, u32)>,
    ) -> Self {
        Self {
            width,
            height,
            atlas,
            texture_size,
            theme: None,
            draw_calls: Vec::new(),
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let (verts, indices) = draw::quad_vertices(x, y, w, h, color);
        self.draw_calls.push(DrawCall {
            vertices: verts.into(),
            indices: indices.into(),
            texture: TextureRef::White,
        });
    }

    pub fn image(&mut self, path: &str, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let (verts, indices) = draw::quad_vertices(x, y, w, h, color);
        self.draw_calls.push(DrawCall {
            vertices: verts.into(),
            indices: indices.into(),
            texture: TextureRef::Named(path.to_string().into()),
        });
    }

    /// The theme's `piece` over `r`; nothing without a theme
    fn piece(&mut self, piece: Piece, r: Rect, tint: [f32; 4]) {
        self.part(piece, r, (0.0, r.w), tint);
    }

    /// [`Self::piece`] with only what of it is `shown`, from and to: that moves, the picture does not
    fn part(&mut self, piece: Piece, r: Rect, shown: (f32, f32), tint: [f32; 4]) {
        let theme = self.theme;
        let call = theme.and_then(|art| theme_art::piece_call(art, piece, r, shown, tint));
        self.draw_calls.extend(call);
    }

    /// `text` centred on `center_x`, its top at `y`
    pub fn text_centered(&mut self, center_x: f32, y: f32, text: &str, color: [f32; 4]) {
        let x = center_x - self.atlas.measure_text(text) / 2.0;
        draw::push_outlined_text(
            text,
            x,
            y,
            color,
            &draw::TextOutline::cross([0.0, 0.0, 0.0, 0.85]),
            self.atlas,
            &mut self.draw_calls,
        );
    }
}

/// Every vertex's alpha scaled by `opacity`
pub fn fade(calls: &mut [DrawCall], opacity: f32) {
    for call in calls {
        for vertex in call.vertices.iter_mut() {
            vertex.color[3] *= opacity;
        }
    }
}

/// A loading screen's look. One lives for the session; `begin` and `end` bracket each map load. A warp within the
/// map draws it with `loading_map` false and no `begin`.
pub trait LoadingScreen {
    /// A map starts loading behind the screen. Returns the textures to load before its first frame.
    fn begin(&mut self) -> Vec<String>;
    /// The transition is over. Returns the textures it no longer needs, for the cache to drop.
    fn end(&mut self) -> Vec<String>;
    fn draw(&self, canvas: &mut LoadingCanvas, view: &LoadingView);
}

/// The app's own: "LOADING" as the menus write a heading, over a thin bar, on the hub's dark blue, so nothing jumps
/// from the hub through the login to the map. A warp within the map is a blink to that blue. In the Dwarven Forge look
/// the ground is its wall of iron, as the app's is then, with the mask over the heading and embers in the bar.
pub struct ThemedLoadingScreen;

const TITLE: &str = "LOADING";
const TITLE_SPACING: f32 = 2.0;
const BAR_WIDTH: f32 = 200.0;
const BAR_HEIGHT: f32 = 2.0;
const BAR_GAP: f32 = 12.0;
const BAR_TRACK: [f32; 4] = style::faded(style::ACCENT, 0.2);
const FORGE_BAR_WIDTH: f32 = 380.0;
const FORGE_BAR_HEIGHT: f32 = 12.0;
const CREST_GAP: f32 = 20.0;
/// While how far the wait is isn't known, a piece this long (of the bar) runs along it in this many seconds
const SWEEP: f32 = 0.3;
const SWEEP_SECS: f32 = 1.4;
/// The hub's background (`Ui.backdrop` in the app), from the top over the middle to the bottom
const BACKDROP: [[f32; 4]; 3] = [
    style::rgba(0x22, 0x2b, 0x42, 1.0),
    style::rgba(0x1c, 0x23, 0x35, 1.0),
    style::rgba(0x12, 0x17, 0x26, 1.0),
];

fn backdrop(canvas: &mut LoadingCanvas) {
    let (w, half) = (canvas.width, canvas.height / 2.0);
    if canvas.theme.is_some() {
        // `forge::page`, without a frame of the UI
        let screen = Rect::new(0.0, 0.0, w, canvas.height);
        canvas.rect(0.0, 0.0, w, canvas.height, [0.0, 0.0, 0.0, 1.0]);
        canvas.piece(Piece::Wall, screen, forge::WALL_DIM);
        canvas.piece(Piece::Panel, forge::inset(screen, 2.0), [1.0; 4]);
        return;
    }
    for (i, y) in [0.0, half].into_iter().enumerate() {
        let (verts, indices) =
            draw::quad_vertices_vgrad(0.0, y, w, half, BACKDROP[i], BACKDROP[i + 1]);
        canvas.draw_calls.push(DrawCall {
            vertices: verts.into(),
            indices: indices.into(),
            texture: TextureRef::White,
        });
    }
}

/// The lit part of the bar, from and to, `elapsed` seconds into a wait of unknown length
fn sweep(elapsed: f32) -> (f32, f32) {
    let head = elapsed.rem_euclid(SWEEP_SECS) / SWEEP_SECS * (1.0 + SWEEP);
    ((head - SWEEP).max(0.0), head.min(1.0))
}

fn title_and_bar(canvas: &mut LoadingCanvas, (from, to): (f32, f32)) {
    let atlas = canvas.atlas;
    let advance = |c: char| atlas.glyph(hud_char(c)).advance + TITLE_SPACING;
    let title_w = TITLE.chars().map(advance).sum::<f32>() - TITLE_SPACING;
    let (ink, bar_width, bar_height) = match canvas.theme {
        Some(_) => (forge::AMBER, FORGE_BAR_WIDTH, FORGE_BAR_HEIGHT),
        None => (style::ACCENT, BAR_WIDTH, BAR_HEIGHT),
    };
    let crest = canvas
        .theme
        .map(|art| theme_art::size_in(art, Piece::Crest));
    let over = crest.map_or(0.0, |(_, h)| h + CREST_GAP);
    let height = over + atlas.hud_line_height + BAR_GAP + bar_height;
    let mut top = ((canvas.height - height) / 2.0).floor();
    if let Some((w, h)) = crest {
        let x = ((canvas.width - w) / 2.0).floor();
        canvas.piece(Piece::Crest, Rect::new(x, top, w, h), [1.0; 4]);
        top += over;
    }
    let mut x = ((canvas.width - title_w) / 2.0).floor();
    for c in TITLE.chars() {
        let glyph = hud_char(c).to_string();
        let baseline = top + atlas.hud_ascent;
        let (verts, indices) = draw::text_vertices(&glyph, x, baseline, ink, atlas);
        canvas.draw_calls.push(DrawCall {
            vertices: verts.into(),
            indices: indices.into(),
            texture: TextureRef::FontAtlas,
        });
        x += advance(c);
    }
    let bar_w = bar_width.min(canvas.width * 0.8);
    let bar_x = ((canvas.width - bar_w) / 2.0).floor();
    let bar_y = top + atlas.hud_line_height + BAR_GAP;
    if canvas.theme.is_some() {
        let bar = Rect::new(bar_x, bar_y, bar_w, bar_height);
        canvas.piece(Piece::Trough, forge::inset(bar, -forge::RIM), [1.0; 4]);
        if to > from {
            canvas.part(Piece::FluidXp, bar, (bar_w * from, bar_w * to), [1.0; 4]);
        }
        return;
    }
    canvas.rect(bar_x, bar_y, bar_w, BAR_HEIGHT, BAR_TRACK);
    if to > from {
        let (x, w) = (bar_x + bar_w * from, bar_w * (to - from));
        canvas.rect(x, bar_y, w, BAR_HEIGHT, style::ACCENT);
    }
}

fn on_frame(ui: &mut UiFrame, draw: impl FnOnce(&mut LoadingCanvas)) {
    let (w, h) = (ui.ctx.screen_width, ui.ctx.screen_height);
    let theme = ui.ctx.theme.clone();
    let mut canvas = LoadingCanvas::new(w, h, ui.atlas, &|_| None);
    canvas.theme = theme.as_deref();
    draw(&mut canvas);
    let calls = canvas.draw_calls;
    ui.draw_calls.extend(calls);
}

/// The loading screen's ground alone, for a screen that waits and has something to say
pub fn draw_backdrop(ui: &mut UiFrame) {
    on_frame(ui, backdrop);
}

/// The same screen while the client goes from the hub's choice to the first map by itself, as the app shows it while
/// the servers start (`Ui.loading`)
pub fn draw_entering(ui: &mut UiFrame) {
    let lit = sweep(ui.elapsed_secs);
    on_frame(ui, |canvas| {
        backdrop(canvas);
        title_and_bar(canvas, lit);
    });
}

impl LoadingScreen for ThemedLoadingScreen {
    fn begin(&mut self) -> Vec<String> {
        Vec::new()
    }

    fn end(&mut self) -> Vec<String> {
        Vec::new()
    }

    fn draw(&self, canvas: &mut LoadingCanvas, view: &LoadingView) {
        let first = canvas.draw_calls.len();
        backdrop(canvas);
        if view.loading_map {
            title_and_bar(canvas, (0.0, view.progress.clamp(0.0, 1.0)));
        }
        fade(&mut canvas.draw_calls[first..], view.cover);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostalre_ui::context::UiContext;
    use nostalre_ui::layout_check::forge_at;
    use nostalre_ui::state::StateCache;
    use nostalre_ui::test_support::{atlas, test_frame};

    fn draw_at(w: f32, h: f32, cover: f32, loading_map: bool, progress: f32) -> Vec<DrawCall> {
        draw_in(None, w, h, cover, loading_map, progress)
    }

    fn draw_in(
        theme: Option<&ThemeArt>,
        w: f32,
        h: f32,
        cover: f32,
        loading_map: bool,
        progress: f32,
    ) -> Vec<DrawCall> {
        let size = |_: &str| None;
        let mut canvas = LoadingCanvas::new(w, h, atlas(), &size);
        canvas.theme = theme;
        let view = LoadingView {
            cover,
            loading_map,
            progress,
            map_name: Some("Prontera"),
            elapsed: 0.0,
        };
        ThemedLoadingScreen.draw(&mut canvas, &view);
        canvas.draw_calls
    }

    /// Left, top, right and bottom of `calls`
    fn bounds<'a>(calls: impl IntoIterator<Item = &'a DrawCall>) -> [f32; 4] {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for v in calls.into_iter().flat_map(|c| c.vertices.iter()) {
            let [x, y] = v.position;
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
        b
    }

    fn letters(calls: &[DrawCall]) -> Vec<&DrawCall> {
        let font = |c: &&DrawCall| matches!(c.texture, TextureRef::FontAtlas);
        calls.iter().filter(font).collect()
    }

    #[test]
    fn it_covers_the_screen_and_centres_its_title_at_every_size() {
        for (w, h) in [
            (640.0, 853.0),
            (853.0, 640.0),
            (1920.0, 1080.0),
            (150.0, 100.0),
        ] {
            let calls = draw_at(w, h, 1.0, true, 0.5);
            assert_eq!(bounds(&calls), [0.0, 0.0, w, h]);
            assert!(
                calls[..2]
                    .iter()
                    .all(|c| c.vertices.iter().all(|v| v.color[3] == 1.0))
            );
            let title = letters(&calls);
            assert_eq!(title.len(), TITLE.len());
            let [x0, _, x1, _] = bounds(title);
            assert!(((x0 + x1) / 2.0 - w / 2.0).abs() < 3.0, "centred on {w}");
        }
    }

    #[test]
    fn it_needs_nothing_of_the_archive() {
        assert!(ThemedLoadingScreen.begin().is_empty());
        let calls = draw_at(800.0, 600.0, 1.0, true, 0.5);
        assert!(
            !calls
                .iter()
                .any(|c| matches!(c.texture, TextureRef::Named(_)))
        );
    }

    #[test]
    fn the_bar_fills_with_the_load() {
        let filled = |progress| {
            let calls = draw_at(800.0, 600.0, 1.0, true, progress);
            let [x0, _, x1, _] = bounds(calls.last());
            x1 - x0
        };
        assert_eq!(filled(0.25), BAR_WIDTH * 0.25);
        assert_eq!(filled(1.0), BAR_WIDTH);
        assert_eq!(filled(7.0), BAR_WIDTH, "never past its end");
    }

    #[test]
    fn a_same_map_blink_has_no_title() {
        let calls = draw_at(800.0, 600.0, 1.0, false, 0.5);
        assert_eq!(calls.len(), 2);
        assert_eq!(bounds(&calls), [0.0, 0.0, 800.0, 600.0]);
    }

    #[test]
    fn a_wait_of_unknown_length_runs_along_the_bar_and_starts_over() {
        assert_eq!(sweep(0.0), (0.0, 0.0));
        let (from, to) = sweep(SWEEP_SECS * 0.5);
        assert!((to - from - SWEEP).abs() < 1e-5, "whole in the middle");
        assert_eq!(sweep(SWEEP_SECS), sweep(0.0));
        for i in 0..1000 {
            let (from, to) = sweep(i as f32 * 0.037);
            assert!(0.0 <= from && from <= to && to <= 1.0, "inside the bar");
        }
    }

    #[test]
    fn entering_the_game_looks_like_a_map_load_that_has_yet_to_start() {
        let mut ctx = UiContext::new(800.0, 600.0);
        let mut state = StateCache::new();
        let mut ui = test_frame(&mut ctx, &mut state);
        draw_entering(&mut ui);
        let map = draw_at(800.0, 600.0, 1.0, true, 0.0);
        assert_eq!(ui.draw_calls.len(), map.len());
        for (a, b) in ui.draw_calls.iter().zip(&map) {
            for (a, b) in a.vertices.iter().zip(b.vertices.iter()) {
                assert_eq!((a.position, a.color), (b.position, b.color));
            }
        }
    }

    /// In the forge's look: the mask, the heading and the bar one under the other within the frame, and the bar as full
    /// as the load is; the login's the same screen
    #[test]
    fn the_forges_loading_screen_is_one_too() {
        let theme = forge_at(1.0);
        for (w, h) in [(640.0, 853.0), (853.0, 640.0), (1280.0, 720.0)] {
            let calls = draw_in(Some(&theme), w, h, 0.25, true, 0.5);
            let faded = calls.iter().flat_map(|c| c.vertices.iter());
            assert!(faded.map(|v| v.color[3]).all(|a| a <= 0.25 + 1e-6));
            let mut named = calls
                .iter()
                .filter(|c| matches!(c.texture, TextureRef::Named(_)));
            let mut next = || bounds(named.next());
            let (_wall, frame, mask, trough, lit) = (next(), next(), next(), next(), next());
            let title = bounds(letters(&calls));
            assert!(
                mask[1] > frame[1] + 14.0 && mask[3] <= title[1] + 1.0,
                "{w}x{h}"
            );
            assert!(
                title[3] < trough[1] && trough[3] < frame[3] - 14.0,
                "{w}x{h}"
            );
            for [x0, _, x1, _] in [mask, title, trough] {
                assert!(((x0 + x1) / 2.0 - w / 2.0).abs() < 3.0, "centred on {w}");
            }
            let (whole, half) = (trough[2] - trough[0], lit[2] - lit[0]);
            assert!((half / whole - 0.5).abs() < 0.02, "{half} of {whole}");
            assert!(lit[0] >= trough[0] && lit[3] <= trough[3]);

            let mut ctx = UiContext::new(w, h);
            ctx.theme = Some(theme.clone());
            let mut state = StateCache::new();
            let mut ui = test_frame(&mut ctx, &mut state);
            draw_entering(&mut ui);
            let map = draw_in(Some(&theme), w, h, 1.0, true, 0.0);
            assert_eq!(bounds(&ui.draw_calls), bounds(&map));
            assert_eq!(ui.draw_calls.len(), map.len());
        }
    }

    #[test]
    fn cover_fades_everything_it_draws() {
        for call in &draw_at(800.0, 600.0, 0.25, true, 0.5) {
            for v in call.vertices.iter() {
                assert!(v.color[3] <= 0.25 + 1e-6);
            }
        }
    }
}
