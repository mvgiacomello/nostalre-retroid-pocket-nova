//! The map's surface as the third-person camera must stay over it: the ground, the water on it and what is walked on
//! (a bridge is a model, only the walkable cells know its height), the highest of them.
//!
//! Rooms and many caves stand in black: cells with a black top, or none, as high as the walls. Nothing is in there but
//! the walls' backs, so the camera may be: `terrain.wgsl` takes the black and the backs away where they hide the
//! player. World Y grows downwards.

use crate::camera_arm::Ground;
use glam::{Vec2, Vec3};
use nostalre_formats::gat::GatFile;
use nostalre_formats::gnd::GndFile;
use nostalre_formats::map_water::MapWater;

/// Of the body over the feet: what must be seen
const BODY: [f32; 3] = [1.0, 7.0, 13.0];
const LOOK_STEP: f32 = 2.5;

/// Cells of half a GND cell, the GAT's
pub(crate) struct Relief {
    size: (i32, i32),
    cell: f32,
    /// Heights at the south west, south east, north west and north east corners
    tops: Vec<[f32; 4]>,
    hollow: Vec<bool>,
}

impl Relief {
    /// `black`: which of the ground's textures are
    pub fn new(
        gnd: &GndFile,
        water: Option<&MapWater>,
        gat: Option<&GatFile>,
        black: &[bool],
    ) -> Self {
        let size = (gnd.width.max(0) * 2, gnd.height.max(0) * 2);
        // one of another size does not lie over this ground
        let gat = gat.filter(|gat| (gat.width, gat.height) == size);
        let cells = size.0 as usize * size.1 as usize;
        let (mut tops, mut hollow) = (Vec::with_capacity(cells), Vec::with_capacity(cells));
        for y in 0..size.1 {
            for x in 0..size.0 {
                let (mut top, mut is_hollow) = ground_corners(gnd, water, black, x, y);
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
                        *top = if is_hollow { walked } else { top.min(walked) };
                    }
                    is_hollow = false;
                }
                tops.push(top);
                hollow.push(is_hollow);
            }
        }
        Self {
            size,
            cell: gnd.zoom / 2.0,
            tops,
            hollow,
        }
    }

    /// The ground at (x, z), none off the map
    pub fn at(&self, at: Vec2) -> Option<Ground> {
        let cell = at / self.cell;
        let (x, y) = (cell.x.floor(), cell.y.floor());
        let on_map = x >= 0.0 && y >= 0.0 && x < self.size.0 as f32 && y < self.size.1 as f32;
        // not a number is on no map either
        if !on_map {
            return None;
        }
        let index = y as usize * self.size.0 as usize + x as usize;
        Some(Ground {
            top: between(self.tops.get(index)?, cell.x - x, cell.y - y),
            hollow: *self.hollow.get(index)?,
        })
    }

    /// Whether the black round a room is between the player, by the feet, and the eye
    pub fn hides(&self, feet: Vec3, eye: Vec3) -> bool {
        BODY.iter().any(|&up| {
            let from = feet - Vec3::Y * up;
            let steps = (from.distance(eye) / LOOK_STEP) as usize;
            // not the cell stood on
            (1..steps).any(|n| {
                let at = from.lerp(eye, n as f32 / steps as f32);
                self.at(Vec2::new(at.x, at.z))
                    .is_some_and(|ground| ground.hollow && at.y > ground.top)
            })
        })
    }
}

fn between(corners: &[f32; 4], fx: f32, fy: f32) -> f32 {
    let south = corners[0] * (1.0 - fx) + corners[1] * fx;
    let north = corners[2] * (1.0 - fx) + corners[3] * fx;
    south * (1.0 - fy) + north * fy
}

