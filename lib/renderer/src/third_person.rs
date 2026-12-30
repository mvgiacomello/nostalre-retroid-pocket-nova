//! The third-person view (`camera.rs`): low behind the character, through a wider lens than the classic view's 15°,
//! which makes a low view look flat. World Y grows downwards, angles are as in `Camera`.

use glam::{Vec2, Vec3};

pub const FOV_DEG: f32 = 30.0;
/// The classic lens, which sizes made for a distance go by
pub const CLASSIC_FOV_DEG: f32 = 15.0;
/// Nearer than the classic view's: what stands beside the character is close to this eye
pub const NEAR: f32 = 3.0;
pub const CLASSIC_NEAR: f32 = 10.0;
pub const PITCH_DEG: (f32, f32) = (12.0, 50.0);
pub const DEFAULT_PITCH_DEG: f32 = 20.0;
pub const DISTANCE: (f32, f32) = (55.0, 240.0);
/// Here a sprite's pixel covers two of the Pocket Nova's 960
pub const DEFAULT_DISTANCE: f32 = 116.0;
/// The view turns around a point this far over the feet, the character's middle
pub const LOOK_HEIGHT: f32 = 9.0;

/// Seconds the view takes to follow a step to the side and one up or down
const SIDE_TIME: f32 = 0.25;
const HEIGHT_TIME: f32 = 0.2;
/// It stays at most this far beside the character: a cell and a half
const SIDE_MOST: f32 = 7.5;

/// From the look-at point to the eye, of length 1
pub(crate) fn distance_direction(yaw: f32, pitch: f32) -> Vec3 {
    let over = -ahead(yaw) * pitch.cos();
    Vec3::new(over.x, -pitch.sin(), over.y)
}

/// Where the view turned to `yaw` looks, over the ground (x, z)
fn ahead(yaw: f32) -> Vec2 {
    Vec2::new(-yaw.sin(), yaw.cos())
}

/// The target after `seconds` of following `dest`. A walk that is no multiple of 45° zigzags from cell to cell, and
/// this near the whole world would sway with it: sideways and up the view follows slowly, `along` is its step ahead
pub(crate) fn follow_target(
    target: Vec3,
    dest: Vec3,
    yaw: f32,
    seconds: f32,
    along: impl Fn(f32) -> f32,
) -> Vec3 {
    let gap = dest - target;
    let ahead = ahead(yaw);
    let side = ahead.perp();
    let left_after = |gap: f32, time: f32| gap * (-seconds / time).exp();
    let over = Vec2::new(gap.x, gap.z);
    let beside = left_after(over.dot(side), SIDE_TIME).clamp(-SIDE_MOST, SIDE_MOST);
    let behind = over.dot(ahead) - along(over.dot(ahead));
    let still = ahead * behind + side * beside;
    dest - Vec3::new(still.x, left_after(gap.y, HEIGHT_TIME), still.y)
}

/// The distance from the look-at point that puts the eye `from_feet` away from the feet, looking down by `pitch`
pub(crate) fn distance_to_feet(from_feet: f32, pitch: f32) -> f32 {
    let along = LOOK_HEIGHT * pitch.sin();
    (along * along + from_feet * from_feet - LOOK_HEIGHT * LOOK_HEIGHT)
        .max(0.0)
        .sqrt()
        - along
}
