//! Headless `wgpu` renders of every species, pose, mood, hatch beat and waveform, checked against PNG goldens.

mod support;

use cooee_birds::{
    BirdFrame, BirdLook, BirdPose, BirdRenderer, BirdStageState, BirdsError, Effect, Gpu, Hatch,
    OFFSCREEN_FORMAT, Offscreen, SHADER_SPECIES,
};
use cooee_proto::{BirdMood, BirdSpecies};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use support::{Sheet, check_golden, covered};

static SHARED_RIG: OnceLock<Result<Mutex<Rig>, String>> = OnceLock::new();

const CELL: u32 = 192;
const MOODS: [BirdMood; 6] = [
    BirdMood::Idle,
    BirdMood::Thinking,
    BirdMood::Working,
    BirdMood::Speaking,
    BirdMood::NeedsYou,
    BirdMood::Sleeping,
];
const ALL_SPECIES: [BirdSpecies; 8] = [
    BirdSpecies::Galah,
    BirdSpecies::Budgie,
    BirdSpecies::Cockatoo,
    BirdSpecies::Wren,
    BirdSpecies::Kookaburra,
    BirdSpecies::Magpie,
    BirdSpecies::Rosella,
    BirdSpecies::Lorikeet,
];

struct Rig {
    renderer: BirdRenderer,
    gpu: Gpu,
}

impl Rig {
    /// Shares one `wgpu::Instance`, device, and compiled `BirdRenderer` across the test binary:
    /// avoids 5 redundant WGSL/Metal pipeline compiles and keeps Vulkan Loader < 1.4.344 safe
    /// from concurrent `wgpu::Instance` enumeration/teardown.
    fn get() -> Result<MutexGuard<'static, Self>, String> {
        let rig = SHARED_RIG.get_or_init(|| {
            let gpu = Gpu::new().map_err(|e| e.to_string())?;
            let renderer = BirdRenderer::new(&gpu.device, OFFSCREEN_FORMAT);
            Ok(Mutex::new(Self { renderer, gpu }))
        });
        match rig {
            Ok(m) => Ok(m.lock().unwrap_or_else(PoisonError::into_inner)),
            Err(e) => Err(e.clone()),
        }
    }

    fn bird(
        &self,
        look: BirdLook,
        frame: &BirdFrame,
        dark: bool,
    ) -> Result<cooee_birds::Image, String> {
        self.gpu
            .image(
                &self.renderer,
                Offscreen::Bird {
                    bird: look,
                    frame,
                    dark,
                },
                [CELL, CELL],
            )
            .map_err(|e| e.to_string())
    }
}

fn drawn(image: &cooee_birds::Image, what: &str) -> Result<(), String> {
    let share = covered(image);
    if share < 0.08 {
        return Err(format!("{what}: only {share:.3} of the middle is drawn"));
    }
    Ok(())
}

#[test]
fn every_shader_species_renders_every_pose() -> Result<(), String> {
    let rig = Rig::get()?;
    let mut sheet = Sheet::new(CELL, 5);
    for pose in BirdPose::ALL {
        let mut row = Vec::new();
        for species in SHADER_SPECIES {
            let image = rig.bird(BirdLook::new(species, 0), &BirdFrame::new(pose), true)?;
            drawn(&image, &format!("{species:?} {pose:?}"))?;
            row.push(image);
        }
        sheet.row(row);
    }
    check_golden("poses-dark", &sheet.image())
}

#[test]
fn every_species_renders_every_mood_and_colourway() -> Result<(), String> {
    let rig = Rig::get()?;
    let mut sheet = Sheet::new(CELL, 8);
    for mood in MOODS {
        let mut row = Vec::new();
        for (species, colorway) in ALL_SPECIES.into_iter().zip((0_u8..4).cycle()) {
            let state = BirdStageState {
                mood,
                audio_level: 0.6,
                ..BirdStageState::idle(species)
            };
            let frame = state.frame().at(BirdFrame::STILL_TIME);
            let image = rig.bird(BirdLook::new(species, colorway), &frame, false)?;
            drawn(&image, &format!("{species:?} {mood:?}"))?;
            row.push(image);
        }
        sheet.row(row);
    }
    check_golden("moods-light", &sheet.image())
}

#[test]
fn an_egg_hatches_and_a_ball_opens() -> Result<(), String> {
    let rig = Rig::get()?;
    let look = BirdLook::new(BirdSpecies::Budgie, 1);
    let mut hatch = Vec::new();
    for time in [0.3, 1.1, 1.5, 1.8, 2.1, 2.45] {
        let mut frame = BirdFrame::new(BirdPose::Idle).at(time);
        Hatch::apply(time, &mut frame);
        let image = rig.bird(look, &frame, true)?;
        drawn(&image, &format!("hatch at {time}"))?;
        hatch.push(image);
    }
    let mut moves = Vec::new();
    for (ball, mono, blur) in [
        (1.0, false, 0.0),
        (0.5, false, 0.0),
        (0.0, false, 0.4),
        (0.0, true, 0.0),
    ] {
        let mut frame = BirdFrame::new(BirdPose::Idle);
        (frame.ball, frame.mono, frame.blur) = (ball, mono, blur);
        let image = rig.bird(BirdLook::new(BirdSpecies::Galah, 0), &frame, true)?;
        drawn(&image, &format!("ball {ball} mono {mono} blur {blur}"))?;
        moves.push(image);
    }
    let mut sheet = Sheet::new(CELL, 6);
    sheet.row(hatch);
    sheet.row(moves);
    check_golden("hatch-and-moves", &sheet.image())
}

#[test]
fn the_voice_waveform_renders_quiet_and_loud() -> Result<(), String> {
    let rig = Rig::get()?;
    let look = BirdLook::new(BirdSpecies::Galah, 0);
    let mut sheet = Sheet::new(256, 1);
    for (level, dark) in [(0.0, true), (0.5, true), (1.0, true), (1.0, false)] {
        let effect = Effect::waveform(look, level, dark);
        let image = rig
            .gpu
            .image(
                &rig.renderer,
                Offscreen::Waveform {
                    effect: &effect,
                    time: Effect::STILL_TIME,
                },
                [256, 64],
            )
            .map_err(|e| e.to_string())?;
        if !image.rgba.chunks(4).any(|p| p[3] > 200) {
            return Err(format!("waveform at {level} drew nothing"));
        }
        sheet.row(vec![image]);
    }
    check_golden("waveform", &sheet.image())
}

#[test]
fn a_size_past_the_gpu_limit_is_refused_not_a_crash() -> Result<(), String> {
    let rig = Rig::get()?;
    let max = rig.gpu.max_side();
    let species = SHADER_SPECIES[0];
    let (look, frame) = (
        BirdLook::new(species, 0),
        BirdStageState::idle(species).frame(),
    );
    let asked = rig.gpu.image(
        &rig.renderer,
        Offscreen::Bird {
            bird: look,
            frame: &frame,
            dark: false,
        },
        [u32::MAX, 1],
    );
    assert!(matches!(asked, Err(BirdsError::TooLarge(_, _, m)) if m == max));
    assert_eq!((rig.gpu.fit(0), rig.gpu.fit(u32::MAX)), (1, max));
    Ok(())
}
