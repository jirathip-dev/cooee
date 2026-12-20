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
    #[error("{0}×{1} is over the GPU's largest texture ({2} a side)")]
    TooLarge(u32, u32, u32),
    /// wgpu 31's Metal backend aborts the process on the iOS Simulator (its render-ICB probe at device open calls
    /// an API the Simulator asserts on), so the birds refuse there instead of crashing the app.
    #[error("the birds can't draw in the iOS Simulator yet (wgpu 31's Metal backend aborts there)")]
    Simulator,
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

/// What [`Gpu::image`] draws into an offscreen RGBA image.
#[derive(Debug, Clone, Copy)]
pub enum Offscreen<'a> {
    Bird {
        bird: BirdLook,
        frame: &'a BirdFrame,
        dark: bool,
    },
    Waveform {
        effect: &'a Effect,
        time: f32,
    },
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
        if cfg!(all(target_vendor = "apple", target_abi = "sim")) {
            return Err(BirdsError::Simulator);
        }
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: surface,
            apply_limit_buckets: false,
        }))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("cooee-birds"),
                required_limits: required_limits(&adapter.limits()),
                ..wgpu::DeviceDescriptor::default()
            }))?;
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }

    /// The largest texture side this device takes: a surface or image past it fails wgpu's validation, which a
    /// surface's `configure` turns into a panic.
    #[must_use]
    pub fn max_side(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// `side` within what a texture can be: at least 1, at most [`Gpu::max_side`].
    #[must_use]
    pub fn fit(&self, side: u32) -> u32 {
        side.clamp(1, self.max_side())
    }

    /// Draws a bird or voice waveform offscreen at `width`×`height`.
    pub fn image(
        &self,
        renderer: &BirdRenderer,
        what: Offscreen<'_>,
        size: [u32; 2],
    ) -> Result<Image, BirdsError> {
        match what {
            Offscreen::Bird { bird, frame, dark } => {
                let uniforms = frame.uniforms(bird, dark, pixels(size));
                self.offscreen(renderer, size, |view| {
                    renderer.draw_bird(&self.device, &self.queue, view, &uniforms);
                })
            }
            Offscreen::Waveform { effect, time } => {
                let uniforms = effect.uniforms(pixels(size), time, 2.0);
                self.offscreen(renderer, size, |view| {
                    renderer.draw_waveform(&self.device, &self.queue, view, &uniforms);
                })
            }
        }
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
        let max = self.max_side();
        if width > max || height > max {
            return Err(BirdsError::TooLarge(width, height, max));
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
            .flat_map(|r| r.get(..row).unwrap_or(r))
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

fn pixels([width, height]: [u32; 2]) -> [f32; 2] {
    [
        f32::from(u16::try_from(width).unwrap_or(u16::MAX)),
        f32::from(u16::try_from(height).unwrap_or(u16::MAX)),
    ]
}

/// WebGPU's default limits, lowered to whatever `adapter` can't reach. The shaders need far less than either (one
/// inter-stage variable), and some adapters (the iOS Simulator's: 15 inter-stage variables, not 16) fall short of
/// a default the birds never use, which would otherwise refuse the device.
fn required_limits(adapter: &wgpu::Limits) -> wgpu::Limits {
    wgpu::Limits::default().or_worse_values_from(adapter)
}

#[cfg(test)]
mod tests {
    use super::required_limits;

    #[test]
    fn an_adapter_below_a_default_limit_still_gets_a_device() {
        let simulator = wgpu::Limits {
            max_inter_stage_shader_variables: 15,
            ..wgpu::Limits::default()
        };
        let asked = required_limits(&simulator);
        assert_eq!(asked.max_inter_stage_shader_variables, 15);
        assert!(asked.check_limits(&simulator));
        assert_eq!(
            required_limits(&wgpu::Limits::default()),
            wgpu::Limits::default()
        );
    }
}