/// The quarter (x, y) of a GND cell, with the water that is drawn over it (`water::build_water_mesh`), and whether it
/// is hollow
fn ground_corners(
    gnd: &GndFile,
    water: Option<&MapWater>,
    black: &[bool],
    x: i32,
    y: i32,
) -> ([f32; 4], bool) {
    let (gx, gy) = (x / 2, y / 2);
    let Some(cell) = gnd.cells.get((gy * gnd.width + gx) as usize) else {
        return ([0.0; 4], true);
    };
    let texture = usize::try_from(cell.surface_up)
        .ok()
        .and_then(|surface| gnd.surfaces.get(surface))
        .map(|surface| usize::try_from(surface.texture_id).unwrap_or(usize::MAX));
    let whole = [
        cell.height_sw,
        cell.height_se,
        cell.height_nw,
        cell.height_ne,
    ];
    let (fx, fy) = ((x % 2) as f32 / 2.0, (y % 2) as f32 / 2.0);
    let corners = [(0.0, 0.0), (0.5, 0.0), (0.0, 0.5), (0.5, 0.5)];
    let ground = corners.map(|(dx, dy)| between(&whole, fx + dx, fy + dy));
    if texture.is_none_or(|texture| black.get(texture) == Some(&true)) {
        return (ground, true);
    }
    let Some(zone) = water.map(|water| water.zone_at(gnd, gx, gy)) else {
        return (ground, false);
    };
    let deepest = whole.into_iter().fold(f32::MIN, f32::max);
    if zone.water_type < 0 || deepest < zone.level - zone.wave_height {
        return (ground, false);
    }
    let wet = ground.map(|top| top.min(zone.level - zone.wave_height));
    (wet, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::enums::EnumWithMaskValueU16;
    use nostalre_formats::gat::GatCell;
    use nostalre_formats::gnd::{GndCell, GndSurface, GndWaterZone};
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
            surfaces: [0, 1]
                .map(|texture_id| GndSurface {
                    tex_u: [0.0; 4],
                    tex_v: [0.0; 4],
                    texture_id,
                    lightmap_id: 0,
                    color_bgra: [255; 4],
                })
                .into(),
            cells: vec![cell(0.0, -20.0, 0), cell(-50.0, -50.0, -1)],
            water: None,
        }
    }

    fn solid(top: f32) -> Ground {
        Ground { top, hollow: false }
    }

    #[test]
    fn black_and_bare_cells_are_hollow_and_hide_who_is_behind_them() {
        // a room's floor, then 50 high: black, bare or rock
        for (surface, hollow) in [(1, true), (-1, true), (0, false)] {
            let mut gnd = gnd();
            gnd.cells[0].height_se = 0.0;
            gnd.cells[0].height_ne = 0.0;
            gnd.cells[1].surface_up = surface;
            let relief = Relief::new(&gnd, None, None, &[false, true]);
            let top = Ground { top: -50.0, hollow };
            assert_eq!(relief.at(Vec2::new(15.0, 5.0)), Some(top));
            let feet = Vec3::new(5.0, 0.0, 5.0);
            assert_eq!(relief.hides(feet, Vec3::new(19.0, -30.0, 5.0)), hollow);
            // from over it, and from inside the room
            assert!(!relief.hides(feet, Vec3::new(19.0, -300.0, 5.0)));
            assert!(!relief.hides(feet, Vec3::new(1.0, -30.0, 5.0)));
        }
    }

    #[test]
    fn the_height_is_the_highest_of_ground_water_and_walkway() {
        let gnd = gnd();
        let dry = Relief::new(&gnd, None, None, &[false, true]);
        for x in [0.0, 2.5, 5.0, 7.5] {
            assert_eq!(dry.at(Vec2::new(x, 3.0)), Some(solid(-2.0 * x)));
        }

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
        let wet = Relief::new(&gnd, Some(&water), None, &[false, true]);
        assert_eq!(wet.at(Vec2::new(0.0, 3.0)), Some(solid(-9.0)));
        assert_eq!(wet.at(Vec2::new(9.9, 3.0)), Some(solid(-19.8)));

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
        let bridged = Relief::new(&gnd, None, Some(&gat), &[false, true]);
        let tops = [2.0, 7.5, 12.0].map(|x| bridged.at(Vec2::new(x, 3.0)).unwrap());
        assert_eq!(tops, [-30.0, -15.0, -30.0].map(solid));
    }

    #[test]
    fn off_the_map_is_nowhere() {
        let relief = Relief::new(&gnd(), None, None, &[false, true]);
        for at in [(-0.1, 5.0), (20.0, 5.0), (5.0, -1.0), (5.0, 10.0)] {
            assert_eq!(relief.at(Vec2::from(at)), None);
        }
        assert_eq!(relief.at(Vec2::NAN), None);
    }
}
