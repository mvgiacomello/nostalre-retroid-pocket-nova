//! Draws a themed look's pieces ([`ThemeArt`]) on whole pixels: a frame's ends keep their size, its middle repeats.
use crate::draw::{self, DrawCall, TextureRef};
use crate::frame::UiFrame;
use crate::rect::Rect;
use nostalre_renderer::ui_renderer::UiVertex;
use nostalre_renderer::ui_theme::{Cut, Piece, TEXTURE, ThemeArt};

/// A stretch of the screen and the stretch of the texture on it, in pixels
#[derive(Debug, Clone, Copy, PartialEq)]
struct Span {
    to: (i32, i32),
    from: (u32, u32),
    middle: bool,
}

/// `cut`'s end, middles and end over `from..to`. The middles are cut alike at both ends; where there is no room for
/// the ends themselves, each gives way
fn spans(cut: [u32; 4], from: i32, to: i32) -> Vec<Span> {
    let total = (to - from).max(0) as u32;
    let (mut first, mut last) = (cut[1] - cut[0], cut[3] - cut[2]);
    if first + last > total {
        first = total * first / (first + last);
        last = total - first;
    }
    let mut out = Vec::new();
    let mut add = |at: u32, len: u32, source: u32, middle: bool| {
        if len > 0 {
            out.push(Span {
                to: (from + at as i32, from + (at + len) as i32),
                from: (source, source + len),
                middle,
            });
        }
    };
    add(0, first, cut[0], false);
    let (tile, room) = (cut[2] - cut[1], total - first - last);
    if tile > 0 {
        let mut skip = (room.div_ceil(tile) * tile - room) / 2;
        let mut at = 0;
        while at < room {
            let len = (tile - skip).min(room - at);
            add(first + at, len, cut[1] + skip, true);
            at += len;
            skip = 0;
        }
    }
    add(total - last, last, cut[3] - last, false);
    out
}

/// What of `spans` lies from `start` to `end`
fn cut_off(spans: Vec<Span>, start: i32, end: i32) -> Vec<Span> {
    spans
        .into_iter()
        .filter(|s| s.to.0 < end && s.to.1 > start)
        .map(|mut s| {
            let (under, over) = ((start - s.to.0).max(0), (s.to.1 - end).max(0));
            s.to = (s.to.0 + under, s.to.1 - over);
            s.from = (s.from.0 + under as u32, s.from.1 - over as u32);
            s
        })
        .collect()
}

/// `shown`: the part of its width there is of it, from and to
fn mesh(
    art: &ThemeArt,
    cut: Cut,
    r: Rect,
    shown: (f32, f32),
    tint: [f32; 4],
) -> (Vec<UiVertex>, Vec<u32>) {
    let dpi = art.dpi_scale;
    let px = |v: f32| (v * dpi).round() as i32;
    let margin = cut.margin as i32;
    let across = spans(cut.x, px(r.x) - margin, px(r.x + r.w) + margin);
    let across = cut_off(
        across,
        px(r.x + shown.0) - margin,
        px(r.x + shown.1) + margin,
    );
    let down = spans(cut.y, px(r.y) - margin, px(r.y + r.h) + margin);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let (w, h) = (art.size.0 as f32, art.size.1 as f32);
    for row in &down {
        for col in &across {
            if cut.hollow && row.middle && col.middle {
                continue;
            }
            let base = vertices.len() as u32;
            for (y, v) in [(row.to.0, row.from.0), (row.to.1, row.from.1)] {
                for (x, u) in [(col.to.0, col.from.0), (col.to.1, col.from.1)] {
                    vertices.push(UiVertex {
                        position: [x as f32 / dpi, y as f32 / dpi],
                        tex_coord: [u as f32 / w, v as f32 / h],
                        color: tint,
                    });
                }
            }
            indices.extend([0, 1, 2, 2, 1, 3].map(|i| base + i));
        }
    }
    (vertices, indices)
}

/// `piece` filling `r`, its shadow outside it. Nothing without a theme
pub fn piece(ui: &mut UiFrame, piece: Piece, r: Rect, tint: [f32; 4]) {
    filled(ui, piece, r, r.w, tint);
}

/// [`piece`] with only its first `shown` units across there: a bar's fill, which stays in place as it drains
pub fn filled(ui: &mut UiFrame, piece: Piece, r: Rect, shown: f32, tint: [f32; 4]) {
    let art = ui.ctx.theme.as_ref();
    let call = art.and_then(|art| piece_call(art, piece, r, (0.0, shown), tint));
    ui.draw_calls.extend(call);
}

