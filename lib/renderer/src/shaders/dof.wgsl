// Depth blur at half size: the scene with how far out of focus it is, gathered over a disc, then smoothed. Joined after
// fullscreen.wgsl and lens.wgsl.

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;
@group(0) @binding(2) var<uniform> lens: Lens;
@group(0) @binding(3) var depth: texture_depth_2d;

const TAPS: i32 = 24;
const GOLDEN_ANGLE: f32 = 2.39996323;
// Stacked additive effects run far above white: one such pixel would draw the whole disc
const CAP: f32 = 3.0;

// Four pixels into one, each by how blurred it is: a sharp character leaves no halo in the blur round it. Alpha is the
// focus, 0 to 1 with 0.5 sharp, so an 8-bit target holds it too.
@fragment
fn fs_prepare(in: VertexOutput) -> @location(0) vec4<f32> {
    let last = vec2<i32>(textureDimensions(src)) - 1;
    let corner = vec2<i32>(in.clip_position.xy) * 2;
    var color = vec3<f32>(0.0);
    var focus = 0.0;
    var total = 0.0;
    for (var i = 0; i < 4; i++) {
        let at = min(corner + vec2<i32>(i & 1, i >> 1), last);
        let off = out_of_focus(textureLoad(depth, at, 0), lens);
        let weight = abs(off) + 0.001;
        color += min(textureLoad(src, at, 0).rgb, vec3<f32>(CAP)) * weight;
        focus += off * weight;
        total += weight;
    }
    return vec4<f32>(color / total, focus / total * 0.5 + 0.5);
}

// What is behind the focus only takes light from what is as blurred as itself, so nothing sharp is smeared into it. What
// is in front spreads over everything; alpha is how much of the disc it covers.
@fragment
fn fs_gather(in: VertexOutput) -> @location(0) vec4<f32> {
    let radius = lens.look.x;
    let texel = 1.0 / vec2<f32>(textureDimensions(src));
    let middle = textureSampleLevel(src, src_sampler, in.uv, 0.0);
    let own = middle.a * 2.0 - 1.0;
    var behind = middle.rgb;
    var behind_total = 1.0;
    var front = vec3<f32>(0.0);
    var front_total = 0.0;
    for (var i = 0; i < TAPS; i++) {
        let reach = radius * sqrt((f32(i) + 0.5) / f32(TAPS));
        let angle = f32(i) * GOLDEN_ANGLE;
        let tap = textureSampleLevel(src, src_sampler, in.uv + vec2<f32>(cos(angle), sin(angle)) * reach * texel, 0.0);
        let off = tap.a * 2.0 - 1.0;
        let from_behind = saturate(min(off, max(own, 0.0)) * radius - reach + 1.0) * step(0.004, off);
        behind += tap.rgb * from_behind;
        behind_total += from_behind;
        let from_front = saturate(-off * radius - reach + 1.0) * step(0.004, -off);
        front += tap.rgb * from_front;
        front_total += from_front;
    }
    let cover = saturate(front_total / f32(TAPS));
    let color = mix(behind / behind_total, front / max(front_total, 1e-3), cover);
    return vec4<f32>(color, cover);
}

// The gaps between the taps
@fragment
fn fs_smooth(in: VertexOutput) -> @location(0) vec4<f32> {
    let texel = 0.75 / vec2<f32>(textureDimensions(src));
    return 0.25 * (textureSampleLevel(src, src_sampler, in.uv + texel, 0.0)
        + textureSampleLevel(src, src_sampler, in.uv - texel, 0.0)
        + textureSampleLevel(src, src_sampler, in.uv + vec2<f32>(texel.x, -texel.y), 0.0)
        + textureSampleLevel(src, src_sampler, in.uv + vec2<f32>(-texel.x, texel.y), 0.0));
}
