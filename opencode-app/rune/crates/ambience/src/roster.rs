//! The companions: a blocky silhouette per pet, its colourways, and the colour each grid cell paints.
//!
//! Ported from §packages/app/src/ambience/pets/roster.ts§. The settings page and the renderer both draw
//! from here, so they cannot disagree about a pet's shape or its colours.

use crate::contract::{PetId, PetState};

/// One colourway. A grid cell is §#§ (body), §o§ (accent), §-§ (belly) or §.§ (empty).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PetSkin {
    pub id: &'static str,
    pub name: &'static str,
    pub body: &'static str,
    pub belly: &'static str,
    pub accent: &'static str,
    pub eye: &'static str,
}

/// One companion: its rows of cells, how wide it draws at scale 1, and its colourways.
#[derive(Clone, Copy, Debug)]
pub struct Pet {
    pub id: PetId,
    pub name: &'static str,
    pub grid: &'static [&'static str],
    pub width: f32,
    pub skins: &'static [PetSkin],
}

const WINTER: &[PetSkin] = &[
    PetSkin { id: "classic", name: "Classic", body: "#f4f7fb", belly: "#dbe4ef", accent: "#8fb7e8", eye: "#22303f" },
    PetSkin { id: "midnight", name: "Midnight", body: "#3a4d68", belly: "#2a3850", accent: "#7fb0ff", eye: "#e8f1ff" },
    PetSkin { id: "ember", name: "Ember", body: "#f6e0cf", belly: "#e8c4a8", accent: "#e8894a", eye: "#41251a" },
];

const NATURE: &[PetSkin] = &[
    PetSkin { id: "classic", name: "Classic", body: "#cfd8e3", belly: "#adbccd", accent: "#7c8fa6", eye: "#1c2530" },
    PetSkin { id: "forest", name: "Forest", body: "#a8c9a0", belly: "#8bb287", accent: "#4f7a52", eye: "#1d2a1d" },
    PetSkin { id: "rust", name: "Rust", body: "#d8a486", belly: "#bd8567", accent: "#8a4a2f", eye: "#2a1710" },
];

const NEON: &[PetSkin] = &[
    PetSkin { id: "classic", name: "Classic", body: "#9fb8d6", belly: "#7d97b8", accent: "#5ad1c8", eye: "#0d1a24" },
    PetSkin { id: "violet", name: "Violet", body: "#b9a5e0", belly: "#9a86c4", accent: "#e0a5d8", eye: "#1a1226" },
    PetSkin { id: "acid", name: "Acid", body: "#c8e0a0", belly: "#a8c483", accent: "#8ce05a", eye: "#16220d" },
];

const SPOOKY: &[PetSkin] = &[
    PetSkin { id: "classic", name: "Classic", body: "#eef1f7", belly: "#d3dae6", accent: "#9aa9bf", eye: "#1b2431" },
    PetSkin { id: "candle", name: "Candle", body: "#f7edd8", belly: "#e3d3b5", accent: "#e8b45a", eye: "#3a2a12" },
    PetSkin { id: "dusk", name: "Dusk", body: "#8b93b8", belly: "#6f7899", accent: "#b6a0d8", eye: "#f2f4ff" },
];

