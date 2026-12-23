//! Procedural bird audio synthesis (chirps, trills, hatch cracks & pops) and haptic cue mapping
//! (port of legacy `BirdSoundsClient+Live.swift` and `HapticsClient+Live.swift`).

use std::f32::consts::PI;

use crate::BirdSpecies;

/// Standard sample rate for synthesized bird sounds (44.1 kHz mono).
const BIRD_SAMPLE_RATE: u16 = 44_100;

/// Beats of a bird hatching from an egg.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HatchBeat {
    Wobble,
    Crack,
    Pop,
    Blink,
}

/// Touch interaction on a live 3D bird.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BirdTouch {
    Poke,
    PetBegan,
    Pet(f32),
    PetEnded,
    Hatch(HatchBeat),
}

/// Synthesized mono PCM audio buffer for a bird touch.
#[derive(Debug, Clone, PartialEq)]
pub struct BirdSound {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

/// Haptic action for Core Haptics (`pet.ahap`, `poke.ahap`, dynamic pet intensity, or hatch tap).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HapticCue {
    None,
    PokeAhap,
    PetStartAhap,
    PetIntensity(f32),
    PetStop,
    Transient { intensity: f32, sharpness: f32 },
}

/// Synthesizes the bird's own chirp on poke, warm trill on pet start, or hatch sound effects.
#[must_use]
pub fn synthesize_bird_sound(
    species: BirdSpecies,
    colorway: u8,
    touch: BirdTouch,
) -> Option<BirdSound> {
    let base = base_pitch(species) * (1.0 + 0.05 * f32::from(colorway));
    let (count, kind): (usize, SoundKind) = match touch {
        BirdTouch::Poke | BirdTouch::Hatch(HatchBeat::Blink) => (8_820, SoundKind::Chirp),
        BirdTouch::PetBegan => (14_112, SoundKind::Trill),
        BirdTouch::Hatch(HatchBeat::Crack) => (2_646, SoundKind::Crack),
        BirdTouch::Hatch(HatchBeat::Pop) => (3_969, SoundKind::Pop),
        BirdTouch::Pet(_) | BirdTouch::PetEnded | BirdTouch::Hatch(HatchBeat::Wobble) => {
            return None;
        }
    };
    let rate = f32::from(BIRD_SAMPLE_RATE);
    let mut phase = 0.0_f32;
    let mut samples = Vec::with_capacity(count);
    for i in 0..count {
        let t = f32::from(u16::try_from(i).unwrap_or(u16::MAX)) / rate;
        let (pitch, level) = sample_envelope(kind, t, base);
        phase += 2.0 * PI * pitch / rate;
        samples.push(level * phase.sin());
    }
    Some(BirdSound {
        sample_rate: u32::from(BIRD_SAMPLE_RATE),
        samples,
    })
}

/// Maps a bird touch to its Core Haptics cue (matching `assets/haptics/{pet,poke}.ahap` & hatch beats).
#[must_use]
pub fn bird_haptic_cue(touch: BirdTouch) -> HapticCue {
    match touch {
        BirdTouch::Poke => HapticCue::PokeAhap,
        BirdTouch::PetBegan => HapticCue::PetStartAhap,
        BirdTouch::Pet(speed) => HapticCue::PetIntensity(0.5 + speed.clamp(0.0, 1.0) * 0.5),
        BirdTouch::PetEnded => HapticCue::PetStop,
        BirdTouch::Hatch(HatchBeat::Wobble | HatchBeat::Crack) => HapticCue::Transient {
            intensity: 0.4,
            sharpness: 0.6,
        },
        BirdTouch::Hatch(HatchBeat::Pop) => HapticCue::Transient {
            intensity: 1.0,
            sharpness: 0.3,
        },
        BirdTouch::Hatch(HatchBeat::Blink) => HapticCue::None,
    }
}

#[derive(Clone, Copy)]
enum SoundKind {
    Chirp,
    Trill,
    Crack,
    Pop,
}

