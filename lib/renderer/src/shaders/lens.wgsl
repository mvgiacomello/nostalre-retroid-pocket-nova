// The HD-2D lens: how far out of focus a depth buffer value is. Joined in front of dof.wgsl and post_composite.wgsl;
// `post/dof.rs` has the same on the CPU.

struct Lens {
    // near plane, far plane, distance of the focus, half the height the picture shows there
    view: vec4<f32>,
    // in halves of that height, from the focus: in front sharp to, full blur from; behind the same
    band: vec4<f32>,
    // blur radius in half-size pixels (0: no blur), colour fringe, -, -
    look: vec4<f32>,
};

// Below 0 in front of the focus, above 0 behind it, 0 sharp, 1 the full blur
fn out_of_focus(depth: f32, lens: Lens) -> f32 {
    let near = lens.view.x;
    let far = lens.view.y;
    let z = near * far / (far - depth * (far - near));
    let off = (z - lens.view.z) / max(lens.view.w, 1e-3);
    if (off < 0.0) {
        return -smoothstep(lens.band.x, lens.band.y, -off);
    }
    return smoothstep(lens.band.z, lens.band.w, off);
}
