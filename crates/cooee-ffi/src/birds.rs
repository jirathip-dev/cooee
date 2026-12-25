use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use cooee_birds::{
    BirdCue, BirdLook, BirdPortrait, BirdRenderer, BirdStageState, BirdSurface, BirdTouchState,
    Effect, Gpu, OFFSCREEN_FORMAT, PortraitMotion,
};
use cooee_proto::{BirdMood, BirdSpecies};

use crate::voice::BirdTouchKind;
use crate::{FfiError, runtime};

#[uniffi::remote(Enum)]
pub enum BirdCue {
    Rest,
    Waiting,
    Ready,
    Peck,
    Land,
    Leave,
}

#[uniffi::remote(Record)]
pub struct BirdPortrait {
    pub index: u8,
    pub scale: f32,
    pub top: f32,
    pub accent: u32,
    pub bubble: u32,
}

/// Measurements and accessible accents from the renderer's species catalog.
#[uniffi::export]
#[must_use]
pub fn bird_portrait(species: BirdSpecies, colorway: u8, dark: bool) -> BirdPortrait {
    BirdLook::new(species, colorway).portrait(dark)
}

/// One frame's bird: which bird (species and colorway), its mood, the time into the mood, the voice level and the appearance.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct StageFrame {
    pub species: BirdSpecies,
    pub colorway: u8,
    pub mood: BirdMood,
    pub elapsed_secs: f32,
    /// The voice's level, 0 to 1: the beak and the waveform follow it.
    pub audio_level: f32,
    pub dark: bool,
}

impl StageFrame {
    fn look(&self) -> BirdLook {
        BirdLook::new(self.species, self.colorway)
    }

    fn frame(&self) -> cooee_birds::BirdFrame {
        BirdStageState {
            species: self.species,
            mood: self.mood,
            elapsed_secs: self.elapsed_secs,
            audio_level: self.audio_level,
        }
        .frame()
    }
}

/// RGBA8 rows, top first, with premultiplied alpha (as the shader writes them).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BirdImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

struct Stage {
    gpu: Gpu,
    surface: BirdSurface,
    renderer: BirdRenderer,
    touch: BirdTouchState,
    motion: PortraitMotion,
}

/// The birds on a `CAMetalLayer`.
#[derive(uniffi::Object)]
pub struct BirdStage {
    stage: Mutex<Stage>,
}

#[uniffi::export]
impl BirdStage {
    /// A stage on the `CAMetalLayer` at address `layer` (`Unmanaged.passUnretained(layer).toOpaque()`), its drawable `width`×`height` pixels. The surface retains the layer; `layer` must be a live `CAMetalLayer`.
    #[uniffi::constructor]
    pub fn new(layer: u64, width: u32, height: u32) -> Result<Arc<Self>, FfiError> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let surface = layer_surface(&instance, layer)?;
        let gpu = Gpu::with_instance(instance, Some(&surface))?;
        let surface = BirdSurface::new(&gpu, surface, width, height);
        let renderer = BirdRenderer::new(&gpu.device, surface.format());
        Ok(Arc::new(Self {
            stage: Mutex::new(Stage {
                gpu,
                surface,
                renderer,
                touch: BirdTouchState::default(),
                motion: PortraitMotion::default(),
            }),
        }))
    }

    /// Follows the layer's new drawable size.
    pub fn resize(&self, width: u32, height: u32) {
        let mut s = self.lock();
        let Stage { gpu, surface, .. } = &mut *s;
        surface.resize(gpu, width, height);
    }

    /// The drawable size in pixels, `[width, height]`.
    pub fn size(&self) -> Vec<u32> {
        self.lock().surface.size().to_vec()
    }

    /// Records a poke or pet touch at `elapsed_secs` so subsequent frames animate recoil, perk, and purr.
    pub fn touch(&self, touch: BirdTouchKind, elapsed_secs: f32) {
        self.lock().touch.record(touch.into(), elapsed_secs);
    }

    /// Draws and presents the bird; `false` when the frame was skipped (occluded, outdated).
    pub fn draw(&self, frame: StageFrame) -> bool {
        self.draw_cued(frame, BirdCue::Rest)
    }

    /// A cue is stable over a sequence of display ticks, with no per-frame animation reset.
    pub fn draw_cued(&self, frame: StageFrame, cue: BirdCue) -> bool {
        let mut s = self.lock();
        let mut bird_frame = frame.frame();
        s.motion.apply(frame.look(), cue, &mut bird_frame);
        s.touch.apply(frame.elapsed_secs, &mut bird_frame);
        s.surface
            .present_bird(&s.gpu, &s.renderer, frame.look(), &bird_frame, frame.dark)
    }

    /// Draws and presents the voice waveform in the bird's colours at the display's `scale`.
    pub fn draw_waveform(&self, frame: StageFrame, scale: f32) -> bool {
        let s = self.lock();
        let effect = Effect::waveform(frame.look(), frame.audio_level, frame.dark);
        s.surface
            .present_waveform(&s.gpu, &s.renderer, &effect, frame.elapsed_secs, scale)
    }
}

