//! The walls of the map's models, for the third-person camera to stop at: in a grid, so a look asks few of them.

use glam::{Vec2, Vec3};
use std::collections::HashMap;

const CELL: f32 = 10.0;
/// Up or down more than this a face is a floor or a roof
const STEEP: f32 = 0.7;
/// Lower ones are seen over
const TALL: f32 = 12.0;
/// A wall is as wide as the character: this far to each side of the look it is there too, about as far away. Posts and
/// trunks are not, they are seen through (cut_away.wgsl)
const BESIDE: f32 = 4.0;
const APART: f32 = 30.0;
/// A face over more cells is kept outside the grid
const MOST_CELLS: i32 = 1024;

#[derive(Default)]
pub(crate) struct Walls {
    faces: Vec<[Vec3; 3]>,
    cells: HashMap<(i32, i32), Vec<u32>>,
    wide: Vec<u32>,
}

fn cell_of(at: f32) -> i32 {
    (at / CELL).floor() as i32
}

impl Walls {
    pub fn new(faces: impl IntoIterator<Item = [Vec3; 3]>) -> Self {
        let mut walls = Self::default();
        for face in faces {
            walls.add(face);
        }
        walls
    }

    fn add(&mut self, face: [Vec3; 3]) {
        let [a, b, c] = face;
        let Some(normal) = (b - a).cross(c - a).try_normalize() else {
            return;
        };
        let (low, high) = (a.min(b).min(c), a.max(b).max(c));
        if normal.y.abs() >= STEEP
            || high.y - low.y < TALL
            || !(low.is_finite() && high.is_finite())
        {
            return;
        }
        let index = self.faces.len() as u32;
        self.faces.push(face);
        let (x0, x1) = (cell_of(low.x), cell_of(high.x));
        let (z0, z1) = (cell_of(low.z), cell_of(high.z));
        let cells = (x1.saturating_sub(x0) as i64 + 1) * (z1.saturating_sub(z0) as i64 + 1);
        if cells > i64::from(MOST_CELLS) {
            self.wide.push(index);
            return;
        }
        for x in x0..=x1 {
            for z in z0..=z1 {
                self.cells.entry((x, z)).or_default().push(index);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.faces.len()
    }

    /// How far from `from` on the way to `to` a wall stands
    pub fn between(&self, from: Vec3, to: Vec3) -> Option<f32> {
        let way = to - from;
        let length = way.length();
        let side = Vec3::new(-way.z, 0.0, way.x).try_normalize()? * BESIDE;
        let middle = self.first(from, way / length, length)?;
        let left = self.first(from + side, way / length, length)?;
        let right = self.first(from - side, way / length, length)?;
        let (near, far) = (middle.min(left).min(right), middle.max(left).max(right));
        (far - near <= APART).then_some(near)
    }

    fn first(&self, from: Vec3, way: Vec3, length: f32) -> Option<f32> {
        let mut nearest: Option<f32> = None;
        let mut meet = |faces: &[u32]| {
            for &face in faces {
                if let Some(at) = meets(&self.faces[face as usize], from, way)
                    && at <= nearest.unwrap_or(length)
                {
                    nearest = Some(at);
                }
            }
        };
        meet(&self.wide);
        let over = Vec2::new(way.x, way.z).length();
        // half a cell at a time, and the cells around: a corner between two looks is not missed
        let steps = (over * length / CELL * 2.0).ceil() as i32;
        let mut last = None;
        for n in 0..=steps {
            let at = from + way * (length * n as f32 / steps.max(1) as f32);
            let cell = (cell_of(at.x), cell_of(at.z));
            if last == Some(cell) {
                continue;
            }
            let corners = match last {
                Some((x, z)) if x != cell.0 && z != cell.1 => {
                    [Some((x, cell.1)), Some((cell.0, z))]
                }
                _ => [None, None],
            };
            for cell in corners.into_iter().flatten().chain([cell]) {
                if let Some(faces) = self.cells.get(&cell) {
                    meet(faces);
                }
            }
            last = Some(cell);
        }
        nearest
    }
}

/// Where the ray meets the face, from either side
fn meets(&[a, b, c]: &[Vec3; 3], from: Vec3, way: Vec3) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = way.cross(ac);
    let det = ab.dot(p);
    if det.abs() < 1e-6 {
        return None;
    }
    let to = from - a;
    let u = to.dot(p) / det;
    let q = to.cross(ab);
    let v = way.dot(q) / det;
    let at = ac.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && at >= 0.0).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upright, `tall`, across the way north at `z`, from x to x
    fn wall(x: (f32, f32), z: f32, tall: f32) -> [[Vec3; 3]; 2] {
        let at = |x: f32, y: f32| Vec3::new(x, y, z);
        [
            [at(x.0, 0.0), at(x.1, 0.0), at(x.0, -tall)],
            [at(x.1, 0.0), at(x.1, -tall), at(x.0, -tall)],
        ]
    }

    const FROM: Vec3 = Vec3::new(50.0, -9.0, 50.0);
    const TO: Vec3 = Vec3::new(50.0, -9.0, -60.0);

    #[test]
    fn a_wall_is_met_and_a_post_is_not() {
        let walls = Walls::new(wall((0.0, 100.0), 20.0, 40.0));
        assert!((walls.between(FROM, TO).unwrap() - 30.0).abs() < 1e-3);
        // it ends before the wall, looks the other way or over it
        assert_eq!(walls.between(FROM, Vec3::new(50.0, -9.0, 25.0)), None);
        assert_eq!(walls.between(FROM, Vec3::new(50.0, -9.0, 150.0)), None);
        assert_eq!(walls.between(FROM, Vec3::new(50.0, -100.0, 20.0)), None);

        let post = Walls::new(wall((49.0, 51.0), 20.0, 40.0));
        assert_eq!(post.between(FROM, TO), None);
        assert_eq!(Walls::default().between(FROM, TO), None);
        assert_eq!(walls.between(FROM, FROM), None);
    }

    #[test]
    fn floors_low_things_and_broken_faces_are_no_walls() {
        let floor = [
            Vec3::new(0.0, -20.0, 0.0),
            Vec3::new(100.0, -20.0, 0.0),
            Vec3::new(0.0, -20.0, 100.0),
        ];
        let line = [Vec3::ZERO, Vec3::NEG_Y * 50.0, Vec3::NEG_Y * 90.0];
        let nowhere = [Vec3::ZERO, Vec3::NAN, Vec3::NEG_Y * 90.0];
        let low = wall((0.0, 100.0), 20.0, 10.0);
        let walls = Walls::new(low.into_iter().chain([floor, line, nowhere]));
        assert_eq!(walls.len(), 0);
    }

    #[test]
    fn it_is_met_from_every_side_and_however_large() {
        let mut faces = wall((0.0, 100.0), 20.0, 60.0).to_vec();
        faces.extend(wall((-50_000.0, 50_000.0), 80.0, 60.0));
        let walls = Walls::new(faces);
        for degrees in (-45..=45).step_by(5) {
            let angle = (degrees as f32).to_radians();
            let way = Vec3::new(angle.sin(), 0.0, -angle.cos());
            let south = walls.between(FROM, FROM + way * 200.0);
            let north = walls.between(FROM, FROM - way * 200.0);
            for met in [south, north] {
                let met = met.unwrap_or_else(|| panic!("nothing at {degrees}"));
                // the ray beside meets a slant wall first
                assert!(met <= 30.0 / angle.cos() + 0.01 && met > 20.0, "{met}");
            }
        }
    }
}
