//! Presenting to a caller-made surface (port of `MetalSurface.swift`'s drawable handling).

use super::BirdRenderer;
use crate::catalog::BirdLook;
use crate::effect::Effect;
use crate::frame::BirdFrame;
use crate::headless::Gpu;

/// A configured [`wgpu::Surface`] (`CAMetalLayer`, a GPUI window) the stage presents to.
pub struct BirdSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl BirdSurface {
    /// Configures `surface` at `width`×`height` (each fitted to 1 through the GPU's largest texture side) with a non-sRGB format and premultiplied alpha where available.
    #[must_use]
    pub fn new(gpu: &Gpu, surface: wgpu::Surface<'static>, width: u32, height: u32) -> Self {
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
        ]
        .into_iter()
        .find(|f| caps.formats.contains(f))
        .or_else(|| caps.formats.first().copied())
        .unwrap_or(wgpu::TextureFormat::Bgra8Unorm);
        let alpha_mode = [
            wgpu::CompositeAlphaMode::PreMultiplied,
            wgpu::CompositeAlphaMode::PostMultiplied,
        ]
        .into_iter()
        .find(|m| caps.alpha_modes.contains(m))
        .unwrap_or(wgpu::CompositeAlphaMode::Auto);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: gpu.fit(width),
            height: gpu.fit(height),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&gpu.device, &config);
        Self { surface, config }
    }

    /// The format to build the [`BirdRenderer`] with.
    #[must_use]
    pub const fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    /// Reconfigures for a new drawable size, fitted as in [`BirdSurface::new`].
    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        (self.config.width, self.config.height) = (gpu.fit(width), gpu.fit(height));
        self.surface.configure(&gpu.device, &self.config);
    }

    /// The drawable size in pixels.
    #[must_use]
    pub const fn size(&self) -> [u32; 2] {
        [self.config.width, self.config.height]
    }

    /// Draws and presents a bird. Returns `false` when the frame was skipped (occluded, timed out, outdated).
    pub fn present_bird(
        &self,
        gpu: &Gpu,
        renderer: &BirdRenderer,
        bird: BirdLook,
        frame: &BirdFrame,
        dark: bool,
    ) -> bool {
        let u = frame.uniforms(bird, dark, self.pixels());
        self.present(gpu, |view| {
            renderer.draw_bird(&gpu.device, &gpu.queue, view, &u);
        })
    }

    /// Draws and presents the voice waveform.
    pub fn present_waveform(
        &self,
        gpu: &Gpu,
        renderer: &BirdRenderer,
        effect: &Effect,
        time: f32,
        scale: f32,
    ) -> bool {
        let u = effect.uniforms(self.pixels(), time, scale);
        self.present(gpu, |view| {
            renderer.draw_waveform(&gpu.device, &gpu.queue, view, &u);
        })
    }

    fn pixels(&self) -> [f32; 2] {
        [
            f32::from(u16::try_from(self.config.width).unwrap_or(u16::MAX)),
            f32::from(u16::try_from(self.config.height).unwrap_or(u16::MAX)),
        ]
    }

    fn present(&self, gpu: &Gpu, draw: impl FnOnce(&wgpu::TextureView)) -> bool {
        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&gpu.device, &self.config);
                return false;
            }
            _ => return false,
        };
        draw(
            &texture
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default()),
        );
        gpu.queue.present(texture);
        true
    }
}