/// [`filled`] for what is drawn outside a [`UiFrame`], `shown` from and to
pub fn piece_call(
    art: &ThemeArt,
    piece: Piece,
    r: Rect,
    shown: (f32, f32),
    tint: [f32; 4],
) -> Option<DrawCall> {
    let (vertices, indices) = mesh(art, art.cut(piece), r, shown, tint);
    (!vertices.is_empty()).then(|| DrawCall {
        vertices: vertices.into(),
        indices: indices.into(),
        texture: TextureRef::Named(TEXTURE.into()),
    })
}

/// All of `piece` once over `r`, larger or smaller than it was painted: one that is round
pub fn stretched(ui: &mut UiFrame, piece: Piece, r: Rect, tint: [f32; 4]) {
    let Some(art) = &ui.ctx.theme else {
        return;
    };
    let (cut, (w, h)) = (art.cut(piece), art.size);
    let uv = |x: u32, y: u32| [x as f32 / w as f32, y as f32 / h as f32];
    let (from, to) = (uv(cut.x[0], cut.y[0]), uv(cut.x[3], cut.y[3]));
    let (vertices, indices) = draw::quad_vertices_uv(r.x, r.y, r.w, r.h, from, to, tint);
    ui.draw_calls.push(DrawCall {
        vertices: vertices.into(),
        indices: indices.into(),
        texture: TextureRef::Named(TEXTURE.into()),
    });
}

/// `piece` as it was painted, its top left corner at (x, y)
pub fn picture(ui: &mut UiFrame, piece: Piece, x: f32, y: f32, tint: [f32; 4]) {
    let (w, h) = size(ui, piece);
    let (x, y) = (ui.atlas.snap_to_physical(x), ui.atlas.snap_to_physical(y));
    self::piece(ui, piece, Rect::new(x, y, w, h), tint);
}

/// The size `piece` was painted at, without its shadow, in UI units
pub fn size(ui: &UiFrame, piece: Piece) -> (f32, f32) {
    let art = ui.ctx.theme.as_ref();
    art.map_or((0.0, 0.0), |art| size_in(art, piece))
}

/// [`size`] for what is drawn outside a [`UiFrame`]
pub fn size_in(art: &ThemeArt, piece: Piece) -> (f32, f32) {
    let cut = art.cut(piece);
    let units = |at: [u32; 4]| (at[3] - at[0] - 2 * cut.margin) as f32 / art.dpi_scale;
    (units(cut.x), units(cut.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUT: [u32; 4] = [100, 110, 130, 140];

    /// Every pixel once, in order
    fn whole(spans: &[Span], from: i32, to: i32) {
        assert_eq!((spans[0].to.0, spans.last().unwrap().to.1), (from, to));
        assert!(spans.windows(2).all(|w| w[0].to.1 == w[1].to.0));
        let as_long = |s: &Span| s.to.1 - s.to.0 == (s.from.1 - s.from.0) as i32;
        assert!(spans.iter().all(as_long), "stretched: {spans:?}");
    }

    #[test]
    fn a_middle_repeats_and_is_cut_alike_at_both_ends() {
        let s = spans(CUT, -5, 75);
        whole(&s, -5, 75);
        let middles: Vec<_> = s.iter().filter(|s| s.middle).map(|s| s.from).collect();
        assert_eq!(middles, [(110, 130), (110, 130), (110, 130)]);
        let s = spans(CUT, 0, 50);
        whole(&s, 0, 50);
        assert_eq!((s[1].from, s[2].from), ((115, 130), (110, 125)));
    }

    #[test]
    fn what_fills_a_bar_stays_in_place_as_it_drains() {
        let full = spans(CUT, 0, 50);
        let half = cut_off(full.clone(), 0, 30);
        whole(&half, 0, 30);
        assert_eq!(half[..2], full[..2]);
        assert_eq!(half[2].from, (110, 115));
        assert!(cut_off(full.clone(), 0, 0).is_empty());
        // a light that runs along it: the picture stays where it is
        for part in cut_off(full.clone(), 12, 33) {
            assert!(part.to.0 >= 12 && part.to.1 <= 33);
            let whole = full.iter().find(|s| s.to.1 > part.to.0).unwrap();
            assert_eq!(
                part.from.0 as i32 - part.to.0,
                whole.from.0 as i32 - whole.to.0
            );
            assert_eq!(part.from.1 - part.from.0, (part.to.1 - part.to.0) as u32);
        }
    }

    #[test]
    fn a_piece_with_no_room_shrinks_to_its_outer_edges() {
        let s = spans(CUT, 0, 12);
        whole(&s, 0, 12);
        assert_eq!((s[0].from, s[1].from), ((100, 106), (134, 140)));
        assert!(spans(CUT, 4, 4).is_empty() && spans(CUT, 4, 0).is_empty());
    }
}
