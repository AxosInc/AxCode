/**
 * The companions: a blocky, original pixel silhouette per pet, its colourways, and the small expression layer the
 * renderer stamps on top.
 *
 * A grid cell is one of `#` (body), `o` (accent: hat, horn, patch, wing), `-` (belly shade) or `.` (empty). The
 * grid carries the shape; the skin carries the colours; the expression carries the face. Keeping those three
 * separate is what lets one drawing serve every state — the same snowman blinks, sweats and celebrates.
 */

import type { PetColors, PetID, PetState } from "../contract"

export interface PetSkin {
  /** Stable id the settings store persists. */
  readonly id: string
  /** English source name; the settings page renders this through the language layer. */
  readonly name: string
  readonly body: string
  readonly belly: string
  readonly accent: string
  readonly eye: string
}

export interface Pet {
  readonly id: PetID
  /** English source name; the settings page renders this through the language layer. */
  readonly name: string
  /** Rows of cells, top to bottom. Every row must be the same length. */
  readonly grid: readonly string[]
  /** How wide the pet draws at scale 1, in CSS pixels. */
  readonly width: number
  readonly skins: readonly PetSkin[]
}

const WINTER: PetSkin[] = [
  { id: "classic", name: "Classic", body: "#f4f7fb", belly: "#dbe4ef", accent: "#8fb7e8", eye: "#22303f" },
  { id: "midnight", name: "Midnight", body: "#3a4d68", belly: "#2a3850", accent: "#7fb0ff", eye: "#e8f1ff" },
  { id: "ember", name: "Ember", body: "#f6e0cf", belly: "#e8c4a8", accent: "#e8894a", eye: "#41251a" },
]

const NATURE: PetSkin[] = [
  { id: "classic", name: "Classic", body: "#cfd8e3", belly: "#adbccd", accent: "#7c8fa6", eye: "#1c2530" },
  { id: "forest", name: "Forest", body: "#a8c9a0", belly: "#8bb287", accent: "#4f7a52", eye: "#1d2a1d" },
  { id: "rust", name: "Rust", body: "#d8a486", belly: "#bd8567", accent: "#8a4a2f", eye: "#2a1710" },
]

const NEON: PetSkin[] = [
  { id: "classic", name: "Classic", body: "#9fb8d6", belly: "#7d97b8", accent: "#5ad1c8", eye: "#0d1a24" },
  { id: "violet", name: "Violet", body: "#b9a5e0", belly: "#9a86c4", accent: "#e0a5d8", eye: "#1a1226" },
  { id: "acid", name: "Acid", body: "#c8e0a0", belly: "#a8c483", accent: "#8ce05a", eye: "#16220d" },
]

const SPOOKY: PetSkin[] = [
  { id: "classic", name: "Classic", body: "#eef1f7", belly: "#d3dae6", accent: "#9aa9bf", eye: "#1b2431" },
  { id: "candle", name: "Candle", body: "#f7edd8", belly: "#e3d3b5", accent: "#e8b45a", eye: "#3a2a12" },
  { id: "dusk", name: "Dusk", body: "#8b93b8", belly: "#6f7899", accent: "#b6a0d8", eye: "#f2f4ff" },
]

const SUMMER: PetSkin[] = [
  { id: "classic", name: "Classic", body: "#f6e7c1", belly: "#e3cfa0", accent: "#e88f5a", eye: "#2b1c12" },
  { id: "meadow", name: "Meadow", body: "#c9e4a8", belly: "#a9cb88", accent: "#6aa84f", eye: "#1b2a14" },
  { id: "berry", name: "Berry", body: "#f2c6d8", belly: "#d9a3bd", accent: "#b44f7e", eye: "#2a1220" },
]

/** Every colourway family the roster draws from, so a test can prove each pet's skins exist in it. */
export const PALETTES: Readonly<Record<string, readonly PetSkin[]>> = {
  winter: WINTER,
  nature: NATURE,
  neon: NEON,
  spooky: SPOOKY,
  summer: SUMMER,
}

/**
 * The roster. Every grid is a real drawing, not a placeholder: the silhouette is what makes the pet readable at
 * 24 CSS pixels, which is the size it renders at along the composer rim.
 */
