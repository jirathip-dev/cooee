//! A `wgpu` device plus offscreen rendering to RGBA pixels (port of `MetalCore.offscreen`).

use crate::catalog::BirdLook;
use crate::effect::Effect;
use crate::frame::BirdFrame;
use crate::render::BirdRenderer;

/// Why the GPU work failed.
#[derive(Debug, thiserror::Error)]
pub enum BirdsError {
    #[error("no GPU adapter: {0}")]
    Adapter(#[from] wgpu::RequestAdapterError),
    #[error("no GPU device: {0}")]
    Device(#[from] wgpu::RequestDeviceError),
    #[error("GPU validation failed: {0}")]
    Validation(String),
    #[error("reading back the render failed: {0}")]
    Readback(String),
    #[error("an image needs a non-zero size")]
    Empty,
}

/// One device and queue for drawing birds.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

/// Straight RGBA8 rows (premultiplied, as the shader writes them), top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The offscreen format; channel values match the reference's `bgra8Unorm`.
pub const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Gpu {
    /// A device on a fresh instance, blocking until it is ready.
    pub fn new() -> Result<Self, BirdsError> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        Self::with_instance(instance, None)
    }

    /// A device on `instance` able to present to `surface`, if given.
    pub fn with_instance(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, BirdsError> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: surface,
            apply_limit_buckets: false,
        }))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("cooee-birds"),
                ..wgpu::DeviceDescriptor::default()
            }))?;
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }

    /// Draws a bird offscreen at `width`×`height` (the reference bakes at `pixels`×`pixels`).
    pub fn bird_image(
        &self,
        renderer: &BirdRenderer,
        bird: BirdLook,
        frame: &BirdFrame,
        dark: bool,
        size: [u32; 2],
    ) -> Result<Image, BirdsError> {
        let uniforms = frame.uniforms(bird, dark, pixels(size));
        self.offscreen(renderer, size, |view| {
            renderer.draw_bird(&self.device, &self.queue, view, &uniforms);
        })
    }

    /// Draws the voice waveform offscreen.
    pub fn waveform_image(
        &self,
        renderer: &BirdRenderer,
        effect: &Effect,
        time: f32,
        size: [u32; 2],
    ) -> Result<Image, BirdsError> {
        let uniforms = effect.uniforms(pixels(size), time, 2.0);
        self.offscreen(renderer, size, |view| {
            renderer.draw_waveform(&self.device, &self.queue, view, &uniforms);
        })
    }

    fn offscreen(
        &self,
        renderer: &BirdRenderer,
        [width, height]: [u32; 2],
        draw: impl FnOnce(&wgpu::TextureView),
    ) -> Result<Image, BirdsError> {
        if width == 0 || height == 0 {
            return Err(BirdsError::Empty);
        }
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cooee-birds offscreen"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: renderer.format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        draw(&texture.create_view(&wgpu::TextureViewDescriptor::default()));
        let rgba = self.read_back(&texture, width, height)?;
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(BirdsError::Validation(error.to_string()));
        }
        Ok(Image {
            width,
            height,
            rgba,
        })
    }

    fn read_back(
        &self,
        texture: &wgpu::Texture,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, BirdsError> {
        let row = width * 4;
        let padded =
            row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cooee-birds readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| drop(tx.send(r)));
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| BirdsError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| BirdsError::Readback(e.to_string()))?
            .map_err(|e| BirdsError::Readback(e.to_string()))?;
        let mapped = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|e| BirdsError::Readback(e.to_string()))?;
        let (row, padded) = (to_usize(row), to_usize(padded));
        let rgba = mapped
            .chunks(padded)
            .flat_map(|r| &r[..row])
            .copied()
            .collect();
        drop(mapped);
        buffer.unmap();
        Ok(rgba)
    }
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[allow(clippy::cast_precision_loss)] // texture sizes are far below 2^24
fn pixels([width, height]: [u32; 2]) -> [f32; 2] {
    [width as f32, height as f32]
}
