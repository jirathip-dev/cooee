//! The seeded ambient planner (`Ambient` in `BirdLife.swift`).

use super::{ActKind, BirdAct, BirdMove, Personality, Seeded};
use crate::frame::BirdFrame;

/// Seconds planned per seed window.
pub const WINDOW: f32 = 60.0;

/// Plans and applies a bird's ambient life.
pub struct Ambient;

impl Ambient {
    /// Every act in `0..seconds` for a seed, sorted by start.
    #[must_use]
    pub fn plan(kind: &Personality, seed: u64, seconds: f32, drift: f32) -> Vec<BirdAct> {
        let (sleepy, perky) = ((-drift).max(0.0), drift.max(0.0));
        let mut rng = Seeded::new(seed);
        let pace = kind.pace * (1.0 - 0.45 * sleepy);
        let mut acts = blinks(kind, &mut rng, seconds, sleepy, pace);
        let mut time = rng.pick(kind.gap) * 0.4;
        while time < seconds {
            let chosen = choose(kind, &mut rng, sleepy, perky);
            let act = stage(chosen, kind, &mut rng, time, pace);
            acts.push(act);
            time = act.start
                + act.length
                + rng.pick(kind.gap) * (1.0 + 1.2 * sleepy) * (1.0 - 0.35 * perky);
        }
        acts.sort_by(|a, b| a.start.total_cmp(&b.start));
        acts
    }

    /// Acts from this window and the previous one, so acts that span a boundary finish.
    #[must_use]
    pub fn around(time: f32, kind: &Personality, seed: u64, drift: f32) -> Vec<BirdAct> {
        let index = window_index(time);
        let tinted = (drift * 4.0).round() / 4.0;
        [index.checked_sub(1), Some(index)]
            .into_iter()
            .flatten()
            .flat_map(|part| {
                let part_seed = seed.wrapping_add(part.wrapping_mul(0x2545_F491_4F6C_DD1D));
                let offset = window_start(part);
                Self::plan(kind, part_seed, WINDOW, tinted)
                    .into_iter()
                    .map(move |mut act| {
                        act.start += offset;
                        act
                    })
            })
            .collect()
    }

    /// Applies every act live at `time`.
    pub fn apply(acts: &[BirdAct], time: f32, frame: &mut BirdFrame) {
        for act in acts.iter().filter(|a| time >= a.start && time < a.ends()) {
            act.apply(time - act.start, frame);
        }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::as_conversions,
    reason = "floor of non-negative animation time fits in u64"
)]
fn window_index(time: f32) -> u64 {
    (time / WINDOW).floor().max(0.0) as u64
}

#[allow(
    clippy::cast_precision_loss,
    clippy::as_conversions,
    reason = "window counts stay far below 2^24"
)]
fn window_start(index: u64) -> f32 {
    index as f32 * WINDOW
}

fn blinks(
    kind: &Personality,
    rng: &mut Seeded,
    seconds: f32,
    sleepy: f32,
    pace: f32,
) -> Vec<BirdAct> {
    let mut acts = Vec::new();
    let mut time = rng.pick((0.5, 2.0));
    while time < seconds {
        let double = rng.unit() < 0.28 * (1.0 - 0.6 * sleepy);
        let length = 0.18 * (1.0 + 1.6 * sleepy) / pace.min(1.2);
        let kind_of = if double {
            ActKind::DoubleBlink
        } else {
            ActKind::Blink
        };
        acts.push(BirdAct {
            kind: kind_of,
            start: time,
            length,
            target: [0.0; 2],
        });
        time += rng.pick(kind.blink_gap) * (1.0 + 0.8 * sleepy);
    }
    acts
}

fn choose(kind: &Personality, rng: &mut Seeded, sleepy: f32, perky: f32) -> BirdMove {
    let curious =
        |m: BirdMove| matches!(m, BirdMove::Glance | BirdMove::HeadTurn | BirdMove::Flutter);
    let tinted: Vec<(BirdMove, f32)> = kind
        .weights
        .iter()
        .map(|&(m, w)| {
            let calm = if m == BirdMove::WeightShift {
                1.0
            } else {
                1.0 - 0.7 * sleepy
            };
            (m, w * calm * if curious(m) { 1.0 + perky } else { 1.0 })
        })
        .collect();
    let mut roll = rng.unit() * tinted.iter().map(|(_, w)| w).sum::<f32>();
    for &(m, w) in &tinted {
        roll -= w;
        if roll <= 0.0 {
            return m;
        }
    }
    tinted.last().map_or(BirdMove::Glance, |(m, _)| *m)
}