impl BirdStage {
    fn lock(&self) -> MutexGuard<'_, Stage> {
        self.stage.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(target_vendor = "apple")]
#[allow(
    unsafe_code,
    reason = "wgpu's CoreAnimationLayer surface creation requires an unsafe call on Swift's CAMetalLayer pointer"
)]
fn layer_surface(
    instance: &wgpu::Instance,
    layer: u64,
) -> Result<wgpu::Surface<'static>, FfiError> {
    let ptr: *mut std::ffi::c_void =
        std::ptr::with_exposed_provenance_mut(usize::try_from(layer).unwrap_or(0));
    if ptr.is_null() {
        return Err(FfiError::Birds {
            why: "no CAMetalLayer".into(),
        });
    }
    let target = wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(ptr);
    // SAFETY: Swift provides a live CAMetalLayer. wgpu retains it for the surface lifetime.
    unsafe { instance.create_surface_unsafe(target) }
        .map_err(|e| FfiError::Birds { why: e.to_string() })
}

#[cfg(not(target_vendor = "apple"))]
fn layer_surface(_: &wgpu::Instance, _: u64) -> Result<wgpu::Surface<'static>, FfiError> {
    Err(FfiError::Birds {
        why: "a CAMetalLayer needs an Apple platform".into(),
    })
}

/// The birds drawn offscreen, no side over the `max_side` it was opened with.
#[derive(uniffi::Object)]
pub struct BirdOffscreen(Arc<Offscreen>);

struct Offscreen {
    gpu: Gpu,
    renderer: BirdRenderer,
    max_side: u32,
}

#[uniffi::export]
impl BirdOffscreen {
    /// A device for offscreen birds of at most `max_side` pixels a side (the GPU's own limit if that's lower): a widget or icon asks for what it shows, so a wrong size can't read back hundreds of megabytes.
    #[uniffi::constructor]
    pub async fn new(max_side: u32) -> Result<Arc<Self>, FfiError> {
        runtime::off_thread(move || {
            let gpu = Gpu::new()?;
            let renderer = BirdRenderer::new(&gpu.device, OFFSCREEN_FORMAT);
            let max_side = max_side.min(gpu.max_side());
            Ok(Arc::new(Self(Arc::new(Offscreen {
                gpu,
                renderer,
                max_side,
            }))))
        })
        .await
    }

    /// The largest side it draws.
    #[must_use]
    pub fn max_side(&self) -> u32 {
        self.0.max_side
    }

    /// The bird at `width`×`height`.
    pub async fn bird(
        &self,
        frame: StageFrame,
        width: u32,
        height: u32,
    ) -> Result<BirdImage, FfiError> {
        let o = Arc::clone(&self.0);
        runtime::off_thread(move || {
            if width > o.max_side || height > o.max_side {
                let max = o.max_side;
                return Err(cooee_birds::BirdsError::TooLarge(width, height, max).into());
            }
            let look = (frame.look(), frame.frame());
            let image = o.gpu.image(
                &o.renderer,
                cooee_birds::Offscreen::Bird {
                    bird: look.0,
                    frame: &look.1,
                    dark: frame.dark,
                },
                [width, height],
            )?;
            Ok(BirdImage {
                width: image.width,
                height: image.height,
                rgba: image.rgba,
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_layer_is_refused_before_the_gpu() {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        assert!(matches!(
            layer_surface(&instance, 0),
            Err(FfiError::Birds { .. })
        ));
    }
}
