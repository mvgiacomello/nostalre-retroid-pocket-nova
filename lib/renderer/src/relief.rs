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

/// What stands between the player and the eye round a room, the later the more it counts
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Hidden {
    No,
    /// A painted wall that faces the eye, as a maze has
    ByWall,
    /// Black, and nothing else to the eye's side
    ByBlack,
    /// The black top of such a wall
    ByTop,
}

/// Cells of half a GND cell, the GAT's
pub(crate) struct Relief {
    size: (i32, i32),
    cell: f32,
    /// Heights at the south west, south east, north west and north east corners
    tops: Vec<[f32; 4]>,
    hollow: Vec<bool>,
    /// By GND cell: whether its wall to the north and to the east is painted
    painted: Vec<[bool; 2]>,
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
        let is_painted = |surface: i32| {
            let texture = usize::try_from(surface)
                .ok()
                .and_then(|surface| gnd.surfaces.get(surface))
                .and_then(|surface| usize::try_from(surface.texture_id).ok());
            texture.is_some_and(|texture| black.get(texture) == Some(&false))
        };
        let painted = gnd.cells.iter();
        let painted = painted
            .map(|cell| [cell.surface_south, cell.surface_east].map(is_painted))
            .collect();
        Self {
            size,
            cell: gnd.zoom / 2.0,
            tops,
            hollow,
            painted,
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

    /// Whether a look meets black at a point, not a painted wall it comes in through from `side`
    pub fn is_black_from(&self, side: Option<Vec3>, at: Vec3) -> bool {
        let over = |at: Vec3| Vec2::new(at.x, at.z);
        let Some(here) = self.at(over(at)).filter(|ground| ground.hollow) else {
            return false;
        };
        // out of a higher one it is the wall's back, and black
        let is_front = |side: Vec2| {
            self.at(side).is_none_or(|ground| ground.top > here.top)
                && self.wall_between(side, over(at))
        };
        !side.map(over).is_some_and(is_front)
    }

    /// Whether the black round a room is between the player, by the feet, and the eye
    pub fn hides(&self, feet: Vec3, eye: Vec3) -> Hidden {
        BODY.iter()
            .map(|&up| self.hides_point(feet - Vec3::Y * up, eye))
            .max()
            .unwrap_or(Hidden::No)
    }

    fn hides_point(&self, from: Vec3, eye: Vec3) -> Hidden {
        let steps = (from.distance(eye) / LOOK_STEP) as usize;
        let mut hidden = Hidden::No;
        // the hollow the look went into: its top, where it was last, and whether it is still under the top
        let mut inside: Option<(f32, Vec2, bool)> = None;
        // not the cell stood on
        for n in 1..steps {
            let at = from.lerp(eye, n as f32 / steps as f32);
            let over = Vec2::new(at.x, at.z);
            let ground = self.at(over);
            if let Some((top, last, under)) = inside {
                let goes_on = ground.is_some_and(|ground| ground.hollow && ground.top <= top);
                let under = under && at.y > top;
                if !goes_on && self.wall_between(last, over) {
                    return if under { Hidden::ByWall } else { Hidden::ByTop };
                }
                inside = goes_on.then_some((top, over, under));
            }
            if let Some(ground) = ground
                && ground.hollow
                && at.y > ground.top
            {
                inside = Some((ground.top, over, true));
                hidden = Hidden::ByBlack;
            }
        }
        hidden
    }

    /// Whether a painted wall is between two places a step apart
    fn wall_between(&self, a: Vec2, b: Vec2) -> bool {
        let cell = |at: Vec2| (at / (self.cell * 2.0)).floor().as_ivec2();
        let (a, b) = (cell(a), cell(b));
        let low = a.min(b);
        let painted = |x: i32, y: i32, side: usize| {
            let index = y as i64 * i64::from(self.size.0 / 2) + i64::from(x);
            usize::try_from(index)
                .ok()
                .and_then(|index| self.painted.get(index))
                .is_some_and(|sides| sides[side])
        };
        (a.y != b.y && painted(a.x, low.y, 0)) || (a.x != b.x && painted(low.x, b.y, 1))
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
        // a room's floor, then 50 high: black, bare or rock, and a floor again
        for (surface, hollow) in [(1, true), (-1, true), (0, false)] {
            // the last wall, toward the eye: black, none or painted
            for (wall, side, top) in [
                (1, Hidden::ByBlack, Hidden::ByBlack),
                (-1, Hidden::ByBlack, Hidden::ByBlack),
                (0, Hidden::ByWall, Hidden::ByTop),
            ] {
                let mut gnd = gnd();
                gnd.width = 5;
                gnd.cells[0].height_se = 0.0;
                gnd.cells[0].height_ne = 0.0;
                gnd.cells[0].surface_east = 0;
                gnd.cells[1].surface_up = surface;
                gnd.cells[1].surface_east = wall;
                for _ in 2..5 {
                    gnd.cells.push(GndCell {
                        surface_east: -1,
                        ..gnd.cells[0]
                    });
                }
                let relief = Relief::new(&gnd, None, None, &[false, true]);
                let there = Ground { top: -50.0, hollow };
                assert_eq!(relief.at(Vec2::new(15.0, 5.0)), Some(there));
                let feet = Vec3::new(5.0, 0.0, 5.0);
                let hides = |up: f32| relief.hides(feet, Vec3::new(49.0, -up, 5.0));
                let when_hollow = |by| if hollow { by } else { Hidden::No };
                // through its side, through its top, and from over it
                assert_eq!(hides(30.0), when_hollow(side), "{surface} {wall}");
                assert_eq!(hides(160.0), when_hollow(top), "{surface} {wall}");
                assert_eq!(hides(900.0), Hidden::No);
                // a tap from the room behind meets that last wall, from over it or out of the room the black
                let middle = Vec3::new(15.0, -30.0, 5.0);
                let behind = Vec3::new(25.0, -30.0, 5.0);
                let room = Vec3::new(5.0, -30.0, 5.0);
                assert_eq!(relief.is_black_from(None, middle), hollow);
                assert_eq!(
                    relief.is_black_from(Some(behind), middle),
                    hollow && wall != 0
                );
                assert!(!relief.is_black_from(None, behind));
                assert!(!relief.is_black_from(Some(middle), room));
                // from inside the room
                let inside = Vec3::new(1.0, -30.0, 5.0);
                assert_eq!(relief.hides(feet, inside), Hidden::No);
            }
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
