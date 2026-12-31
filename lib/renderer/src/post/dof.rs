//! The HD-2D look (`custom.hd.hd2d`): the world as a miniature. The player's distance is sharp, what is nearer or
//! farther blurs, and colours part a little toward the picture's edges. The blur runs at half size and never reaches
//! the UI, which is drawn over the finished picture.

use super::bloom::{fullscreen_pipeline, linear_sampler};
use crate::camera::Camera;

/// The blur's passes, the shared full-screen vertex stage and the lens in front.
pub const DOF_WGSL: &str = concat!(
    include_str!("../shaders/fullscreen.wgsl"),
    include_str!("../shaders/lens.wgsl"),
    include_str!("../shaders/dof.wgsl")
);

/// The full blur's radius, as a share of the picture's height
const RADIUS: f32 = 0.022;
/// How far red and blue part at the picture's edge, as a share of the way there from the middle
const FRINGE: f32 = 0.0035;
/// From the focus, in halves of the height the picture shows there: in front sharp to, full blur from; behind the same.
/// So every zoom looks alike. The classic view sees the ground at the top of the screen about 1 behind.
const CLASSIC_BAND: [f32; 4] = [0.4, 1.4, 0.35, 1.15];
/// Low behind the character the ground runs to the horizon: sharp as far as one fights
const THIRD_PERSON_BAND: [f32; 4] = [1.5, 3.5, 2.0, 9.0];

/// What the lens is focused on this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Focus {
    pub near: f32,
    pub far: f32,
    /// The player's distance along the view
    pub distance: f32,
    /// Half the height the picture shows at that distance
    pub half_height: f32,
    pub band: [f32; 4],
}

impl Focus {
    pub fn on_player(camera: &Camera) -> Self {
        // the feet on screen, which `target` eases after the player's, or the focus would jump ahead of the picture
        let distance = (-camera.view_matrix().transform_point3(camera.target).z).max(camera.near);
        Self {
            near: camera.near,
            far: camera.far,
            distance,
            half_height: distance * (camera.fov_y * 0.5).tan(),
            band: if camera.third_person {
                THIRD_PERSON_BAND
            } else {
                CLASSIC_BAND
            },
        }
    }

    /// `lens.wgsl`'s `out_of_focus`: below 0 in front, above 0 behind, 0 sharp, 1 the full blur.
    pub fn out_of_focus(&self, depth: f32) -> f32 {
        let z = self.near * self.far / (self.far - depth * (self.far - self.near));
        let off = (z - self.distance) / self.half_height.max(1e-3);
        let ramp = |from: f32, to: f32, x: f32| {
            let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let [near_sharp, near_full, far_sharp, far_full] = self.band;
        if off < 0.0 {
            -ramp(near_sharp, near_full, -off)
        } else {
            ramp(far_sharp, far_full, off)
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LensUniform {
    view: [f32; 4],
    band: [f32; 4],
    look: [f32; 4],
}

impl LensUniform {
    /// The lens for a picture `height` pixels high. No `focus` (no map on screen) or no HD-2D (`blur` none): all 0,
    /// and the composite leaves the picture alone.
    pub fn new(blur: Option<f32>, focus: Option<&Focus>, height: u32) -> Self {
        let (Some(blur), Some(focus)) = (blur, focus) else {
            return Self::default();
        };
        Self {
            view: [focus.near, focus.far, focus.distance, focus.half_height],
            band: focus.band,
            look: [blur * RADIUS * height as f32 * 0.5, FRINGE, 0.0, 0.0],
        }
    }

    pub fn blurs(&self) -> bool {
        self.look[0] > 0.0
    }

    pub fn fringes(&self) -> bool {
        self.look[1] > 0.0
    }
}

/// Half the scene's size, never below 1.
pub fn blur_size(width: u32, height: u32) -> (u32, u32) {
    ((width / 2).max(1), (height / 2).max(1))
}

/// The blur's pipelines and its two half-size targets; made when HD-2D is first on.
pub(super) struct Dof {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    prepare: wgpu::RenderPipeline,
    gather: wgpu::RenderPipeline,
    smooth: wgpu::RenderPipeline,
    format: wgpu::TextureFormat,
    targets: [wgpu::TextureView; 2],
}

impl Dof {
    pub(super) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        scene_size: (u32, u32),
    ) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("dof"),
            entries: &[
                entry(
                    0,
                    texture(wgpu::TextureSampleType::Float { filterable: true }),
                ),
                entry(
                    1,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(
                    2,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(3, texture(wgpu::TextureSampleType::Depth)),
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("dof"),
            source: wgpu::ShaderSource::Wgsl(DOF_WGSL.into()),
        });
        let pipeline =
            |entry_point| fullscreen_pipeline(device, &layout, &shader, entry_point, format, None);
        Self {
            prepare: pipeline("fs_prepare"),
            gather: pipeline("fs_gather"),
            smooth: pipeline("fs_smooth"),
            sampler: linear_sampler(device),
            targets: Self::targets(device, format, scene_size),
            layout,
            format,
        }
    }

    fn targets(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        scene_size: (u32, u32),
    ) -> [wgpu::TextureView; 2] {
        let (width, height) = blur_size(scene_size.0, scene_size.1);
        ["dof_a", "dof_b"].map(|label| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        })
    }

    pub(super) fn resize(&mut self, device: &wgpu::Device, scene_size: (u32, u32)) {
        self.targets = Self::targets(device, self.format, scene_size);
    }

    /// The finished blur; alpha: how much of it lies in front of the focus.
    pub(super) fn output(&self) -> &wgpu::TextureView {
        &self.targets[0]
    }

    pub(super) fn run(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        scene: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        lens: &wgpu::Buffer,
    ) {
        let [a, b] = &self.targets;
        for (pipeline, source, target) in [
            (&self.prepare, scene, a),
            (&self.gather, a, b),
            (&self.smooth, b, a),
        ] {
            // made every frame, as HD water's: the depth view is replaced on resize and when the surface comes back
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("dof"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(source),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: lens.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(depth),
                    },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("dof"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // every pixel is written
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
