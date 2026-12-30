// HD composite: the scene target plus bloom, through the shoulder, the colour grade and the vignette, to the
// output. The scene is the same size, so its texels are read directly; bloom is half size or smaller and filtered
// up. With HD-2D on, the lens comes first: the depth blur (half size, dof.wgsl) and the colour fringe. `post/grade.rs`
// has the other steps on the CPU. Joined after fullscreen.wgsl and lens.wgsl.

struct Params {
    // bloom intensity, curve white (0: no curve), vignette, exposure
    values: vec4<f32>,
    // temperature, tint, saturation, contrast
    balance: vec4<f32>,
    // lift rgb, gamma
    lift_gamma: vec4<f32>,
    // gain rgb, -
    gain: vec4<f32>,
};

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var bloom: texture_2d<f32>;
@group(0) @binding(2) var bloom_sampler: sampler;
@group(0) @binding(3) var<uniform> params: Params;
@group(0) @binding(4) var<uniform> lens: Lens;
@group(0) @binding(5) var blurred: texture_2d<f32>;
@group(0) @binding(6) var depth: texture_depth_2d;

const KNEE: f32 = 0.9;

fn shoulder(x: f32, white: f32) -> f32 {
    if (white <= 1.0 || x <= KNEE) {
        return min(x, 1.0);
    }
    let span = 1.0 - KNEE;
    let reach = 1.0 - exp(-(x - KNEE) / span);
    let reach_white = 1.0 - exp(-(white - KNEE) / span);
    return min(KNEE + span * reach / reach_white, 1.0);
}

fn grade(c: vec3<f32>) -> vec3<f32> {
    let temperature = params.balance.x;
    let balance = vec3<f32>(1.0 + 0.08 * temperature, 1.0 + 0.06 * params.balance.y, 1.0 - 0.08 * temperature);
    var v = c * balance;
    v = v + params.lift_gamma.rgb * (1.0 - v);
    v = pow(max(v, vec3<f32>(0.0)), vec3<f32>(1.0 / params.lift_gamma.a)) * params.gain.rgb;
    v = (v - 0.5) * params.balance.w + 0.5;
    let l = dot(v, vec3<f32>(0.2126, 0.7152, 0.0722));
    return max(vec3<f32>(l) + (v - vec3<f32>(l)) * params.balance.z, vec3<f32>(0.0));
}

// The scene here, as blurred as its depth says; what is in front of the focus also blurs over what is sharp
fn through_lens(uv: vec2<f32>) -> vec3<f32> {
    let sharp = textureSampleLevel(scene, bloom_sampler, uv, 0.0).rgb;
    if (lens.look.x <= 0.0) {
        return sharp;
    }
    let size = vec2<i32>(textureDimensions(depth));
    let at = clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - 1);
    let soft = textureSampleLevel(blurred, bloom_sampler, uv, 0.0);
    // a radius under a pixel is still sharp: past that the blurred picture alone, or both would show as a double image
    let own = saturate(abs(out_of_focus(textureLoad(depth, at, 0), lens)) * lens.look.x);
    return mix(sharp, soft.rgb, max(own, saturate(soft.a * 2.0)));
}

// Red and blue part toward the edges; the middle, where the player is, stays whole
fn scene_color(uv: vec2<f32>, pixel: vec2<i32>) -> vec3<f32> {
    if (lens.look.y <= 0.0) {
        return textureLoad(scene, pixel, 0).rgb;
    }
    let out = uv - 0.5;
    let part = out * lens.look.y * smoothstep(0.4, 1.2, length(out) * 2.0);
    let here = through_lens(uv);
    if (dot(part, part) < 1e-8) {
        return here;
    }
    return vec3<f32>(through_lens(uv + part).r, here.g, through_lens(uv - part).b);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let color = scene_color(in.uv, vec2<i32>(in.clip_position.xy));
    let glow = textureSampleLevel(bloom, bloom_sampler, in.uv, 0.0).rgb;
    // never below 0, as `tone_map` on the CPU: a negative peak would scale to white
    let lit = max((color + glow * params.values.x) * params.values.w, vec3<f32>(0.0));
    // the curve on the brightest channel: bright effects keep their hue instead of washing out to white
    let peak = max(lit.r, max(lit.g, lit.b));
    let curved = lit * (shoulder(peak, params.values.y) / max(peak, 1e-4));
    let r = length(in.uv * 2.0 - 1.0);
    let edge = 1.0 - params.values.z * smoothstep(0.5, 1.5, r);
    return vec4<f32>(clamp(grade(curved) * edge, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
