//! Pure-Rust `wgpu` procedural 3D SDF bird renderer and animation rig.
//!
//! Ported 1:1 from `assets/birds/shaders/` and `assets/birds/metal-ref/`.

use cooee_core::{BirdMood, BirdSpecies};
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
}
