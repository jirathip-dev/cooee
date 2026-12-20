//! `UniFFI` exports for procedural bird audio synthesis and Core Haptics cues.

use cooee_core::BirdSpecies;
use cooee_core::voice::{self, BirdTouch, HatchBeat};

/// Touch interaction on a live 3D bird.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum BirdTouchKind {
    Poke,
    PetBegan,
    Pet { speed: f32 },
    PetEnded,
    HatchWobble,
    HatchCrack,
    HatchPop,
    HatchBlink,
}

impl From<BirdTouchKind> for BirdTouch {
    fn from(t: BirdTouchKind) -> Self {
        match t {
            BirdTouchKind::Poke => Self::Poke,
            BirdTouchKind::PetBegan => Self::PetBegan,
            BirdTouchKind::Pet { speed } => Self::Pet(speed),
            BirdTouchKind::PetEnded => Self::PetEnded,
            BirdTouchKind::HatchWobble => Self::Hatch(HatchBeat::Wobble),
            BirdTouchKind::HatchCrack => Self::Hatch(HatchBeat::Crack),
            BirdTouchKind::HatchPop => Self::Hatch(HatchBeat::Pop),
            BirdTouchKind::HatchBlink => Self::Hatch(HatchBeat::Blink),
        }
    }
}

impl From<BirdTouchKind> for cooee_birds::BirdTouch {
    fn from(t: BirdTouchKind) -> Self {
        use cooee_birds::HatchBeat as HB;
        match t {
            BirdTouchKind::Poke => Self::Poke,
            BirdTouchKind::PetBegan => Self::PetBegan,
            BirdTouchKind::Pet { speed } => Self::Pet(speed),
            BirdTouchKind::PetEnded => Self::PetEnded,
            BirdTouchKind::HatchWobble => Self::Hatch(HB::Wobble),
            BirdTouchKind::HatchCrack => Self::Hatch(HB::Crack),
            BirdTouchKind::HatchPop => Self::Hatch(HB::Pop),
            BirdTouchKind::HatchBlink => Self::Hatch(HB::Blink),
        }
    }
}

/// Synthesized mono PCM audio for a bird touch.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BirdSound {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

/// Core Haptics action corresponding to a bird touch.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum HapticCue {
    None,
    PokeAhap,
    PetStartAhap,
    PetIntensity { value: f32 },
    PetStop,
    Transient { intensity: f32, sharpness: f32 },
}

/// Synthesizes procedural bird PCM audio (chirp, trill, crack, pop) for `species`, `colorway`, and `touch`.
#[uniffi::export]
#[must_use]
pub fn synthesize_bird_sound(
    species: BirdSpecies,
    colorway: u8,
    touch: BirdTouchKind,
) -> Option<BirdSound> {
    let sound = voice::synthesize_bird_sound(species, colorway, touch.into())?;
    Some(BirdSound {
        sample_rate: sound.sample_rate,
        samples: sound.samples,
    })
}

/// Returns the Core Haptics cue for `touch`.
#[uniffi::export]
#[must_use]
pub fn bird_haptic_cue(touch: BirdTouchKind) -> HapticCue {
    match voice::bird_haptic_cue(touch.into()) {
        voice::HapticCue::None => HapticCue::None,
        voice::HapticCue::PokeAhap => HapticCue::PokeAhap,
        voice::HapticCue::PetStartAhap => HapticCue::PetStartAhap,
        voice::HapticCue::PetIntensity(value) => HapticCue::PetIntensity { value },
        voice::HapticCue::PetStop => HapticCue::PetStop,
        voice::HapticCue::Transient {
            intensity,
            sharpness,
        } => HapticCue::Transient {
            intensity,
            sharpness,
        },
    }
}
