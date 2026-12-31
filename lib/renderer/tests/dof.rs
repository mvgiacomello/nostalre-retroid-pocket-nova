//! The HD-2D look: what is in focus, and on a real GPU that only the rest blurs.

use nostalre_renderer::camera::Camera;
use nostalre_renderer::post::dof::{self, Focus, LensUniform};
use nostalre_renderer::post::grade::{self, Family, GradeParams};
use nostalre_renderer::post::{self, PostChain};
use wgpu::TextureFormat;

const SIZE: u32 = 256;

fn noop() -> (wgpu::Device, wgpu::Queue) {
    wgpu::Device::noop(&wgpu::DeviceDescriptor::default())
}

/// The depth buffer value of a point `z` along the view.
fn depth_at(focus: &Focus, z: f32) -> f32 {
    focus.far * (z - focus.near) / (z * (focus.far - focus.near))
}

fn blur_of(camera: &Camera, at: glam::Vec3) -> f32 {
    let focus = Focus::on_player(camera);
    let clip = camera.view_projection() * at.extend(1.0);
    focus.out_of_focus(clip.z / clip.w)
}

fn looking_from(distance: f32) -> Camera {
    let mut camera = Camera::with_aspect(4.0 / 3.0);
    camera.distance = distance;
    camera
}

#[test]
fn shaders_validate() {
    for (name, src) in [("dof", dof::DOF_WGSL), ("composite", post::COMPOSITE_WGSL)] {
        let module = naga::front::wgsl::parse_str(src)
            .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(src)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}

#[test]
fn the_player_and_who_stands_near_are_sharp() {
    let camera = looking_from(300.0);
    assert_eq!(blur_of(&camera, camera.target), 0.0);
    // three cells of 5 toward and away from the eye
    for z in [-15.0, 15.0] {
        assert_eq!(
            blur_of(&camera, camera.target + glam::Vec3::new(0.0, 0.0, z)),
            0.0,
            "{z}"
        );
    }
}

#[test]
fn far_blurs_one_way_and_near_the_other() {
    let camera = looking_from(300.0);
    let away = |z| blur_of(&camera, camera.target + glam::Vec3::new(0.0, 0.0, z));
    assert!(away(60.0) > 0.2, "{}", away(60.0));
    assert_eq!(away(400.0), 1.0);
    assert!(away(-60.0) < -0.2, "{}", away(-60.0));
}

#[test]
fn every_zoom_looks_alike() {
    // the same place on the screen: twice as far off when the eye is
    let near = blur_of(&looking_from(200.0), glam::Vec3::new(0.0, 0.0, 30.0));
    let far = blur_of(&looking_from(400.0), glam::Vec3::new(0.0, 0.0, 60.0));
    assert!(near > 0.0 && (near - far).abs() < 0.01, "{near} {far}");
}

#[test]
fn third_person_is_sharp_as_far_as_one_fights() {
    let mut camera = Camera::with_aspect(4.0 / 3.0);
    camera.set_view(
        true,
        nostalre_renderer::camera::SavedCameraView::third_person(),
    );
    let ahead = -camera.view_matrix().row(2).truncate();
    let ahead = glam::Vec3::new(ahead.x, 0.0, ahead.z).normalize();
    assert_eq!(blur_of(&camera, camera.target), 0.0);
    assert_eq!(
        blur_of(&camera, camera.target + ahead * 50.0),
        0.0,
        "ten cells"
    );
    assert_eq!(blur_of(&camera, camera.target + ahead * 400.0), 1.0);
}

#[test]
fn no_lens_without_the_look_or_a_map() {
    let focus = Focus::on_player(&looking_from(300.0));
    assert_eq!(
        LensUniform::new(None, Some(&focus), 1080),
        LensUniform::default()
    );
    assert_eq!(
        LensUniform::new(Some(0.6), None, 1080),
        LensUniform::default()
    );
    let colours_only = LensUniform::new(Some(0.0), Some(&focus), 1080);
    assert!(!colours_only.blurs() && colours_only.fringes());
    assert!(LensUniform::new(Some(0.6), Some(&focus), 1080).blurs());
}

#[test]
fn blur_targets_only_while_wanted() {
    let (device, _) = noop();
    let mut chain = PostChain::new(
        &device,
        TextureFormat::Rgba16Float,
        TextureFormat::Bgra8Unorm,
        640,
        360,
    );
    assert!(!chain.has_blur());
    chain.set_hd2d(&device, Some(0.0));
    assert!(!chain.has_blur(), "its colours alone need none");
    chain.set_hd2d(&device, Some(0.6));
    assert!(chain.has_blur());
    chain.set_hd2d(&device, None);
    assert!(!chain.has_blur());
    assert_eq!(dof::blur_size(1281, 1), (640, 1));
}

#[test]
fn the_look_adds_to_the_maps_mood() {
    let cold = GradeParams::for_family(Family::Cold);
    let both = cold.with(&GradeParams::HD2D);
    assert!(both.temperature > cold.temperature && both.contrast > cold.contrast);
    assert_eq!(GradeParams::IDENTITY.with(&cold), cold);
    // a dim corner at night still shows something
    let dim = GradeParams::for_family(Family::Warm)
        .with(&GradeParams::HD2D)
        .scaled(0.8)
        .apply([0.12; 3]);
    assert!(dim.iter().all(|v| *v > 0.02), "{dim:?}");
    assert!(grade::HD2D_VIGNETTE > grade::VIGNETTE);
}

/// Three bands of fine stripes, side by side: near, at the focus, far. The one in focus is red, the others grey.
const BANDS: &str = "
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    var c = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(c[i], 0.0, 1.0);
}
struct Out { @location(0) color: vec4<f32>, @builtin(frag_depth) depth: f32 };
@fragment fn fs(@builtin(position) p: vec4<f32>) -> Out {
    let band = u32(p.x) * 3u / 256u;
    var depths = array<f32, 3>(NEAR, FOCUS, FAR);
    let lit = f32((u32(p.y) / 2u) % 2u);
    var color = vec3(lit * 0.8);
    if (band == 1u) { color = vec3(lit * 0.8, 0.0, 0.0); }
    return Out(vec4(color, 1.0), depths[band]);
}";

