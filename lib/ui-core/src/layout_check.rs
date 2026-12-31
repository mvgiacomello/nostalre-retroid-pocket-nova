//! Looks at a built frame without a GPU or game files: where its text, shapes and widgets went, what is wrong with
//! that ([`Shot::problems`]), and the picture of it ([`Shot::save`]). For tests; not compiled into the client.
//!
//! `NOSTALRE_UI_SHOTS=<folder> cargo test -p nostalre-ui-component` writes every checked frame there as a PNG.
//! Textures from the archives are drawn as plain tinted boxes: the layout is what these pictures are for.
use crate::draw::{DrawCall, TextureRef};
use crate::frame::{UiFrame, WidgetId};
use crate::rect::Rect;
use image::{Rgba, RgbaImage};
use nostalre_renderer::font_atlas::{FontAtlas, bold_char, hud_bold_char, hud_char};
use nostalre_renderer::ui_renderer::UiVertex;
use nostalre_renderer::ui_theme::{self, ThemeArt};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// How far ink may stand past an edge: a glyph's side bearings and its rounding to whole pixels
const SLACK: f32 = 1.5;
/// The same for text on a shape made for it: a `p` or a `g` reaches just under a key's cap
const DESCENT: f32 = 2.5;
/// Fainter than this a shape is a shade behind things, not a thing
const FAINT: f32 = 0.3;

const OWN_CHARS: [char; 1] = ['…'];

/// The client's atlas (`BASE_FONT_PX_HEIGHT`, 15) at a UI scale, built once per scale. Without the thousands of
/// Korean characters, which take seconds to draw; the few of that set nostalRE's own words use are in
pub fn atlas_at(dpi_scale: f32) -> &'static FontAtlas {
    static ATLASES: OnceLock<Mutex<HashMap<u32, &'static FontAtlas>>> = OnceLock::new();
    let mut atlases = ATLASES.get_or_init(Default::default).lock().unwrap();
    atlases.entry(dpi_scale.to_bits()).or_insert_with(|| {
        Box::leak(Box::new(FontAtlas::from_embedded_cjk(
            15.0, dpi_scale, &OWN_CHARS,
        )))
    })
}

/// The Dwarven Forge's art at a UI scale, built once per scale
pub fn forge_at(dpi_scale: f32) -> Arc<ThemeArt> {
    static ARTS: OnceLock<Mutex<HashMap<u32, Arc<ThemeArt>>>> = OnceLock::new();
    let mut arts = ARTS.get_or_init(Default::default).lock().unwrap();
    let art = arts
        .entry(dpi_scale.to_bits())
        .or_insert_with(|| Arc::new(ThemeArt::forge(dpi_scale).expect("the theme's art")));
    art.clone()
}

/// One drawn piece of text: what it says and the box its ink fills
#[derive(Debug, Clone)]
pub struct TextBox {
    pub text: String,
    pub rect: Rect,
    /// Its place in the draw order
    order: usize,
}

/// A coloured shape or a texture
struct Shape {
    rect: Rect,
    alpha: f32,
    order: usize,
}

/// A built frame, taken apart
pub struct Shot {
    screen: Rect,
    atlas: &'static FontAtlas,
    theme: Option<Arc<ThemeArt>>,
    calls: Vec<DrawCall>,
    pub texts: Vec<TextBox>,
    shapes: Vec<Shape>,
    /// Every widget that asked for the pointer, in the order they asked
    widgets: Vec<(WidgetId, Rect, usize)>,
    /// A text field had the keys: Android's keyboard would come up
    pub typing: bool,
}

fn bounds(vertices: &[UiVertex]) -> Rect {
    let mut min = [f32::MAX; 2];
    let mut max = [f32::MIN; 2];
    for v in vertices {
        for k in 0..2 {
            min[k] = min[k].min(v.position[k]);
            max[k] = max[k].max(v.position[k]);
        }
    }
    Rect::new(min[0], min[1], max[0] - min[0], max[1] - min[1])
}

fn grown(r: Rect, by: f32) -> Rect {
    Rect::new(r.x - by, r.y - by, r.w + 2.0 * by, r.h + 2.0 * by)
}

fn inside(a: Rect, b: Rect) -> bool {
    a.x >= b.x && a.y >= b.y && a.x + a.w <= b.x + b.w && a.y + a.h <= b.y + b.h
}