fn stage(chosen: BirdMove, kind: &Personality, rng: &mut Seeded, time: f32, pace: f32) -> BirdAct {
    let reach = kind.reach;
    let act = |length: f32, target: [f32; 2]| BirdAct {
        kind: ActKind::Move(chosen),
        start: time,
        length,
        target,
    };
    match chosen {
        BirdMove::Glance => {
            let target = [rng.side() * rng.pick((0.6, 1.1)), rng.pick((-0.3, 0.6))];
            act(rng.pick((0.9, 1.8)) / pace, target)
        }
        BirdMove::HeadTurn => {
            let target = [
                rng.side() * rng.pick((0.5, 0.9)) * reach,
                rng.pick((-0.15, 0.25)),
            ];
            act(rng.pick((2.4, 4.2)) / pace, target)
        }
        BirdMove::WeightShift => {
            let length = rng.pick((1.8, 3.6)) / pace;
            act(length, [rng.side() * 0.07 * reach, 0.0])
        }
        BirdMove::Flutter => act(0.9, [0.0; 2]),
        BirdMove::Hop => act(0.35 / pace.min(1.3), [0.05 * reach, rng.coin(0.4)]),
        BirdMove::Laugh => act(rng.pick((1.2, 1.8)), [0.0; 2]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cooee_proto::BirdSpecies;

    fn ten_minutes(species: BirdSpecies, seed: u64) -> Vec<BirdAct> {
        let kind = Personality::of(species);
        (0..10_u16)
            .flat_map(|w| {
                let start = f32::from(w) * WINDOW;
                Ambient::around(start, &kind, seed, 0.0)
                    .into_iter()
                    .filter(move |a| a.start >= start)
            })
            .collect()
    }

    fn moves(species: BirdSpecies) -> usize {
        (1..=8)
            .map(|s| {
                ten_minutes(species, s)
                    .iter()
                    .filter(|a| matches!(a.kind, ActKind::Move(_)))
                    .count()
            })
            .sum()
    }

    #[test]
    fn ten_minutes_of_ambient_life_have_no_fixed_period_and_blink_once_or_twice() {
        let acts = ten_minutes(BirdSpecies::Budgie, 7);
        assert_eq!(acts, ten_minutes(BirdSpecies::Budgie, 7));
        assert_ne!(acts, ten_minutes(BirdSpecies::Budgie, 8));
        assert!(
            acts.iter().any(|a| a.kind == ActKind::Blink)
                && acts.iter().any(|a| a.kind == ActKind::DoubleBlink)
        );
        let mut starts: Vec<f32> = acts.iter().map(|a| a.start).collect();
        starts.sort_by(f32::total_cmp);
        assert!(starts.last().copied().unwrap_or(0.0) > 590.0);
        let gaps: Vec<f32> = starts.windows(2).map(|w| w[1] - w[0]).collect();
        let periodic = (1..=gaps.len() / 2)
            .filter(|&p| {
                gaps.iter()
                    .zip(gaps.iter().skip(p))
                    .all(|(a, b)| (a - b).abs() < 0.001)
            })
            .count();
        assert_eq!(periodic, 0);
    }

    #[test]
    fn the_wren_is_stiller_and_the_cockatoo_jumpier_than_the_default() {
        let (wren, budgie, cockatoo) = (
            moves(BirdSpecies::Wren),
            moves(BirdSpecies::Budgie),
            moves(BirdSpecies::Cockatoo),
        );
        assert!(
            wren < budgie && budgie < cockatoo,
            "{wren} {budgie} {cockatoo}"
        );
        assert_eq!(
            Personality::of(BirdSpecies::Budgie),
            Personality::standard()
        );
        let laughs = |s| {
            ten_minutes(s, 7)
                .iter()
                .any(|a| a.kind == ActKind::Move(BirdMove::Laugh))
        };
        assert!(laughs(BirdSpecies::Kookaburra) && !laughs(BirdSpecies::Budgie));
    }
}
