// What stands between the eye and the player goes away, in an ellipse round the body with a dithered edge
// (camera.rs, CutAway). Off: strengths 0.
struct CutAway {
    // the player's feet
    feet: vec4<f32>,
    // half width, half height, strength: the black round a room (terrain.wgsl), and everything else. `rest.w`: how much
    // of CUT_NEAR counts
    black: vec4<f32>,
    rest: vec4<f32>,
};

const CUT_BODY_MIDDLE: f32 = 7.0;
// this far in front of the body: what it stands at stays
const CUT_BLACK_FROM: f32 = 1.0;
const CUT_REST_FROM: f32 = 3.0;
// a floor or a step at the feet hides nothing
const CUT_OVER_FEET: f32 = 1.5;

// what the eye all but touches: a tree's crown, a roof under it. Out in full within the first, whole from the second
const CUT_NEAR: vec2<f32> = vec2<f32>(30.0, 45.0);

// Bayer 4x4
fn cut_dither(pixel: vec2<f32>, gone: f32) -> bool {
    let p = vec2<u32>(pixel) % 4u;
    let q = p.x ^ p.y;
    let order = ((q & 1u) << 3u) | ((p.y & 1u) << 2u) | (q & 2u) | ((p.y & 2u) >> 1u);
    return (f32(order) + 0.5) / 16.0 < gone;
}

// models only: there is ground behind them, but nothing behind the ground
fn cut_near(world: vec3<f32>, pixel: vec2<f32>) -> bool {
    let away = distance(world, camera.eye_pos.xyz) / max(camera.cut.rest.w, 1e-4);
    return cut_dither(pixel, camera.cut.rest.z * (1.0 - smoothstep(CUT_NEAR.x, CUT_NEAR.y, away)));
}

fn cut_away(world: vec3<f32>, pixel: vec2<f32>, is_black: bool) -> bool {
    let cut = camera.cut;
    let window = select(cut.rest, cut.black, is_black);
    if (window.z <= 0.0) {
        return false;
    }
    let to = world - cut.feet.xyz;
    let v = camera.view;
    let right = vec3<f32>(v[0].x, v[1].x, v[2].x);
    let up = vec3<f32>(v[0].y, v[1].y, v[2].y);
    let ahead = -vec3<f32>(v[0].z, v[1].z, v[2].z);
    let in_front = -dot(to.xz, ahead.xz) / max(length(ahead.xz), 1e-4);
    if (in_front < select(CUT_REST_FROM, CUT_BLACK_FROM, is_black)) {
        return false;
    }
    let body = to + vec3<f32>(0.0, CUT_BODY_MIDDLE, 0.0);
    let seen = vec2<f32>(dot(right, body), dot(up, body));
    var gone = window.z * (1.0 - smoothstep(0.75, 1.0, length(seen / window.xy)));
    if (!is_black) {
        // only what is over the feet in the picture hides anything
        let from_eye = world - camera.eye_pos.xyz;
        let feet = cut.feet.xyz - camera.eye_pos.xyz;
        let far = dot(ahead, feet);
        let over = dot(up, from_eye) * far / max(dot(ahead, from_eye), 1e-4) - dot(up, feet);
        gone *= smoothstep(-2.0, 1.0, over) * step(CUT_OVER_FEET, -to.y);
    }
    return cut_dither(pixel, gone);
}
