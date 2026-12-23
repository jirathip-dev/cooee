//! Pure-Rust `wgpu` procedural 3D SDF bird renderer and animation rig.
//!
//! Ported 1:1 from `assets/birds/shaders/` (WGSL in [`shaders`]) and `assets/birds/metal-ref/` (the rig:
//! [`catalog`], [`pose`], [`frame`], [`curve`], [`life`], [`moves`], [`hatch`], [`scene`], [`effect`]).
//! [`render::BirdRenderer`] draws into any texture view; [`headless::Gpu`] renders offscreen to pixels and
//! [`render::BirdSurface`] presents to a caller-made surface (`CAMetalLayer`, GPUI window).

pub mod catalog;
pub mod curve;
pub mod effect;
pub mod frame;
pub mod hatch;
pub mod headless;
pub mod life;
pub mod moves;
pub mod pose;
pub mod render;
pub mod scene;
pub mod shaders;
pub mod uniforms;

pub use catalog::{BirdColorway, BirdLook, SHADER_SPECIES};
pub use effect::Effect;
pub use frame::{BirdFrame, BirdTouchState};
pub use hatch::{Hatch, HatchBeat};
pub use headless::{BirdsError, Gpu, Image, OFFSCREEN_FORMAT, Offscreen};
pub use pose::{BirdPose, LaneState};
pub use render::{BirdRenderer, BirdSurface};
pub use scene::{BirdArrival, BirdTouch, StageScene, StagedBird};

use cooee_proto::{BirdMood, BirdSpecies};
use serde::{Deserialize, Serialize};

/// Deterministic stage pose state shared across iOS/macOS (`CAMetalLayer`) and GPUI desktop.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BirdStageState {
    pub species: BirdSpecies,
    pub mood: BirdMood,
    pub elapsed_secs: f32,
    pub audio_level: f32,
}

impl BirdStageState {
    /// Creates an idle stage state for a bird species.
    #[must_use]
    pub const fn idle(species: BirdSpecies) -> Self {
        Self {
            species,
            mood: BirdMood::Idle,
            elapsed_secs: 0.0,
            audio_level: 0.0,
        }
    }

    /// The frame for this state: the mood's pose at `elapsed_secs`, sleepy when sleeping, talking with the audio.
    #[must_use]
    pub fn frame(&self) -> BirdFrame {
        let mut frame = BirdFrame::new(self.mood.into()).at(self.elapsed_secs);
        frame.mood[0] = pose::mood_drift(self.mood).unwrap_or(0.0);
        if self.mood == BirdMood::Speaking {
            frame.talk = self.audio_level.clamp(0.0, 1.0);
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_stage_starts_quiet_at_zero() {
        let state = BirdStageState::idle(BirdSpecies::Galah);
        assert_eq!(state.species, BirdSpecies::Galah);
        assert_eq!(state.mood, BirdMood::Idle);
        assert!((state.elapsed_secs - 0.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_sleeping_stage_rests_idle_and_sleepy_and_a_speaking_one_talks() {
        let mut state = BirdStageState {
            mood: BirdMood::Sleeping,
            ..BirdStageState::idle(BirdSpecies::Wren)
        };
        let frame = state.frame();
        assert_eq!((frame.pose, frame.mood[0]), (BirdPose::Idle, -1.0));
        (state.mood, state.audio_level) = (BirdMood::Speaking, 0.7);
        assert_eq!(
            (state.frame().pose, state.frame().talk),
            (BirdPose::Speaking, 0.7)
        );
    }
}
