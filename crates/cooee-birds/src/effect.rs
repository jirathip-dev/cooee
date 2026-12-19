//! The voice waveform effect (port of `Effect.swift`).

use crate::catalog::BirdLook;
use crate::uniforms::{EffectUniforms, Vec4};

/// Inputs for the waveform fragment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Effect {
    pub color_a: Vec4,
    pub color_b: Vec4,
    pub params: Vec4,
}

impl Effect {
    pub const FPS: u32 = 30;
    pub const STILL_TIME: f32 = 1.6;

    /// A waveform tinted by the bird's crest and body, driven by an audio `level` from 0 to 1.
    #[must_use]
    pub fn waveform(bird: BirdLook, level: f32, dark: bool) -> Self {
        let c = bird.colors();
        Self {
            color_a: [c.crest[0], c.crest[1], c.crest[2], 1.0],
            color_b: [c.body[0], c.body[1], c.body[2], 1.0],
            params: [
                0.0,
                0.0,
                level.clamp(0.0, 1.0),
                if dark { 1.0 } else { 0.0 },
            ],
        }
    }

    /// Packs the effect for a `pixels`-sized target.
    #[must_use]
    pub fn uniforms(&self, pixels: [f32; 2], time: f32, scale: f32) -> EffectUniforms {
        EffectUniforms {
            resolution: pixels,
            time,
            scale,
            color_a: self.color_a,
            color_b: self.color_b,
            params: self.params,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cooee_core::BirdSpecies;

    #[test]
    fn the_waveform_takes_the_birds_colours_and_clamps_the_level() {
        let look = BirdLook::new(BirdSpecies::Galah, 0);
        let effect = Effect::waveform(look, 3.0, true);
        assert_eq!(effect.params, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(effect.color_a[..3], look.colors().crest);
        assert_eq!(
            effect.uniforms([10.0, 20.0], 0.5, 2.0).resolution,
            [10.0, 20.0]
        );
    }
}
