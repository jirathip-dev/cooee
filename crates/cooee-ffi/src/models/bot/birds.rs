use cooee_birds::{BirdLook, species_name};
use cooee_proto::{BirdSpecies, PersonaBird};

use super::CHIEF;

pub(super) const BIRDS: [BirdSpecies; 5] = [
    BirdSpecies::Galah,
    BirdSpecies::Budgie,
    BirdSpecies::Wren,
    BirdSpecies::Kookaburra,
    BirdSpecies::Cockatoo,
];

/// A bird the sheet offers, in one of its colours.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BirdChoice {
    pub bird: PersonaBird,
    /// What a pick saves.
    pub avatar: String,
    pub name: String,
    pub color: String,
    pub picked: bool,
}

/// The birds the sheet offers, and the colours of the one picked.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BirdChoices {
    pub birds: Vec<BirdChoice>,
    pub colors: Vec<BirdChoice>,
    /// Said while the bot keeps a bird or picture that is no longer offered.
    pub keeps: Option<String>,
}

pub(super) fn first(species: BirdSpecies) -> BirdLook {
    let honey_gold = species == BirdSpecies::Kookaburra;
    BirdLook::new(species, u8::from(honey_gold))
}

fn choice(look: BirdLook, picked: Option<BirdLook>) -> BirdChoice {
    BirdChoice {
        bird: PersonaBird {
            species: look.species,
            colorway: look.colorway(),
        },
        avatar: look.avatar(),
        name: species_name(look.species).to_owned(),
        color: look.colors().name.to_owned(),
        picked: picked == Some(look),
    }
}

/// The birds a bot with `avatar` can pick. Chief stays a galah.
#[uniffi::export]
#[must_use]
pub fn bird_choices(id: &str, avatar: Option<String>) -> BirdChoices {
    let bird = PersonaBird::of(avatar.as_deref(), id);
    let gone = !BIRDS.contains(&bird.species);
    let picture = id != CHIEF && avatar.is_some_and(|a| !a.starts_with("bird-"));
    let keeps = if gone {
        let name = species_name(bird.species);
        Some(format!("Keeps its {name} until you pick a bird."))
    } else {
        picture.then(|| "Keeps its own picture until you pick a bird.".to_owned())
    };
    let look = BirdLook::new(bird.species, bird.colorway);
    let picked = keeps.is_none().then_some(look);
    let offered = if id == CHIEF { &BIRDS[..1] } else { &BIRDS };
    let shown = |species: BirdSpecies| {
        let own = picked.filter(|p| p.species == species);
        choice(own.unwrap_or_else(|| first(species)), picked)
    };
    let colors = picked.map_or_else(Vec::new, |p| {
        let all = (0..BirdLook::COLORWAYS).map(|c| BirdLook::new(p.species, c));
        all.map(|look| choice(look, picked)).collect()
    });
    BirdChoices {
        birds: offered.iter().copied().map(shown).collect(),
        colors,
        keeps,
    }
}
