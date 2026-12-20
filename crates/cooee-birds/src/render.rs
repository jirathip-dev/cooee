//! `wgpu` pipelines for the bird and waveform fragments (port of `MetalCore` + `MetalCore+Make.swift`).
//!
//! [`BirdRenderer`] draws into any [`wgpu::TextureView`]: an offscreen texture (see [`crate::headless`]) or a
//! surface texture from a caller-made [`wgpu::Surface`] (`CAMetalLayer` via `cooee-ffi`, a GPUI window handle).

mod surface;

pub use surface::BirdSurface;

use crate::shaders::{BIRD_FRAGMENT, BIRDS_WGSL, VERTEX_ENTRY, WAVEFORM_FRAGMENT, WAVEFORM_WGSL};
use crate::uniforms::{BirdUniforms, EffectUniforms};

struct Pass {
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Pass {
    fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        source: &str,
        fragment: &str,
        size: usize,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(fragment),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = uniform_layout(device, fragment);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(fragment),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fragment),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(VERTEX_ENTRY),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fragment),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(fragment),
            size: u64::try_from(size).unwrap_or(u64::MAX),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(fragment),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Self {
            pipeline,
            buffer,
            bind_group,
        }
    }

    fn draw(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        bytes: &[u8],
    ) {
        queue.write_buffer(&self.buffer, 0, bytes);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("cooee-birds"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cooee-birds"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}

fn uniform_layout(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

/// The bird and waveform pipelines for one target format.
///
/// Output is premultiplied alpha on a transparent clear, in display-encoded (non-sRGB) values, so pick a
/// `*Unorm` format such as `Bgra8Unorm` (the reference) or `Rgba8Unorm`.
pub struct BirdRenderer {
    format: wgpu::TextureFormat,
    bird: Pass,
    waveform: Pass,
}

impl BirdRenderer {
    /// Builds both pipelines for `format`.
    #[must_use]
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self {
            format,
            bird: Pass::new(
                device,
                format,
                BIRDS_WGSL,
                BIRD_FRAGMENT,
                BirdUniforms::SIZE,
            ),
            waveform: Pass::new(
                device,
                format,
                WAVEFORM_WGSL,
                WAVEFORM_FRAGMENT,
                EffectUniforms::SIZE,
            ),
        }
    }

    /// The target format the pipelines were built for.
    #[must_use]
    pub const fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Clears `target` and draws a bird into it, submitting the work.
    pub(crate) fn draw_bird(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        u: &BirdUniforms,
    ) {
        self.bird.draw(device, queue, target, &u.to_bytes());
    }

    /// Clears `target` and draws the voice waveform into it, submitting the work.
    pub fn draw_waveform(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        u: &EffectUniforms,
    ) {
        self.waveform.draw(device, queue, target, &u.to_bytes());
    }
}