/// The roster, in the order the settings page lists it.
pub const PETS: [Pet; 10] = [
    Pet {
        id: PetId::Snowman,
        name: "Snowman",
        width: 26.0,
        skins: WINTER,
        grid: &[
            "..#####..",
            ".#######.",
            "##o###o##",
            "#########",
            ".#..#..#.",
            "##########",
            ".########.",
            ".--------.",
        ],
    },
    Pet {
        id: PetId::BlockBot,
        name: "Block bot",
        width: 26.0,
        skins: NEON,
        grid: &[
            "..#####..",
            ".o#####o.",
            ".#######.",
            ".#o###o#.",
            ".#..#..#.",
            ".#######.",
            "..o#.#o..",
            "..#####..",
        ],
    },
    Pet {
        id: PetId::PixelCat,
        name: "Pixel cat",
        width: 28.0,
        skins: NATURE,
        grid: &[
            "o.......o",
            "oo.....oo",
            "o#######o",
            ".#o###o#.",
            ".#######.",
            ".#######.",
            ".#.#.#.#.",
            "..#...#..",
        ],
    },
    Pet {
        id: PetId::SnowFox,
        name: "Snow fox",
        width: 30.0,
        skins: NATURE,
        grid: &[
            "o.......o",
            "oo.....oo",
            "o#######o",
            ".#o###o#.",
            ".#######.",
            "..#---#..",
            "..#####..",
            ".o#...#o.",
        ],
    },
    Pet {
        id: PetId::LittleGhost,
        name: "Little ghost",
        width: 26.0,
        skins: SPOOKY,
        grid: &[
            "..#####..",
            ".#######.",
            "##o###o##",
            "#########",
            "#########",
            "#########",
            "#.#.#.#.#",
            ".........",
        ],
    },
    Pet {
        id: PetId::MiniGolem,
        name: "Mini golem",
        width: 28.0,
        skins: NATURE,
        grid: &[
            ".o#####o.",
            ".#######.",
            ".##o#o##.",
            "#########",
            "##----###",
            ".#.###.#.",
            "..#...#..",
            "..#...#..",
        ],
    },
    Pet {
        id: PetId::Crab,
        name: "Crab",
        width: 28.0,
        skins: NATURE,
        grid: &[
            "o.......o",
            ".o#####o.",
            "..#o#o#..",
            ".#######.",
            "o#######o",
            ".#.###.#.",
            "..#...#..",
            ".........",
        ],
    },
    Pet {
        id: PetId::NightOwl,
        name: "Night owl",
        width: 26.0,
        skins: NATURE,
        grid: &[
            "o.......o",
            "oo#####oo",
            ".o#####o.",
            ".#o###o#.",
            ".##o#o##.",
            ".#######.",
            "..#####..",
            "..#.#.#..",
        ],
    },
    Pet {
        id: PetId::MiniDragon,
        name: "Mini dragon",
        width: 30.0,
        skins: NEON,
        grid: &[
            "o.......o",
            "oo.....oo",
            ".o#####o.",
            ".#o###o#.",
            "..#####..",
            ".o#####o.",
            ".#.###.#.",
            "..#...#..",
        ],
    },
    Pet {
        id: PetId::Slime,
        name: "Slime",
        width: 28.0,
        skins: NEON,
        grid: &[
            ".........",
            "..#####..",
            ".#######.",
            "##o###o##",
            "#########",
            "#########",
            ".#######.",
            "..#####..",
        ],
    },
];

/// The drawing for one pet.
pub fn pet(id: PetId) -> &'static Pet {
    PETS.iter().find(|pet| pet.id == id).unwrap_or(&PETS[0])
}

/// The skin with this id, or the pet's first colourway when a stored id no longer exists.
pub fn skin(id: PetId, skin_id: Option<&str>) -> &'static PetSkin {
    let pet = pet(id);
    skin_id.and_then(|wanted| pet.skins.iter().find(|candidate| candidate.id == wanted)).unwrap_or(&pet.skins[0])
}

/// The colour one grid cell paints.
pub fn cell_color(cell: char, colors: &PetSkin) -> &'static str {
    match cell {
        'o' => colors.accent,
        '-' => colors.belly,
        _ => colors.body,
    }
}

/// True for a face that reads as happy.
pub fn cheerful(state: PetState) -> bool {
    matches!(state, PetState::Celebrate | PetState::Clicked | PetState::Hop)
}

/// True for a face that reads as unhappy.
pub fn distressed(state: PetState) -> bool {
    state == PetState::Error
}

/// True for a face with closed eyes.
pub fn resting(state: PetState) -> bool {
    matches!(state, PetState::Sleep | PetState::Rest | PetState::Perch)
}

/// How many cells a row carries; every row of a pet's grid is this long.
pub fn columns(pet: &Pet) -> usize {
    pet.grid.first().map_or(1, |row| row.chars().count())
}
