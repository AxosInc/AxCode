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

/** Moves a companion can pick while it is free to roam. */
export const PET_MOVES = [
  "idle",
  "walk",
  "dash",
  "look",
  "snack",
  "groom",
  "stretch",
  "rest",
  "perch",
  "sleep",
  "dance",
  "sing",
  "dig",
  "peek",
  "twirl",
  "follow",
  "wave",
] as const

export type PetMove = (typeof PET_MOVES)[number]

/** How one companion walks, how sociable it is, and which moves it favours. */
export interface PetNature {
  /** Walk pace multiplier; 1 is the baseline. */
  readonly pace: number
  /** How readily it seeks out other companions, 0 is a loner. */
  readonly social: number
  /** Relative odds per autonomous move; a missing move uses weight 1, zero keeps it out. */
  readonly moves: Readonly<Partial<Record<PetMove, number>>>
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
  /** Pace, sociability and favourite moves for this companion. */
  readonly nature: PetNature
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
    nature: { pace: 0.55, social: 0.8, moves: { walk: 1.3, dash: 0.2, dig: 0, groom: 0, stretch: 1.5, rest: 1.6, sleep: 1.4, look: 1.2, twirl: 0.9, dance: 0.5, sing: 0.2, snack: 0.3, peek: 0.2, follow: 0.5 } },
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
    nature: { pace: 1.05, social: 0.9, moves: { walk: 1.2, dash: 1.2, look: 1.9, twirl: 1.6, dance: 1.4, dig: 0, snack: 0.1, groom: 0.3, stretch: 0.4, peek: 0.7, sing: 0.8, rest: 0.5, sleep: 0.4 } },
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
    nature: { pace: 1.25, social: 0.7, moves: { walk: 1.5, dash: 1.4, groom: 3.2, stretch: 2.4, snack: 1.6, sleep: 1.8, peek: 1.4, sing: 1.3, dig: 0.3, dance: 0.6, twirl: 0.6, look: 1.2 } },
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
    nature: { pace: 1.3, social: 1.2, moves: { walk: 1.7, dash: 2.1, dig: 1.9, groom: 1.6, snack: 1.4, peek: 1.2, sing: 0.5, twirl: 0.8, look: 1.2 } },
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
    nature: { pace: 0.8, social: 0.8, moves: { walk: 1, dash: 0.6, peek: 3, sing: 1.6, twirl: 2, sleep: 1.2, dance: 1.2, snack: 0, dig: 0, groom: 0, stretch: 0.6, rest: 0.8 } },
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
    nature: { pace: 0.5, social: 0.6, moves: { walk: 0.8, rest: 2.4, sleep: 1.4, stretch: 1.4, dig: 1.6, snack: 1.4, twirl: 0.4, dash: 0.3, sing: 0, dance: 0.3, peek: 0.6, look: 1.1 } },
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
    nature: { pace: 1.2, social: 1, moves: { walk: 1.5, dash: 1.8, dig: 2.6, snack: 2, peek: 1.4, dance: 1.2, sing: 0.2, groom: 0.6, twirl: 0, look: 1.2 } },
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
    nature: { pace: 0.85, social: 0.8, moves: { walk: 1.1, look: 2.4, sleep: 1.8, stretch: 2, sing: 1.8, peek: 1.6, twirl: 0.5, dash: 0.8, dig: 0, snack: 1.2, groom: 1.2 } },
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
    nature: { pace: 1.15, social: 1, moves: { walk: 1.3, dash: 1.8, twirl: 1.4, sing: 1.2, snack: 1.6, stretch: 1.8, peek: 1.2, dig: 1, sleep: 1.4, look: 1.2 } },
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
    nature: { pace: 0.7, social: 1.4, moves: { walk: 1.1, dance: 2.6, stretch: 2.4, snack: 1.8, peek: 1.2, sing: 1, dash: 0.5, dig: 0.2, groom: 0, look: 1, sleep: 1.2, twirl: 1.2, rest: 0.8 } },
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
    nature: { pace: 1.4, social: 0.7, moves: { walk: 1.5, dash: 2.2, twirl: 2.4, look: 2.2, dance: 1.5, peek: 1.4, sing: 1, snack: 0, dig: 0, groom: 0, stretch: 0.4, sleep: 0.6, rest: 0.4 } },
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
    nature: { pace: 0.9, social: 1.2, moves: { walk: 1.2, snack: 2.4, sing: 2, dig: 1.4, dance: 1.6, peek: 1.2, stretch: 1.8, dash: 1, twirl: 0.6, sleep: 1.2, look: 1.1 } },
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
    nature: { pace: 0.45, social: 0.9, moves: { walk: 0.9, rest: 2.6, sleep: 1.8, peek: 1.6, stretch: 1.4, dance: 1.2, twirl: 0.8, dash: 0.2, dig: 0.2, snack: 1, sing: 0.6, groom: 0.4, look: 1.1 } },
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
    nature: { pace: 1.5, social: 1, moves: { walk: 1.4, dash: 2.6, twirl: 2.2, peek: 2.2, look: 1.6, sing: 1.2, sleep: 1.2, snack: 0.8, groom: 0.8, stretch: 1.2, dig: 0 } },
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
    nature: { pace: 0.4, social: 0.8, moves: { walk: 0.9, rest: 2.2, sleep: 2, snack: 1.8, stretch: 1.6, peek: 2, look: 1.4, dig: 0.4, dash: 0.2, sing: 0, dance: 0.5, twirl: 0, groom: 0.8, perch: 0.8 } },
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
    nature: { pace: 0.75, social: 1.1, moves: { walk: 1, twirl: 3, sing: 2.2, dance: 2, look: 1.4, peek: 1.6, dash: 0.8, sleep: 1.6, snack: 0.4, dig: 0.2, groom: 0.2, stretch: 1, rest: 0.6 } },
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

/** The pace, sociability and move weights for one companion. */
export function natureOf(id: PetID): PetNature {
  return BY_ID.get(id)?.nature ?? { pace: 1, social: 1, moves: {} }
}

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
  return (
    state === "celebrate" ||
    state === "clicked" ||
    state === "hop" ||
    state === "dance" ||
    state === "play" ||
    state === "cuddle" ||
    state === "twirl" ||
    state === "wave" ||
    state === "snack"
  )
}

/** True for a face that reads as unhappy, driving the sweat drop and the flat mouth. */
export function distressed(state: PetState) {
  return state === "error" || state === "startle"
}

/** True for a face with closed eyes: sleep, rest and perch. */
export function resting(state: PetState) {
  return state === "sleep" || state === "rest" || state === "perch"
}
