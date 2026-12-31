//! A themed look's art: pieces painted large, brought to the screen's own pixels and packed into one texture, so a
//! frame stays sharp at every UI scale and a whole window is a few draw calls. `tools/forge-theme` bakes the pieces.
use image::{Rgba, Rgba32FImage, RgbaImage, imageops};

/// The packed texture's name among the UI's textures
pub const TEXTURE: &str = "nostalre/theme";
/// The painted pixels of one UI unit
const PAINTED: f32 = 3.0;
/// Between two pieces in the texture
const GAP: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// A window's frame, embers in its seam
    Frame,
    /// The same gone cold: the embers breathe over it
    FrameCold,
    /// The iron under everything
    Plate,
    /// The recess a picture stands in
    Well,
    Row,
    RowPicked,
    /// The wedge at the picked row
    Pick,
    Button,
    ButtonHot,
    /// A controller's button on it
    Cap,
    Divider,
    Socket,
    SocketFull,
    /// The mask over a window
    Crest,
    /// A dialog's slimmer frame, and the same with embers in its seam
    Panel,
    PanelHot,
    /// The frame of a small plate over the world
    PanelSmall,
    /// The ground of a page over the whole screen
    Wall,
    /// A skill's or an item's place
    Slot,
    SlotPicked,
    /// A small plate for a word or two
    Tag,
    /// A bar's rim and its empty inside
    Trough,
    /// What fills a bar
    FluidHp,
    FluidSp,
    FluidXp,
    /// Around the round map
    Collar,
}

/// A piece as painted: how its columns and rows divide into an end, a middle that repeats and an end, and the width
/// of its shadow's margin, which lies outside the piece's place
struct Painted {
    png: &'static [u8],
    cols: [u32; 3],
    rows: [u32; 3],
    margin: u32,
}

macro_rules! painted {
    ($name:literal, $cols:expr, $rows:expr, $margin:expr) => {
        Painted {
            png: include_bytes!(concat!("theme/forge/", $name, ".png")),
            cols: $cols,
            rows: $rows,
            margin: $margin,
        }
    };
}

/// In [`Piece`]'s order
const FORGE: [Painted; 26] = [
    painted!("slab", [320, 256, 320], [320, 256, 320], 40),
    painted!("slab_cold", [320, 256, 320], [320, 256, 320], 40),
    painted!("plate", [0, 512, 0], [0, 512, 0], 0),
    painted!("well", [128, 256, 128], [128, 256, 128], 16),
    painted!("row", [64, 256, 64], [50, 28, 50], 16),
    painted!("row_pick", [64, 256, 64], [50, 28, 50], 16),
    painted!("pick", [0, 80, 0], [0, 96, 0], 8),
    painted!("btn", [80, 256, 80], [66, 32, 66], 16),
    painted!("btn_hot", [80, 256, 80], [66, 32, 66], 16),
    painted!("cap", [40, 112, 40], [0, 88, 0], 8),
    painted!("divider", [0, 384, 0], [0, 56, 0], 0),
    painted!("socket", [0, 80, 0], [0, 80, 0], 0),
    painted!("socket_full", [0, 80, 0], [0, 80, 0], 0),
    painted!("crest", [0, 222, 0], [0, 236, 0], 0),
    painted!("panel", [144, 256, 144], [144, 256, 144], 28),
    painted!("panel_hot", [144, 256, 144], [144, 256, 144], 28),
    painted!("panel_s", [96, 256, 96], [96, 256, 96], 20),
    painted!("wall", [128, 512, 128], [128, 512, 128], 0),
    painted!("slot", [56, 240, 56], [56, 240, 56], 16),
    painted!("slot_pick", [56, 240, 56], [56, 240, 56], 16),
    painted!("tag", [40, 240, 40], [30, 20, 30], 8),
    painted!("trough", [32, 256, 32], [28, 16, 28], 8),
    painted!("fluid_hp", [0, 128, 0], [0, 128, 0], 0),
    painted!("fluid_sp", [0, 128, 0], [0, 128, 0], 0),
    painted!("fluid_xp", [0, 128, 0], [0, 128, 0], 0),
    painted!("collar", [0, 600, 0], [0, 600, 0], 0),
];

/// Where a piece's end, middle and end lie in the packed texture, in its pixels
#[derive(Debug, Clone, Copy, Default)]
pub struct Cut {
    pub x: [u32; 4],
    pub y: [u32; 4],
    pub margin: u32,
    /// Nothing is in its middle: not worth drawing
    pub hollow: bool,
}

pub struct ThemeArt {
    pub dpi_scale: f32,
    pub size: (u32, u32),
    pub image: RgbaImage,
    cuts: Vec<Cut>,
}

impl ThemeArt {
    /// The Dwarven Forge at a UI scale; `None`, with a warning, when it cannot be read
    pub fn forge(dpi_scale: f32) -> Option<Self> {
        match Self::build(&FORGE, dpi_scale) {
            Ok(art) => Some(art),
            Err(e) => {
                tracing::warn!("The theme's art cannot be read: {e}");
                None
            }
        }
    }

