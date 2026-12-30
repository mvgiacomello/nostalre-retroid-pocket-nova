//! The map's surface as the third-person camera must stay over it: the ground, the water on it and what is walked on
//! (a bridge is a model, only the walkable cells know its height), the highest of them. World Y grows downwards.

use glam::Vec2;
use nostalre_formats::gat::GatFile;
use nostalre_formats::gnd::GndFile;
use nostalre_formats::map_water::MapWater;

/// Where nothing is to be seen: far under every map
const NOTHING: f32 = 1e4;

/// Cells of half a GND cell, the GAT's
pub(crate) struct Relief {
    size: (i32, i32),
    cell: f32,
    /// Heights at the south west, south east, north west and north east corners
    tops: Vec<[f32; 4]>,
}

impl Relief {
    pub fn new(gnd: &GndFile, water: Option<&MapWater>, gat: Option<&GatFile>) -> Self {
        let size = (gnd.width.max(0) * 2, gnd.height.max(0) * 2);
        // one of another size does not lie over this ground
        let gat = gat.filter(|gat| (gat.width, gat.height) == size);
        let mut tops = Vec::with_capacity(size.0 as usize * size.1 as usize);
        for y in 0..size.1 {
            for x in 0..size.0 {
                let mut top = ground_corners(gnd, water, x, y);
                if let Some(gat) = gat
                    && gat.is_walkable(x, y)
                {
                    let cell = &gat.cells[(y * size.0 + x) as usize];
                    let walked = [
                        cell.height_sw,
                        cell.height_se,
                        cell.height_nw,
                        cell.height_ne,
                    ];
                    for (top, walked) in top.iter_mut().zip(walked) {
                        *top = top.min(walked);
                    }
                }
                tops.push(top);
            }
        }
        Self {
            size,
            cell: gnd.zoom / 2.0,
            tops,
        }
    }

    /// The height at (x, z), none off the map
    pub fn at(&self, at: Vec2) -> Option<f32> {
        let cell = at / self.cell;
        let (x, y) = (cell.x.floor(), cell.y.floor());
        let on_map = x >= 0.0 && y >= 0.0 && x < self.size.0 as f32 && y < self.size.1 as f32;
        // not a number is on no map either
        if !on_map {
            return None;
        }
        let tops = self
            .tops
            .get(y as usize * self.size.0 as usize + x as usize)?;
        Some(between(tops, cell.x - x, cell.y - y))
    }
}

fn between(corners: &[f32; 4], fx: f32, fy: f32) -> f32 {
    let south = corners[0] * (1.0 - fx) + corners[1] * fx;
    let north = corners[2] * (1.0 - fx) + corners[3] * fx;
    south * (1.0 - fy) + north * fy
}

/// The quarter (x, y) of a GND cell, with the water that is drawn over it (`water::build_water_mesh`)
fn ground_corners(gnd: &GndFile, water: Option<&MapWater>, x: i32, y: i32) -> [f32; 4] {
    let (gx, gy) = (x / 2, y / 2);
    let Some(cell) = gnd.cells.get((gy * gnd.width + gx) as usize) else {
        return [NOTHING; 4];
    };
    if cell.surface_up < 0 {
        return [NOTHING; 4];
    }
    let whole = [
        cell.height_sw,
        cell.height_se,
        cell.height_nw,
        cell.height_ne,
    ];
    let (fx, fy) = ((x % 2) as f32 / 2.0, (y % 2) as f32 / 2.0);
    let corners = [(0.0, 0.0), (0.5, 0.0), (0.0, 0.5), (0.5, 0.5)];
    let ground = corners.map(|(dx, dy)| between(&whole, fx + dx, fy + dy));
    let Some(zone) = water.map(|water| water.zone_at(gnd, gx, gy)) else {
        return ground;
    };
    let deepest = whole.into_iter().fold(f32::MIN, f32::max);
    if zone.water_type < 0 || deepest < zone.level - zone.wave_height {
        return ground;
    }
    ground.map(|top| top.min(zone.level - zone.wave_height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::enums::EnumWithMaskValueU16;
    use nostalre_formats::gat::GatCell;
    use nostalre_formats::gnd::{GndCell, GndWaterZone};
    use nostalre_formats::map_water::MapWater;

    /// 2 x 1 cells: a slope from 0 up to 20 and nothing
    fn gnd() -> GndFile {
        let cell = |west: f32, east: f32, up: i32| GndCell {
            height_sw: west,
            height_se: east,
            height_nw: west,
            height_ne: east,
            surface_up: up,
            surface_south: -1,
            surface_east: -1,
        };
        GndFile {
            version: (1, 7),
            width: 2,
            height: 1,
            zoom: 10.0,
            textures: vec![],
            lightmaps: vec![],
            surfaces: vec![],
            cells: vec![cell(0.0, -20.0, 0), cell(-50.0, -50.0, -1)],
            water: None,
        }
    }

    #[test]
    fn the_height_is_the_highest_of_ground_water_and_walkway() {
        let gnd = gnd();
        let dry = Relief::new(&gnd, None, None);
        for x in [0.0, 2.5, 5.0, 7.5] {
            assert_eq!(dry.at(Vec2::new(x, 3.0)), Some(-2.0 * x));
        }
        assert_eq!(dry.at(Vec2::new(12.0, 3.0)), Some(NOTHING));

        let zone = GndWaterZone {
            level: -8.0,
            water_type: 0,
            wave_height: 1.0,
            wave_speed: 0.0,
            wave_pitch: 0.0,
            anim_speed: 0,
        };
        let water = MapWater {
            zones: vec![zone],
            split: (1, 1),
        };
        let wet = Relief::new(&gnd, Some(&water), None);
        assert_eq!(wet.at(Vec2::new(0.0, 3.0)), Some(-9.0));
        assert_eq!(wet.at(Vec2::new(9.9, 3.0)), Some(-19.8));

        // a bridge at 30 over the first two of the 4 x 2 walkable cells, and one over nothing
        let cell = |height: f32, flags: u16| GatCell {
            height_sw: height,
            height_se: height,
            height_nw: height,
            height_ne: height,
            cell_flags: flags,
        };
        let walkable = models::enums::cell::CellType::Walkable;
        let on = EnumWithMaskValueU16::as_flag(&walkable);
        // walkable and not in turn
        let cells = (0..8).map(|n| match n % 2 {
            0 => cell(-30.0, on),
            _ => cell(-90.0, 0),
        });
        let gat = GatFile {
            version: (1, 2),
            width: 4,
            height: 2,
            cells: cells.collect(),
        };
        let bridged = Relief::new(&gnd, None, Some(&gat));
        let tops = [2.0, 7.5, 12.0, 17.0].map(|x| bridged.at(Vec2::new(x, 3.0)).unwrap());
        assert_eq!(tops, [-30.0, -15.0, -30.0, NOTHING]);
    }

    #[test]
    fn off_the_map_is_nowhere() {
        let relief = Relief::new(&gnd(), None, None);
        for at in [(-0.1, 5.0), (20.0, 5.0), (5.0, -1.0), (5.0, 10.0)] {
            assert_eq!(relief.at(Vec2::from(at)), None);
        }
        assert_eq!(relief.at(Vec2::NAN), None);
    }
}
