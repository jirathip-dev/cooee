#![allow(
    clippy::float_cmp,
    reason = "the reference hatch test checks these values exactly"
)]

use super::*;
use cooee_proto::BirdSpecies;

fn budgie() -> BirdLook {
    BirdLook::new(BirdSpecies::Budgie, 1)
}

fn scene(state: LaneState, species: BirdSpecies) -> StageScene {
    StageScene::new(
        &[StagedBird::new("a", BirdLook::new(species, 0), state)],
        11,
    )
}

fn frame(scene: &StageScene, time: f32, hour: f32) -> BirdFrame {
    scene
        .frame("a", time, hour)
        .unwrap_or_else(|| BirdFrame::new(BirdPose::Idle).at(f32::NAN))
}

#[test]
fn the_bird_looks_toward_a_near_point_and_perks_up_on_a_tap() {
    let mut scene = scene(LaneState::Idle, BirdSpecies::Wren);
    let rest = frame(&scene, 0.01, 12.0).gaze;
    scene.notice(Some([0.8, 0.5]), "a", 0.0);
    let looking = frame(&scene, 0.01, 12.0).gaze;
    assert!(looking[0] - rest[0] > 0.5 && looking[1] - rest[1] > 0.3);
    scene.touch(BirdTouch::Poke, "a", 2.0);
    let perked = frame(&scene, 2.4, 12.0);
    assert!(perked.mood[0] > 0.9 && perked.flutter > 0.5);
    assert!(frame(&scene, 5.0, 12.0).mood[0] < 0.1);
}

#[test]
fn the_mood_is_sleepy_at_night_perky_after_a_merge_and_neutral_when_it_needs_you() {
    let mut scene = scene(LaneState::Idle, BirdSpecies::Budgie);
    assert!(frame(&scene, 1.0, 23.5).mood[0] < -0.8);
    assert!(frame(&scene, 1.0, 14.0).mood[0].abs() < f32::EPSILON);
    scene.update(
        &[StagedBird::new(
            "a",
            BirdLook::new(BirdSpecies::Budgie, 0),
            LaneState::Merged,
        )],
        10.0,
    );
    assert!(frame(&scene, 11.0, 14.0).mood[0] > 0.9);
    assert!(frame(&scene, 10.0 + drift::PERK_SECONDS, 14.0).mood[0].abs() < f32::EPSILON);
    let mut needs = self::scene(LaneState::Needs, BirdSpecies::Budgie);
    needs.update(
        &[StagedBird::new(
            "a",
            BirdLook::new(BirdSpecies::Budgie, 0),
            LaneState::Needs,
        )],
        1.0,
    );
    assert!(frame(&needs, 2.0, 23.5).mood[0].abs() < f32::EPSILON);
}

#[test]
fn a_pose_change_cross_fades_from_the_old_pose() {
    let mut scene = scene(LaneState::Idle, BirdSpecies::Galah);
    scene.update(
        &[StagedBird::new(
            "a",
            BirdLook::new(BirdSpecies::Galah, 0),
            LaneState::Working,
        )],
        3.0,
    );
    let mid = frame(&scene, 3.1, 12.0);
    assert_eq!((mid.pose, mid.from), (BirdPose::Working, BirdPose::Idle));
    assert!(mid.weight > 0.0 && mid.weight < 1.0);
    assert!(frame(&scene, 3.3, 12.0).weight.abs() < f32::EPSILON);
}

fn hatching(start: f32) -> StageScene {
    let staged = StagedBird {
        arrival: BirdArrival::Hatching,
        ..StagedBird::new("a", budgie(), LaneState::Idle)
    };
    let mut scene = StageScene::new(std::slice::from_ref(&staged), 1);
    scene.update(&[staged], start);
    scene
}

fn hatch_frame(scene: &mut StageScene, time: f32) -> BirdFrame {
    scene.step(2.0 + time);
    frame(scene, 2.0 + time, 12.0)
}

#[test]
fn an_egg_wobbles_cracks_pops_then_the_bird_shakes_blinks_and_idles() {
    let mut scene = hatching(2.0);
    let early: Vec<_> = (0..18_u8)
        .map(|i| hatch_frame(&mut scene, f32::from(i) / 20.0))
        .collect();
    assert!(
        early
            .iter()
            .all(|f| f.hatch[0] == 1.0 && f.hatch[2] == 0.0 && f.hatch[3] == 0.0 && f.scale == 0.6)
    );
    assert!(early.iter().any(|f| f.hatch[1] > 0.1) && early.iter().any(|f| f.hatch[1] < -0.1));
    let cracks: Vec<_> = [1.05, 1.25, 1.5]
        .iter()
        .map(|t| hatch_frame(&mut scene, *t).hatch[2])
        .collect();
    assert!(
        cracks[0] > 0.15
            && cracks[0] < cracks[1]
            && cracks[1] < cracks[2]
            && (cracks[2] - 1.0).abs() < 1e-6
    );
    assert!(hatch_frame(&mut scene, 1.55).hatch[3].abs() < f32::EPSILON);
    let out = hatch_frame(&mut scene, 2.1);
    assert!(
        (out.hatch[3] - 1.0).abs() < 1e-6 && out.lift > 0.15 && out.scale > 0.95 && out.spin != 0.0
    );
    assert!(out.shell[0] > 0.0);
    assert!(hatch_frame(&mut scene, 2.38).blink > 0.5);
    let idle = hatch_frame(&mut scene, 2.6);
    assert!(idle.hatch == [0.0; 4] && idle.shell == [0.0; 2]);
    assert!((idle.scale - 1.0).abs() < f32::EPSILON && idle.lift.abs() < f32::EPSILON);
}

#[test]
fn petting_eases_in_and_out_and_a_reply_lands_with_a_hop() {
    let mut scene = scene(LaneState::Working, BirdSpecies::Kookaburra);
    scene.touch(BirdTouch::PetBegan, "a", 1.0);
    assert!(frame(&scene, 1.5, 12.0).pet > 0.99);
    scene.touch(BirdTouch::PetEnded, "a", 2.0);
    assert!(frame(&scene, 2.5, 12.0).pet.abs() < f32::EPSILON);
    let look = BirdLook::new(BirdSpecies::Kookaburra, 0);
    let pecking = StagedBird {
        pecking: true,
        ..StagedBird::new("a", look, LaneState::Working)
    };
    scene.update(std::slice::from_ref(&pecking), 3.0);
    assert!(frame(&scene, 3.5, 12.0).peck > 0.99);
    scene.update(&[StagedBird::new("a", look, LaneState::Done)], 4.0);
    assert!(
        frame(&scene, 4.2, 12.0).lift > 0.05,
        "the reply lands with a hop"
    );
}
