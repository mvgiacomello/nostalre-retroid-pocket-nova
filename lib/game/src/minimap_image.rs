//! A minimap drawn from the map's walk cells, for the many maps the archives have no picture of (interiors,
//! instances, the novice islands): where one can walk, the water, and the rest dark.

use nostalre_formats::gat::GatFile;

/// Its sides in pixels, the archives' pictures' own
pub const SIZE: u32 = 512;

const FLOOR: [u8; 4] = [150, 158, 150, 255];
const WATER: [u8; 4] = [84, 122, 158, 255];
/// Walls and what is off the map, near the shade the minimap has with no picture
const REST: [u8; 4] = [20, 20, 28, 255];

/// The picture as RGBA rows from the top. The map lies in it as in kRO's: centred, one scale both ways, north
/// up, which is how the minimap window puts its marks on it.
pub fn from_gat(gat: &GatFile) -> Vec<u8> {
    let (w, h) = (gat.width as f32, gat.height as f32);
    let span = w.max(h);
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for row in 0..SIZE {
        let y = h / 2.0 - ((row as f32 + 0.5) / SIZE as f32 - 0.5) * span;
        for column in 0..SIZE {
            let x = w / 2.0 + ((column as f32 + 0.5) / SIZE as f32 - 0.5) * span;
            rgba.extend_from_slice(&color(gat, x.floor() as i32, y.floor() as i32));
        }
    }
    rgba
}

fn color(gat: &GatFile, x: i32, y: i32) -> [u8; 4] {
    // the last column and row are marked walkable on most maps though nothing is there: a line along two sides
    let edge = x + 1 == gat.width || y + 1 == gat.height;
    if edge || !gat.is_walkable(x, y) {
        REST
    } else if gat.cells[(y * gat.width + x) as usize].is_water() {
        WATER
    } else {
        FLOOR
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostalre_formats::gat::GatCell;

    /// A map of walls
    fn walls(width: i32, height: i32) -> GatFile {
        GatFile {
            version: (1, 2),
            width,
            height,
            cells: (0..width * height)
                .map(|_| GatCell {
                    height_sw: 0.0,
                    height_se: 0.0,
                    height_nw: 0.0,
                    height_ne: 0.0,
                    cell_flags: 0,
                })
                .collect(),
        }
    }

    fn at(image: &[u8], column: u32, row: u32) -> [u8; 4] {
        let i = ((row * SIZE + column) * 4) as usize;
        image[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn north_is_up_and_water_is_told_from_floor() {
        // 4 by 4 cells, 128 pixels each: floor in the south-west, water north-east of it
        let mut gat = walls(4, 4);
        gat.set_cell_type(0, 0, 0);
        gat.set_cell_type(2, 2, 3);
        let image = from_gat(&gat);
        assert_eq!(image.len(), (SIZE * SIZE * 4) as usize);
        assert_eq!(at(&image, 0, SIZE - 1), FLOOR);
        assert_eq!(at(&image, 127, 384), FLOOR);
        assert_eq!(at(&image, 128, 383), REST);
        assert_eq!(at(&image, 256, 255), WATER);
        assert_eq!(at(&image, 383, 128), WATER);
        assert_eq!(at(&image, 0, 0), REST);
    }

    #[test]
    fn a_narrow_map_is_centred() {
        let mut gat = walls(2, 4);
        for y in 0..4 {
            gat.set_cell_type(0, y, 0);
        }
        let image = from_gat(&gat);
        assert_eq!(at(&image, 127, 200), REST);
        assert_eq!(at(&image, 128, 200), FLOOR);
        assert_eq!(at(&image, 255, 200), FLOOR);
        assert_eq!(at(&image, 256, 200), REST);
    }

    #[test]
    fn the_walkable_line_along_the_far_edges_is_left_out() {
        let mut gat = walls(4, 4);
        for i in 0..4 {
            gat.set_cell_type(3, i, 0);
            gat.set_cell_type(i, 3, 0);
        }
        assert!(from_gat(&gat).chunks_exact(4).all(|p| p == REST));
    }
}
