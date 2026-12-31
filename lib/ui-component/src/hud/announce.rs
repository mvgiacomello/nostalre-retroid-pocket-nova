//! The server's announcements: on dark plates between the party and the minimap, one under the other.
use super::{forge, style};
use nostalre_ui::draw::{self, DrawCall, TextureRef};
use nostalre_ui::frame::UiFrame;
use nostalre_ui::rect::Rect;

const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 6.0;
/// The more of it on an iron plate of several lines, which has a rim
const RIM: f32 = 4.0;
const GAP: f32 = 6.0;
const RADIUS: f32 = 8.0;
const PLATE: f32 = 0.85;

/// What the HUD leaves free at the top of the screen, from `left` to `right`; each plate moves `top` under itself
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnnouncePlace {
    pub left: f32,
    pub right: f32,
    pub top: f32,
}

impl AnnouncePlace {
    /// A plate `w` by `h`: as near the screen's middle as the place lets it; returns its left and top
    fn plate(&mut self, ui: &mut UiFrame, w: f32, h: f32, alpha: f32) -> (f32, f32) {
        let centred = (ui.ctx.screen_width - w) / 2.0;
        let x = centred.min(self.right - w).max(self.left).floor();
        let y = self.top;
        self.top += h + GAP;
        if forge::chosen(ui) {
            forge::plate(ui, Rect::new(x, y, w, h), alpha);
        } else {
            let back = draw::rounded_rect(x, y, w, h, RADIUS, style::shade(PLATE * alpha));
            style::push_white(ui, back);
        }
        (x, y)
    }

    /// A line in the server's colour, wrapped to the place
    pub fn say(&mut self, ui: &mut UiFrame, text: &str, color: [f32; 4], alpha: f32) {
        let most = self.right - self.left - 2.0 * PAD_X;
        // words first; one too long by itself (a link, Korean) is cut where the line ends
        let lines: Vec<String> = style::wrap(ui, text, most)
            .iter()
            .flat_map(|l| draw::word_wrap(l, most, |t| style::measure(ui, t), true))
            .collect();
        let widest = lines
            .iter()
            .map(|l| style::measure(ui, l))
            .fold(0.0, f32::max);
        let line = style::line(ui);
        let rim = forge::chosen(ui) && lines.len() > 1;
        let pad = if rim { PAD_Y + RIM } else { PAD_Y };
        let h = line * lines.len() as f32 + 2.0 * pad;
        let (x, y) = self.plate(ui, (widest + 2.0 * PAD_X).ceil(), h, alpha);
        let color = style::faded(color, color[3] * alpha);
        for (i, words) in lines.iter().enumerate() {
            let baseline = style::baseline(ui, y + pad + i as f32 * line);
            style::text_fading(ui, x + PAD_X, baseline, words, color, false);
        }
    }

    /// kRO's running line: `offset` is where its text begins on a bar `full_w` wide, open to `open` (0 to 1) of
    /// that. Returns how much narrower the bar is here, and so how much earlier the text has run off it
    pub fn run(
        &mut self,
        ui: &mut UiFrame,
        text: &str,
        (full_w, open): (f32, f32),
        offset: f32,
    ) -> f32 {
        let most = full_w.min(self.right - self.left);
        let h = style::line(ui) + 2.0 * PAD_Y;
        let (x, y) = self.plate(ui, most * open.clamp(0.0, 1.0), h, 1.0);
        let shorter = full_w - most;
        let (v, i) = draw::text_vertices_clipped(
            text,
            x + offset - shorter,
            y + (h + ui.atlas.ascent) / 2.0,
            style::TEXT,
            ui.atlas,
            x,
            x + most * open.clamp(0.0, 1.0),
        );
        if !v.is_empty() {
            ui.draw_calls.push(DrawCall {
                vertices: v.into(),
                indices: i.into(),
                texture: TextureRef::FontAtlas,
            });
        }
        shorter
    }
}