/// The bands through the whole chain, as RGB bytes. None without a GPU.
fn picture(hd2d: Option<f32>, format: TextureFormat) -> Option<Vec<[u8; 3]>> {
    let instance = wgpu::Instance::default();
    let adapter =
        nostalre_renderer::block_on(instance.request_adapter(&Default::default())).ok()?;
    let (device, queue) =
        nostalre_renderer::block_on(adapter.request_device(&Default::default())).ok()?;
    let focus = Focus::on_player(&looking_from(300.0));
    let extent = wgpu::Extent3d {
        width: SIZE,
        height: SIZE,
        depth_or_array_layers: 1,
    };
    let texture = |format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
            view_formats: &[],
        })
    };
    let depth = texture(
        TextureFormat::Depth32Float,
        wgpu::TextureUsages::TEXTURE_BINDING,
    )
    .create_view(&Default::default());
    let output = texture(TextureFormat::Rgba8Unorm, wgpu::TextureUsages::COPY_SRC);
    let mut chain = PostChain::new(&device, format, TextureFormat::Rgba8Unorm, SIZE, SIZE);
    chain.set_hd2d(&device, hd2d);

    let source = BANDS
        .replace(
            "NEAR",
            &format!(
                "{:?}",
                depth_at(&focus, focus.distance - 2.0 * focus.half_height)
            ),
        )
        .replace("FOCUS", &format!("{:?}", depth_at(&focus, focus.distance)))
        .replace(
            "FAR",
            &format!(
                "{:?}",
                depth_at(&focus, focus.distance + 2.0 * focus.half_height)
            ),
        );
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            targets: &[Some(format.into())],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Always,
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: chain.scene_view(),
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.draw(0..3, 0..1);
    }
    let view = output.create_view(&Default::default());
    chain.run(
        &device,
        &queue,
        &mut encoder,
        &view,
        &depth,
        Some(focus),
        0.0,
    );
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (SIZE * SIZE * 4) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        output.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIZE * 4),
                rows_per_image: None,
            },
        },
        extent,
    );
    queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let bytes = buffer.slice(..).get_mapped_range();
    Some(bytes.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect())
}

/// Brightest less darkest red down the middle rows of a column.
fn stripes(picture: &[[u8; 3]], x: u32) -> u8 {
    let column = (100..156).map(|y| picture[(y * SIZE + x) as usize][0]);
    column.clone().max().unwrap() - column.min().unwrap()
}

#[test]
fn only_what_is_out_of_focus_blurs() {
    // Low's 8-bit target as well as the half-float one
    for format in [TextureFormat::Rgba16Float, TextureFormat::Rgba8Unorm] {
        let Some(plain) = picture(None, format) else {
            eprintln!("skipped: no GPU");
            return;
        };
        let look = picture(Some(1.0), format).unwrap();
        let [near, focus, far] = [40, 128, 215];
        for x in [near, focus, far] {
            assert!(
                stripes(&plain, x) > 150,
                "stripes without the look, {format:?} {x}"
            );
        }
        assert!(
            stripes(&look, focus) > 150,
            "the player is sharp: {}",
            stripes(&look, focus)
        );
        for x in [near, far] {
            assert!(
                stripes(&look, x) < 40,
                "{format:?} {x}: {}",
                stripes(&look, x)
            );
        }
        // beside the player, the far ground is still grey: no red halo
        for y in 100..156 {
            let [r, g, _] = look[(y * SIZE + 174) as usize];
            assert!(r.abs_diff(g) < 25, "{format:?} halo {r} {g}");
        }
    }
}