const fn base_pitch(species: BirdSpecies) -> f32 {
    match species {
        BirdSpecies::Galah => 2_600.0,
        BirdSpecies::Cockatoo => 1_900.0,
        BirdSpecies::Budgie => 3_400.0,
        BirdSpecies::Wren => 4_200.0,
        BirdSpecies::Kookaburra => 1_500.0,
        BirdSpecies::Magpie => 2_200.0,
        BirdSpecies::Rosella => 2_900.0,
        BirdSpecies::Lorikeet => 3_700.0,
    }
}

fn sample_envelope(kind: SoundKind, time: f32, pitch: f32) -> (f32, f32) {
    match kind {
        SoundKind::Chirp => {
            let along = (time - if time < 0.11 { 0.0 } else { 0.11 }) / 0.07;
            if along >= 1.0 {
                (pitch, 0.0)
            } else {
                let env = (PI * along).sin();
                (pitch * (1.0 + 0.35 * along), 0.3 * env * env)
            }
        }
        SoundKind::Trill => (
            pitch * 0.9 * (1.0 + 0.12 * (2.0 * PI * 28.0 * time).sin()),
            0.18 * (PI * time / 0.32).sin(),
        ),
        SoundKind::Crack => {
            let grain = (time * 91_733.0).sin() * (time * 57_041.0).sin();
            (2_000.0 + 3_000.0 * grain, 0.22 * (-time * 90.0).exp())
        }
        SoundKind::Pop => (
            900.0 * (-time * 18.0).exp() + 220.0,
            0.35 * (-time * 40.0).exp() * (time / 0.004).min(1.0),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poke_trill_and_hatch_synthesize_bounded_pcm_and_pet_move_is_silent() {
        let chirp = synthesize_bird_sound(BirdSpecies::Galah, 1, BirdTouch::Poke).unwrap();
        assert_eq!(chirp.sample_rate, u32::from(BIRD_SAMPLE_RATE));
        assert_eq!(chirp.samples.len(), 8_820);
        let peak = chirp
            .samples
            .iter()
            .map(|s| s.abs())
            .fold(0.0_f32, f32::max);
        assert!(peak > 0.2 && peak <= 0.35, "{peak}");
        assert!(chirp.samples.iter().all(|s| s.is_finite()));

        let trill = synthesize_bird_sound(BirdSpecies::Wren, 2, BirdTouch::PetBegan).unwrap();
        assert_eq!(trill.samples.len(), 14_112);
        assert!(synthesize_bird_sound(BirdSpecies::Budgie, 0, BirdTouch::Pet(0.5)).is_none());
        assert!(synthesize_bird_sound(BirdSpecies::Budgie, 0, BirdTouch::PetEnded).is_none());
        assert!(
            synthesize_bird_sound(BirdSpecies::Budgie, 0, BirdTouch::Hatch(HatchBeat::Wobble))
                .is_none()
        );
        assert!(
            synthesize_bird_sound(BirdSpecies::Budgie, 0, BirdTouch::Hatch(HatchBeat::Pop))
                .is_some()
        );
    }

    #[test]
    fn haptic_cues_map_poke_pet_and_hatch_beats() {
        assert_eq!(bird_haptic_cue(BirdTouch::Poke), HapticCue::PokeAhap);
        assert_eq!(
            bird_haptic_cue(BirdTouch::PetBegan),
            HapticCue::PetStartAhap
        );
        assert_eq!(
            bird_haptic_cue(BirdTouch::Pet(0.5)),
            HapticCue::PetIntensity(0.75)
        );
        assert_eq!(bird_haptic_cue(BirdTouch::PetEnded), HapticCue::PetStop);
        assert_eq!(
            bird_haptic_cue(BirdTouch::Hatch(HatchBeat::Pop)),
            HapticCue::Transient {
                intensity: 1.0,
                sharpness: 0.3
            }
        );
        assert_eq!(
            bird_haptic_cue(BirdTouch::Hatch(HatchBeat::Blink)),
            HapticCue::None
        );
    }
}
