#![forbid(unsafe_code)]
//! The pixel drawing: one compound shape per companion, the face stamped on top.
//!
//! Ported from the `svg` + `.ambience-pet-face` pair in §packages/app/src/ambience/pets/pets.tsx§. The grid
//! carries the shape, the skin carries the colours, the expression carries the face — which is what lets one
//! drawing serve every state. Everything here is in grid units; the caller sizes the element.

use opencode_ambience::contract::PetState;
use opencode_ambience::roster::{Pet, PetSkin, cheerful, columns, distressed, resting};
use rune::{Color, Shape};

fn color(value: &str) -> Color {
    rune::color::hex(value).unwrap_or(Color::WHITE)
}

/// The eyes sit this far up the drawing, as a fraction of its height.
const FACE_Y: f32 = 0.42;

/// Half the gap between the eyes, in grid cells.
const EYE_GAP: f32 = 0.8;

/// One companion, drawn for its current pose, in grid units.
pub fn glyph(pet: &Pet, skin: &PetSkin, mode: PetState) -> Shape {
    let cols = columns(pet) as f32;
    let rows = pet.grid.len() as f32;
    let body = color(skin.body);
    let belly = color(skin.belly);
    let accent = color(skin.accent);
    let mut shape = Shape::new();
    for (y, line) in pet.grid.iter().enumerate() {
        for (x, symbol) in line.chars().enumerate() {
            let fill = match symbol {
                '.' => continue,
                'o' => accent,
                '-' => belly,
                _ => body,
            };
            shape = shape.rect([x as f32, y as f32, 1.0, 1.0], fill);
        }
    }
    let cx = cols / 2.0;
    let cy = rows * FACE_Y;
    let eye = color(skin.eye);
    let left = cx - EYE_GAP;
    let right = cx + EYE_GAP - 0.9;
    let shape = if resting(mode) {
        let shape = shape.rect([left, cy + 0.3, 0.9, 0.32], eye);
        shape.rect([right, cy + 0.3, 0.9, 0.32], eye)
    } else if distressed(mode) {
        let shape = shape.rect([left, cy, 0.9, 0.9], eye);
        shape.rect([right, cy, 0.9, 0.9], eye)
    } else if cheerful(mode) {
        let shape = shape.rect([left + 0.15, cy - 0.2, 0.65, 0.65], eye);
        let shape = shape.rect([right + 0.15, cy - 0.2, 0.65, 0.65], eye);
        shape.rect([cx - 0.85, cy + 1.05, 1.7, 0.42], eye)
    } else {
        let shape = shape.rect([left, cy, 0.9, 0.9], eye);
        shape.rect([right, cy, 0.9, 0.9], eye)
    };
    shape.view_box(cols, rows)
}

/// How tall one companion draws at a given width.
pub fn height(pet: &Pet, width: f32) -> f32 {
    width * pet.grid.len() as f32 / columns(pet) as f32
}
