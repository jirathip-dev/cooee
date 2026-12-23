//! Species catalog and plumage colourways (port of `BirdCatalog.swift` and `CooeeCore/Bird.swift`).

use cooee_proto::BirdSpecies;
use serde::{Deserialize, Serialize};

mod avatar;
mod paints;

#[cfg(test)]
use paints::SIDES;
use paints::{BUDGIE, COCKATOO, GALAH, KOOKABURRA, WREN};

/// One of a species' four plumage colourways.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BirdColorway {
    pub name: &'static str,
    pub body: [f32; 3],
    pub crest: [f32; 3],
    pub beak: [f32; 3],
    pub wing: [f32; 3],
    /// Resting body yaw; the four colourways face alternate sides.
    pub yaw: f32,
}

/// A persona's bird: a species and one of its four colourways.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BirdLook {
    pub species: BirdSpecies,
    colorway: u8,
}

/// The species the SDF shader can draw, in its `crestAndKind.w` order.
pub const SHADER_SPECIES: [BirdSpecies; 5] = [
    BirdSpecies::Galah,
    BirdSpecies::Cockatoo,
    BirdSpecies::Budgie,
    BirdSpecies::Wren,
    BirdSpecies::Kookaburra,
];

impl BirdLook {
    /// Colourways per species.
    pub const COLORWAYS: u8 = 4;

    /// A look with the colourway clamped to `0..COLORWAYS`.
    #[must_use]
    pub fn new(species: BirdSpecies, colorway: u8) -> Self {
        Self {
            species,
            colorway: colorway.min(Self::COLORWAYS - 1),
        }
    }

    /// The colourway index, `0..COLORWAYS`.
    #[must_use]
    pub const fn colorway(&self) -> u8 {
        self.colorway
    }

    /// The shader's species index (`crestAndKind.w`). Species without a 3D shape draw as a galah.
    #[must_use]
    pub fn kind(&self) -> u8 {
        SHADER_SPECIES
            .iter()
            .position(|s| *s == self.species)
            .and_then(|i| u8::try_from(i).ok())
            .unwrap_or(0)
    }

    /// Its paints; a species without a catalog entry falls back to Coral Pink galah, as the reference does.
    #[must_use]
    pub fn colors(&self) -> BirdColorway {
        let rows = match self.species {
            BirdSpecies::Galah => &GALAH,
            BirdSpecies::Cockatoo => &COCKATOO,
            BirdSpecies::Budgie => &BUDGIE,
            BirdSpecies::Wren => &WREN,
            BirdSpecies::Kookaburra => &KOOKABURRA,
            _ => return GALAH[0],
        };
        rows.get(usize::from(self.colorway))
            .copied()
            .unwrap_or(GALAH[0])
    }

    /// Accessibility label, e.g. `Galah, Coral Pink`.
    #[must_use]
    pub fn label(&self) -> String {
        format!("{}, {}", species_name(self.species), self.colors().name)
    }
}

/// A species' name for a person.
#[must_use]
pub const fn species_name(species: BirdSpecies) -> &'static str {
    match species {
        BirdSpecies::Galah => "Galah",
        BirdSpecies::Budgie => "Budgie",
        BirdSpecies::Cockatoo => "Cockatoo",
        BirdSpecies::Wren => "Wren",
        BirdSpecies::Kookaburra => "Kookaburra",
        BirdSpecies::Magpie => "Magpie",
        BirdSpecies::Rosella => "Rosella",
        BirdSpecies::Lorikeet => "Lorikeet",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_shader_species_has_four_named_colourways_facing_alternate_sides() {
        for species in SHADER_SPECIES {
            let names: Vec<_> = (0..4)
                .map(|c| BirdLook::new(species, c).colors().name)
                .collect();
            assert_eq!(names.len(), 4);
            assert!(names.windows(2).all(|w| w[0] != w[1]));
            let yaws: Vec<_> = (0..4)
                .map(|c| BirdLook::new(species, c).colors().yaw)
                .collect();
            assert_eq!(yaws, SIDES);
        }
    }

    #[test]
    fn kinds_follow_the_shader_order_and_unknown_species_fall_back_to_galah() {
        let kinds: Vec<_> = SHADER_SPECIES
            .iter()
            .map(|s| BirdLook::new(*s, 0).kind())
            .collect();
        assert_eq!(kinds, [0, 1, 2, 3, 4]);
        let magpie = BirdLook::new(BirdSpecies::Magpie, 2);
        assert_eq!((magpie.kind(), magpie.colors()), (0, GALAH[0]));
        assert_eq!(BirdLook::new(BirdSpecies::Wren, 9).colorway(), 3);
        assert_eq!(
            BirdLook::new(BirdSpecies::Galah, 0).label(),
            "Galah, Coral Pink"
        );
    }
}