export const PETS: readonly Pet[] = [
  {
    id: "snowman",
    name: "Snowman",
    width: 26,
    skins: WINTER,
    grid: [
      "..#####..",
      ".#######.",
      "##o###o##",
      "#########",
      ".#..#..#.",
      "#########",
      ".#######.",
      ".-------.",
    ],
  },
  {
    id: "block-bot",
    name: "Block bot",
    width: 26,
    skins: NEON,
    grid: [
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
  {
    id: "pixel-cat",
    name: "Pixel cat",
    width: 28,
    skins: NATURE,
    grid: [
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
  {
    id: "snow-fox",
    name: "Snow fox",
    width: 30,
    skins: NATURE,
    grid: [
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
  {
    id: "little-ghost",
    name: "Little ghost",
    width: 26,
    skins: SPOOKY,
    grid: [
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
  {
    id: "mini-golem",
    name: "Mini golem",
    width: 28,
    skins: NATURE,
    grid: [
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
  {
    id: "crab",
    name: "Crab",
    width: 28,
    skins: NATURE,
    grid: [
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
  {
    id: "night-owl",
    name: "Night owl",
    width: 26,
    skins: NATURE,
    grid: [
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
  {
    id: "mini-dragon",
    name: "Mini dragon",
    width: 30,
    skins: NEON,
    grid: [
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
  {
    id: "slime",
    name: "Slime",
    width: 28,
    skins: NEON,
    grid: [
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
  {
    id: "pocket-drone",
    name: "Pocket drone",
    width: 28,
    skins: NEON,
    grid: [
      "..o...o..",
      "...###...",
      "..#####..",
      ".#o###o#.",
      ".#######.",
      "..#...#..",
      ".o.....o.",
      ".........",
    ],
  },
  {
    id: "frog",
    name: "Frog",
    width: 28,
    skins: NATURE,
    grid: [
      ".o.....o.",
      "oo.....oo",
      ".#######.",
      "#o#####o#",
      "#########",
      "##-----##",
      ".#.#.#.#.",
      "..#####..",
    ],
  },
  {
    id: "mushroom",
    name: "Mushroom",
    width: 26,
    skins: SUMMER,
    grid: [
      "..#####..",
      ".#o###o#.",
      "#########",
      ".#######.",
      "..-----..",
      "...###...",
      "...###...",
      "..#####..",
    ],
  },
  {
    id: "ghost-bat",
    name: "Ghost bat",
    width: 28,
    skins: SPOOKY,
    grid: [
      "o.......o",
      "oo.....oo",
      "o#o###o#o",
      ".#o###o#.",
      ".#######.",
      "..#####..",
      ".o.#.#.o.",
      ".........",
    ],
  },
  {
    id: "turtle",
    name: "Turtle",
    width: 30,
    skins: NATURE,
    grid: [
      "..#####..",
      ".o#####o.",
      "#########",
      "#o#####o#",
      "#########",
      "##-----##",
      ".o.###.o.",
      "..#...#..",
    ],
  },
  {
    id: "star",
    name: "Star",
    width: 28,
    skins: SUMMER,
    grid: [
      "....o....",
      "...###...",
      "..#####..",
      "#########",
      ".#######.",
      "..##-##..",
      ".o.#.#.o.",
      ".........",
    ],
  },
]

const BY_ID = new Map(PETS.map((pet) => [pet.id, pet]))

export function pet(id: PetID) {
  const found = BY_ID.get(id)

  if (!found) throw new Error(`unknown pet ${id}`)

  return found
}

/** The skin with this id, or the pet's first skin when a stored id no longer exists. */
export function skin(id: PetID, skinID: string | undefined) {
  const pet = BY_ID.get(id)

  if (!pet) return WINTER[0]

  return pet.skins.find((candidate) => candidate.id === skinID) ?? pet.skins[0]
}

/** The chosen skin with any custom colourway layered over it; a slot with no override keeps the skin's colour. */
export function resolveSkin(id: PetID, skinID: string | undefined, colors?: PetColors): PetSkin {
  const base = skin(id, skinID)

  if (!colors) return base

  return {
    ...base,
    body: colors.body ?? base.body,
    belly: colors.belly ?? base.belly,
    accent: colors.accent ?? base.accent,
    eye: colors.eye ?? base.eye,
  }
}

/** The colour one grid cell paints, so the overlay and the settings page cannot disagree about it. */
export function cellColor(cell: string, colors: PetSkin) {
  if (cell === "o") return colors.accent

  if (cell === "-") return colors.belly

  return colors.body
}

/** True for a face that reads as happy, so the renderer picks the matching mouth. */export function cheerful(state: PetState) {
  return state === "celebrate" || state === "clicked" || state === "hop"
}

/** True for a face that reads as unhappy, driving the sweat drop and the flat mouth. */
export function distressed(state: PetState) {
  return state === "error"
}

/** True for a face with closed eyes: sleep, rest and perch. */
export function resting(state: PetState) {
  return state === "sleep" || state === "rest" || state === "perch"
}