    fn build(painted: &[Painted], dpi_scale: f32) -> image::ImageResult<Self> {
        let scale = dpi_scale / PAINTED;
        let mut drawn = Vec::with_capacity(painted.len());
        for p in painted {
            drawn.push(scaled(p, scale)?);
        }

        // tallest first, row by row
        let mut order: Vec<usize> = (0..drawn.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(drawn[i].0.height()));
        let area: u32 = drawn.iter().map(|(i, _)| i.width() * i.height()).sum();
        let widest = drawn.iter().map(|(i, _)| i.width()).max().unwrap_or(1);
        let width = ((area as f32 * 1.2).sqrt() as u32).max(widest);
        let (mut x, mut y, mut row_h, mut height) = (0, 0, 0, 1);
        for i in order {
            let (image, cut) = &mut drawn[i];
            if x + image.width() > width {
                (x, y, row_h) = (0, y + row_h + GAP, 0);
            }
            cut.x = cut.x.map(|c| c + x);
            cut.y = cut.y.map(|c| c + y);
            x += image.width() + GAP;
            row_h = row_h.max(image.height());
            height = height.max(y + image.height());
        }
        let mut image = RgbaImage::new(width, height);
        for (piece, cut) in &drawn {
            imageops::replace(&mut image, piece, i64::from(cut.x[0]), i64::from(cut.y[0]));
        }
        Ok(Self {
            dpi_scale,
            size: (width, height),
            image,
            cuts: drawn.into_iter().map(|(_, cut)| cut).collect(),
        })
    }

    pub fn cut(&self, piece: Piece) -> Cut {
        self.cuts[piece as usize]
    }

    /// Frees the pixels once they are on the GPU; where the pieces are stays
    pub fn release_image(&mut self) {
        self.image = RgbaImage::new(0, 0);
    }
}

/// A piece at `scale`, each of its nine cells by itself: they meet on whole pixels, and a middle still repeats
/// without a seam
fn scaled(p: &Painted, scale: f32) -> image::ImageResult<(RgbaImage, Cut)> {
    let source = image::load_from_memory_with_format(p.png, image::ImageFormat::Png)?.to_rgba8();
    let edges = |cells: [u32; 3], size: &dyn Fn(u32) -> u32| {
        let mut at = [0; 4];
        for (i, cell) in cells.into_iter().enumerate() {
            at[i + 1] = at[i] + size(cell);
        }
        at
    };
    let size = |v: u32| match v {
        0 => 0,
        v => ((v as f32 * scale).round() as u32).max(1),
    };
    let (from_x, from_y) = (edges(p.cols, &|v| v), edges(p.rows, &|v| v));
    let (x, y) = (edges(p.cols, &size), edges(p.rows, &size));
    // colours weighed by their alpha, or a see-through pixel's colour would bleed into its neighbours
    let weighed = Rgba32FImage::from_fn(source.width(), source.height(), |px, py| {
        let [r, g, b, a] = source.get_pixel(px, py).0.map(|v| f32::from(v) / 255.0);
        Rgba([r * a, g * a, b * a, a])
    });
    let mut out = RgbaImage::new(x[3], y[3]);
    let mut hollow = false;
    for j in 0..3 {
        for i in 0..3 {
            let (w, h) = (x[i + 1] - x[i], y[j + 1] - y[j]);
            if w == 0 || h == 0 {
                continue;
            }
            let cell = imageops::crop_imm(&weighed, from_x[i], from_y[j], p.cols[i], p.rows[j]);
            let cell = imageops::resize(&*cell, w, h, imageops::FilterType::Triangle);
            hollow |= (i, j) == (1, 1) && cell.pixels().all(|px| px.0[3] < 1.0 / 255.0);
            for (px, py, color) in cell.enumerate_pixels() {
                let [r, g, b, a] = color.0;
                let plain = |c: f32| if a > 0.0 { c / a } else { 0.0 };
                let bytes = [plain(r), plain(g), plain(b), a]
                    .map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                out.put_pixel(x[i] + px, y[j] + py, Rgba(bytes));
            }
        }
    }
    let margin = (p.margin as f32 * scale).round() as u32;
    Ok((
        out,
        Cut {
            x,
            y,
            margin,
            hollow,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_is_whole_in_the_texture_and_apart_from_the_others() {
        for dpi in [1.0, 1.75] {
            let art = ThemeArt::forge(dpi).unwrap();
            let inside = |c: &Cut| c.x[3] <= art.size.0 && c.y[3] <= art.size.1 && c.x[3] > c.x[0];
            assert!(art.cuts.iter().all(inside), "{dpi}: {:?}", art.cuts);
            for (i, a) in art.cuts.iter().enumerate() {
                for b in &art.cuts[i + 1..] {
                    let apart =
                        a.x[3] < b.x[0] || b.x[3] < a.x[0] || a.y[3] < b.y[0] || b.y[3] < a.y[0];
                    assert!(apart, "{dpi}: {a:?} touches {b:?}");
                }
            }
        }
    }

    #[test]
    fn the_cells_are_those_of_the_pictures() {
        for p in &FORGE {
            let picture = image::load_from_memory(p.png).unwrap();
            let size = (p.cols.iter().sum(), p.rows.iter().sum());
            assert_eq!((picture.width(), picture.height()), size);
        }
    }

    #[test]
    fn a_window_shows_through_its_frame_and_not_through_its_iron() {
        let art = ThemeArt::forge(1.5).unwrap();
        assert!(art.cut(Piece::Frame).hollow && !art.cut(Piece::Plate).hollow);
        let plate = art.cut(Piece::Plate);
        assert_eq!(
            art.image.get_pixel(plate.x[1] + 9, plate.y[1] + 9).0[3],
            255
        );
    }

    #[test]
    fn what_cannot_be_read_is_an_error() {
        let broken = [Painted {
            png: b"not a picture",
            cols: [0, 1, 0],
            rows: [0, 1, 0],
            margin: 0,
        }];
        assert!(ThemeArt::build(&broken, 1.0).is_err());
    }
}