/// Whether two boxes share more than an edge
pub fn meet(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// The glyphs' characters by where they are in the atlas, whatever their size and weight
fn characters(atlas: &FontAtlas) -> HashMap<[u32; 2], char> {
    let mut plain = HashMap::new();
    for c in (0x20u32..0x180)
        .filter_map(char::from_u32)
        .chain(['→', '…'])
    {
        for drawn in [bold_char(c), hud_char(c), hud_bold_char(c), c] {
            plain.insert(drawn, c);
        }
    }
    atlas
        .glyphs
        .iter()
        .map(|(drawn, g)| {
            let c = plain.get(drawn).copied().unwrap_or(*drawn);
            (g.uv_min.map(f32::to_bits), c)
        })
        .collect()
}

impl Shot {
    /// `atlas` is the one the frame was built with
    pub fn take(ui: UiFrame, atlas: &'static FontAtlas) -> Self {
        let screen = Rect::new(0.0, 0.0, ui.ctx.screen_width, ui.ctx.screen_height);
        let widgets = ui.widgets.clone();
        let theme = ui.ctx.theme.clone();
        let out = ui.finish();
        let typing = out.typing;
        let calls = out.draw_calls;
        let characters = characters(atlas);
        let mut texts = Vec::new();
        let mut shapes = Vec::new();
        for (order, call) in calls.iter().enumerate() {
            let vertices: &[UiVertex] = &call.vertices;
            let Some(first) = vertices.first() else {
                continue;
            };
            if !matches!(call.texture, TextureRef::FontAtlas) {
                let alpha = vertices.iter().map(|v| v.color[3]).fold(0.0, f32::max);
                shapes.push(Shape {
                    rect: bounds(vertices),
                    alpha,
                    order,
                });
                continue;
            }
            // the soft black ring around a text is no text of its own
            let c = first.color;
            if c[..3] == [0.0; 3] && c[3] < 1.0 {
                continue;
            }
            let glyphs = vertices.chunks_exact(4);
            let mut text = String::new();
            let mut end = f32::MIN;
            for g in glyphs {
                if end != f32::MIN && g[0].position[0] > end + 3.6 {
                    text.push(' ');
                }
                end = g[1].position[0];
                let at = g[0].tex_coord.map(f32::to_bits);
                text.push(characters.get(&at).copied().unwrap_or('?'));
            }
            texts.push(TextBox {
                text,
                rect: bounds(vertices),
                order,
            });
        }
        Self {
            screen,
            atlas,
            theme,
            calls,
            texts,
            shapes,
            widgets,
            typing,
        }
    }

    /// Covered by something nearly opaque and larger drawn later, a question's shade over its page: not to be
    /// seen, so not wrong
    fn hidden(&self, r: Rect, order: usize) -> bool {
        self.shapes.iter().any(|s| {
            s.order > order && s.alpha > 0.8 && s.rect.h > 100.0 && inside(r, grown(s.rect, SLACK))
        })
    }

    /// What is wrong with the layout: text cut by the screen's edge, text on text, text that stands half on a
    /// shape (a bar, a switch, a key's cap, a rule, a picture) instead of clear of it or wholly on it, and
    /// widgets that stand half on another. Empty when nothing is
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let screen = grown(self.screen, SLACK);
        let seen = self.texts.iter().filter(|t| !self.hidden(t.rect, t.order));
        let seen: Vec<&TextBox> = seen.collect();
        let shapes = self.shapes.iter().filter(|s| !self.hidden(s.rect, s.order));
        let shapes: Vec<&Shape> = shapes.collect();
        for (i, t) in seen.iter().enumerate() {
            let tight = grown(t.rect, -SLACK);
            if !inside(t.rect, screen) {
                out.push(format!("{:?} leaves the screen: {:?}", t.text, t.rect));
            }
            for other in &seen[i + 1..] {
                if meet(tight, grown(other.rect, -SLACK)) {
                    out.push(format!("{:?} is on {:?}", t.text, other.text));
                }
            }
            for s in &shapes {
                let r = s.rect;
                // a line is thinner than the slack: only the text gives way
                let thin = r.w.min(r.h) <= 2.0 * SLACK;
                let shape = if thin { r } else { grown(r, -SLACK) };
                if s.alpha > FAINT && meet(tight, shape) && !inside(t.rect, grown(r, DESCENT)) {
                    out.push(format!("{:?} at {:?} meets a shape {r:?}", t.text, t.rect));
                }
            }
        }
        let live = self.widgets.iter().filter(|w| !self.hidden(w.1, w.2));
        let live: Vec<_> = live.collect();
        for (i, (a, ar, _)) in live.iter().enumerate() {
            for (b, br, _) in &live[i + 1..] {
                let apart = !meet(grown(*ar, -0.5), grown(*br, -0.5));
                let nested = inside(*ar, grown(*br, 0.5)) || inside(*br, grown(*ar, 0.5));
                if !apart && !nested {
                    out.push(format!("widget {a} {ar:?} meets widget {b} {br:?}"));
                }
            }
        }
        out
    }

    /// The first text that contains `part`
    pub fn text(&self, part: &str) -> Option<&TextBox> {
        self.texts.iter().find(|t| t.text.contains(part))
    }

    /// How many of the look's painted pieces are centred on `r`
    pub fn pieces_on(&self, r: Rect) -> usize {
        let art =
            |c: &&DrawCall| matches!(&c.texture, TextureRef::Named(n) if n == ui_theme::TEXTURE);
        let centred = |c: &DrawCall| {
            let b = bounds(&c.vertices);
            (b.x + b.w / 2.0 - r.x - r.w / 2.0).hypot(b.y + b.h / 2.0 - r.y - r.h / 2.0) < 2.0
        };
        self.calls.iter().filter(art).filter(|c| centred(c)).count()
    }

    /// The texts something drawn after them lies on
    pub fn covered(&self) -> Vec<&str> {
        let under = |t: &TextBox| {
            let over = |s: &Shape| {
                s.order > t.order && s.alpha > FAINT && meet(s.rect, grown(t.rect, -SLACK))
            };
            self.shapes.iter().any(over)
        };
        let texts = self.texts.iter().filter(|t| under(t));
        texts.map(|t| t.text.as_str()).collect()
    }

    pub fn widget(&self, id: WidgetId) -> Option<Rect> {
        self.widgets.iter().find(|w| w.0 == id).map(|w| w.1)
    }

    /// Writes the picture to `$NOSTALRE_UI_SHOTS/<name>.png`, when that is set
    pub fn save(&self, name: &str) {
        let Some(dir) = std::env::var_os("NOSTALRE_UI_SHOTS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("the shots' folder");
        // the same picture in two looks
        let forge = self.theme.is_some() && !name.starts_with("forge-");
        let look = if forge { "forge-" } else { "" };
        let file = dir.join(format!("{look}{name}.png"));
        self.picture().save(&file).expect("a shot written");
    }

    /// [`Shot::save`], then a panic that lists the problems, if there are any
    pub fn check(&self, name: &str) {
        self.save(name);
        let problems = self.problems();
        assert!(problems.is_empty(), "{name}:\n{}", problems.join("\n"));
    }

    fn picture(&self) -> RgbaImage {
        let dpi = self.atlas.dpi_scale;
        let size = |v: f32| (v * dpi).round() as u32;
        // a meadow's green, for what shows through
        let ground = Rgba([78, 104, 70, 255]);
        let mut image = RgbaImage::from_pixel(size(self.screen.w), size(self.screen.h), ground);
        for call in &self.calls {
            let vertices: &[UiVertex] = &call.vertices;
            for t in call.indices.chunks_exact(3) {
                let corners = [t[0], t[1], t[2]].map(|i| vertices[i as usize]);
                self.triangle(&mut image, corners, &call.texture);
            }
        }
        image
    }

    fn triangle(&self, image: &mut RgbaImage, t: [UiVertex; 3], texture: &TextureRef) {
        let dpi = self.atlas.dpi_scale;
        let p = t.map(|v| v.position.map(|x| x * dpi));
        let edge = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        };
        let area = edge(p[0], p[1], p[2]);
        if area == 0.0 {
            return;
        }
        let span = |k: usize, max: u32| {
            let lo = p.iter().map(|q| q[k]).fold(f32::MAX, f32::min);
            let hi = p.iter().map(|q| q[k]).fold(f32::MIN, f32::max);
            (lo.floor().max(0.0) as u32)..(hi.ceil().clamp(0.0, max as f32) as u32)
        };
        for y in span(1, image.height()) {
            for x in span(0, image.width()) {
                let at = [x as f32 + 0.5, y as f32 + 0.5];
                let w = [
                    edge(p[1], p[2], at) / area,
                    edge(p[2], p[0], at) / area,
                    edge(p[0], p[1], at) / area,
                ];
                // the last edge is the neighbour's, or a quad's diagonal would be blended twice
                if w[0] < 0.0 || w[1] < 0.0 || w[2] <= 0.0 {
                    continue;
                }
                let mix = |f: &dyn Fn(&UiVertex) -> f32| -> f32 {
                    t.iter().zip(w).map(|(v, w)| f(v) * w).sum()
                };
                let mut color = [0, 1, 2, 3].map(|k| mix(&|v| v.color[k]));
                let uv = [0, 1].map(|k| mix(&|v| v.tex_coord[k]));
                match texture {
                    TextureRef::White => {}
                    TextureRef::FontAtlas => color[3] *= self.ink(uv),
                    TextureRef::Named(name) if name == ui_theme::TEXTURE => {
                        let painted = self.painted(uv);
                        for (c, p) in color.iter_mut().zip(painted) {
                            *c *= p;
                        }
                    }
                    // an archive's picture: a box with a paler middle
                    _ => {
                        let rim = uv.iter().any(|&c| !(0.08..=0.92).contains(&c));
                        let paint = if rim {
                            [0.45, 0.4, 0.6]
                        } else {
                            [0.7, 0.65, 0.85]
                        };
                        for (c, p) in color.iter_mut().zip(paint) {
                            *c *= p;
                        }
                    }
                }
                let a = color[3].clamp(0.0, 1.0);
                let under = image.get_pixel_mut(x, y);
                for k in 0..3 {
                    let over = color[k].clamp(0.0, 1.0) * 255.0;
                    under.0[k] = (over * a + f32::from(under.0[k]) * (1.0 - a)).round() as u8;
                }
            }
        }
    }

    /// The theme's pixel at `uv`
    fn painted(&self, uv: [f32; 2]) -> [f32; 4] {
        let Some(art) = &self.theme else {
            return [1.0; 4];
        };
        let at = |c: f32, n: u32| ((c * n as f32) as u32).min(n - 1);
        let pixel = art
            .image
            .get_pixel(at(uv[0], art.size.0), at(uv[1], art.size.1));
        pixel.0.map(|c| f32::from(c) / 255.0)
    }

    /// The atlas's coverage at `uv`, its nearest pixel: text is drawn on whole pixels
    fn ink(&self, uv: [f32; 2]) -> f32 {
        let atlas = &self.atlas.image;
        let at = |c: f32, n: u32| ((c * n as f32) as u32).min(n - 1);
        let pixel = atlas.get_pixel(at(uv[0], atlas.width()), at(uv[1], atlas.height()));
        f32::from(pixel.0[3]) / 255.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::UiContext;
    use crate::draw;
    use crate::state::StateCache;
    use crate::test_support::frame_at;

    const WHITE: [f32; 4] = [1.0; 4];

    fn shot(draw: impl FnOnce(&mut UiFrame)) -> Shot {
        let mut ctx = UiContext::new(200.0, 100.0);
        let mut state = StateCache::new();
        let atlas = atlas_at(1.5);
        let mut ui = frame_at(&mut ctx, &mut state, atlas);
        draw(&mut ui);
        Shot::take(ui, atlas)
    }

    fn bar(ui: &mut UiFrame, x: f32, y: f32, w: f32, h: f32) {
        let (v, i) = draw::quad_vertices(x, y, w, h, WHITE);
        ui.draw_calls.push(DrawCall {
            vertices: v.into(),
            indices: i.into(),
            texture: TextureRef::White,
        });
    }

    #[test]
    fn it_reads_the_text_back() {
        let s = shot(|ui| {
            let hud: String = "Red Potion".chars().map(hud_char).collect();
            ui.text(10.0, 30.0, &hud, WHITE);
        });
        assert_eq!(s.texts[0].text, "Red Potion");
        assert!(s.problems().is_empty(), "{:?}", s.problems());
    }

    #[test]
    fn text_on_a_bar_or_a_text_or_off_the_screen_is_wrong() {
        let on_bar = shot(|ui| {
            ui.text(10.0, 30.0, "Night darkness", WHITE);
            bar(ui, 50.0, 20.0, 100.0, 6.0);
        });
        assert_eq!(on_bar.problems().len(), 1, "{:?}", on_bar.problems());
        let on_text = shot(|ui| {
            ui.text(10.0, 30.0, "Night", WHITE);
            ui.text(20.0, 30.0, "darkness", WHITE);
        });
        assert_eq!(on_text.problems().len(), 1);
        let off = shot(|ui| ui.text(180.0, 30.0, "darkness", WHITE));
        assert_eq!(off.problems().len(), 1);
    }

    #[test]
    fn text_on_its_button_or_beside_a_bar_is_right() {
        let s = shot(|ui| {
            bar(ui, 5.0, 10.0, 60.0, 30.0);
            ui.text(10.0, 30.0, "OK", [0.0, 0.0, 0.0, 1.0]);
            bar(ui, 5.0, 60.0, 60.0, 6.0);
            ui.text(70.0, 70.0, "75%", WHITE);
        });
        assert!(s.problems().is_empty(), "{:?}", s.problems());
    }

    #[test]
    fn widgets_half_on_each_other_are_wrong() {
        let s = shot(|ui| {
            ui.interact(WidgetId(1), Rect::new(0.0, 0.0, 200.0, 100.0));
            ui.interact(WidgetId(2), Rect::new(10.0, 10.0, 50.0, 50.0));
            ui.interact(WidgetId(3), Rect::new(40.0, 40.0, 50.0, 50.0));
        });
        assert_eq!(s.problems().len(), 1, "{:?}", s.problems());
    }
}
