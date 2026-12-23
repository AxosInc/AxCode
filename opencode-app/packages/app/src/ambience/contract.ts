/**
 * Constants and shapes shared by the ambience engine: the weather modes, the one-click presets, the numeric
 * limits every slider is clamped to, the pet roster ids, and the scene-layer kinds.
 *
 * Nothing here touches the DOM, Solid or the settings store, so the machines and their tests can import it
 * without pulling the app in.
 */

/** What falls above the composer bar. `storm` reuses the rain renderer and adds lightning, `fog` nothing falls. */
export const PARTICLE_MODES = ["snowflakes", "stars", "mixed", "rain", "drizzle", "fog", "storm"] as const

export type ParticleMode = (typeof PARTICLE_MODES)[number]

/** Modes that draw from the top edge down to the rim, versus the ones that sit in the atmosphere. */
export const FALLING_MODES: ReadonlySet<ParticleMode> = new Set(["snowflakes", "mixed", "rain", "drizzle", "storm"])

export const STARRY_MODES: ReadonlySet<ParticleMode> = new Set(["stars", "mixed", "fog"])

/**
 * Every numeric control, clamped at the edge that owns it. A stored value outside a range means an old build or a
 * hand-edited config, and it is clamped rather than rejected so a scene never fails to load.
 */
export const LIMITS = {
  /** Particle radius in CSS pixels. */
  size: [0.5, 6],
  /** Particles per 1000 square CSS pixels of the composer band, then rounded by the renderer. */
  density: [0, 12],
  /** Fall speed, in CSS pixels per second, before the mode's own multiplier. */
  speed: [4, 640],
  /** Horizontal wind, in CSS pixels per second, negative drifting left. */
  wind: [-320, 320],
  /** Snow accumulated along the top rim, in CSS pixels of height. A thin drift, never a bank. */
  buildup: [0, 14],
  /** How far above the composer the weather starts, in CSS pixels. */
  band: [60, 380],
  /** Redraw budget for the whole band, in milliseconds per frame. */
  frame: [8, 64],
} as const satisfies Record<string, readonly [number, number]>

export type LimitKey = keyof typeof LIMITS

/** The tunables a preset writes, and the ones the sliders read. */
export interface WeatherTuning {
  readonly mode: ParticleMode
  readonly size: number
  readonly density: number
  readonly speed: number
  readonly wind: number
  readonly buildup: number
  /** How far above the composer the weather starts, in CSS pixels. */
  readonly band: number
  /** How fast the rim pile grows, in CSS pixels per second while the composer is idle. */
  readonly accumulation: number
  /** Wind gust per keystroke per second of typing, so fast typing pushes the field around. */
  readonly gust: number
  /** Radius in CSS pixels around the caret that pushes particles away. */
  readonly cursor: number
  /** Whether the cursor pushes or pulls. */
  readonly cursorMode: "repel" | "attract"
  /** Whether focusing or typing collapses the pile. */
  readonly collapseOnFocus: boolean
  /** Whether a storm flashes on a long running generation. */
  readonly lightning: boolean
}

export const DEFAULT_WEATHER: WeatherTuning = {
  mode: "snowflakes",
  size: 1.5,
  density: 5.5,
  speed: 42,
  wind: 6,
  buildup: 4,
  band: 95,
  accumulation: 1.6,
  gust: 40,
  cursor: 64,
  cursorMode: "repel",
  collapseOnFocus: true,
  lightning: true,
}

/** One-click scenes. Every field of `WeatherTuning` is present so a preset fully replaces the tuning. */
export const PRESETS = {
  "cozy-midnight-snow": {
    mode: "snowflakes",
    size: 1.5,
    density: 5.5,
    speed: 42,
    wind: 6,
    buildup: 4,
    band: 95,
    accumulation: 1.6,
    gust: 40,
    cursor: 64,
    cursorMode: "repel",
    collapseOnFocus: true,
    lightning: false,
  },
  blizzard: {
    mode: "storm",
    size: 3.6,
    density: 11,
    speed: 220,
    wind: -170,
    buildup: 9,
    band: 140,
    accumulation: 4,
    gust: 120,
    cursor: 96,
    cursorMode: "repel",
    collapseOnFocus: true,
    lightning: true,
  },
  "starlight-drift": {
    mode: "stars",
    size: 1.6,
    density: 4.4,
    speed: 14,
    wind: 3,
    buildup: 0,
    band: 110,
    accumulation: 0,
    gust: 0,
    cursor: 40,
    cursorMode: "attract",
    collapseOnFocus: false,
    lightning: false,
  },
  "calm-frost": {
    mode: "mixed",
    size: 1.4,
    density: 1.6,
    speed: 18,
    wind: 0,
    buildup: 3,
    band: 80,
    accumulation: 0.9,
    gust: 12,
    cursor: 48,
    cursorMode: "repel",
    collapseOnFocus: true,
    lightning: false,
  },
  "rainy-night": {
    mode: "rain",
    size: 1.8,
    density: 8,
    speed: 320,
    wind: -22,
    buildup: 2,
    band: 70,
    accumulation: 0.6,
    gust: 24,
    cursor: 56,
    cursorMode: "repel",
    collapseOnFocus: true,
    lightning: false,
  },
} as const satisfies Record<string, WeatherTuning>

export type PresetID = keyof typeof PRESETS

// SAFETY: `PRESETS` is a plain object literal whose keys are the preset ids, so its own keys are exactly `PresetID`.
export const PRESET_IDS = Object.keys(PRESETS) as PresetID[]

/** The companions, in the order the settings page lists them. */
export const PET_IDS = [
  "snowman",
  "block-bot",
  "pixel-cat",
  "snow-fox",
  "little-ghost",
  "mini-golem",
  "crab",
  "night-owl",
  "mini-dragon",
  "slime",
  "pocket-drone",
  "frog",
  "mushroom",
  "ghost-bat",
  "turtle",
  "star",
] as const

export type PetID = (typeof PET_IDS)[number]

/** Every pose a pet can hold. `working` is the long-generation state; the rest are moves a companion can pick on its own or with a neighbour. */
export const PET_STATES = [
  "idle",
  "walk",
  "hop",
  "rest",
  "perch",
  "typing-reactive",
  "working",
  "error",
  "celebrate",
  "sleep",
  "clicked",
  "dash",
  "look",
  "snack",
  "groom",
  "stretch",
  "dance",
  "sing",
  "dig",
  "peek",
  "twirl",
  "follow",
  "wave",
  "chat",
  "play",
  "cuddle",
  "startle",
] as const

export type PetState = (typeof PET_STATES)[number]

/** How many companions may share the rim; beyond this they overlap into noise instead of company. */
export const PET_LIMIT = { min: 0, max: 6 } as const

/** Animation speed multiplier for pet movement. */
export const PET_SPEED_LIMIT = [0.25, 3] as const

/** The colour slots a skin paints and a custom colourway may override. */
export const PET_COLOR_KEYS = ["body", "belly", "accent", "eye"] as const

export type PetColorKey = (typeof PET_COLOR_KEYS)[number]

/** Per-pet colour overrides. A missing slot keeps the chosen skin's colour. */
export type PetColors = Readonly<Partial<Record<PetColorKey, string>>>

/** Custom colourways keyed by pet id. Pets with no entry use their chosen skin. */
export type PetColorOverrides = Readonly<Record<string, PetColors>>

const HEX_COLOR = /^#[0-9a-f]{6}$/i

/** True for a six-digit hex colour, the only form a colour input and the renderer agree on. */
export function isHexColor(value: string) {
  return HEX_COLOR.test(value)
}

/** Drops unknown pets, malformed slots and non-hex colours so a hand-edited config falls back to the skin. */
export function clampPetColors(colors: PetColorOverrides | undefined): PetColorOverrides {
  if (!colors || typeof colors !== "object") return {}

  const next: Record<string, PetColors> = {}

  for (const [id, value] of Object.entries(colors)) {
    if (!PET_IDS.some((candidate) => candidate === id) || !value || typeof value !== "object") continue
    const entry: Partial<Record<PetColorKey, string>> = {}

    for (const key of PET_COLOR_KEYS) {
      const color = (value as Record<string, unknown>)[key]

      if (typeof color === "string" && isHexColor(color)) entry[key] = color.toLowerCase()
    }

    if (Object.keys(entry).length > 0) next[id] = entry
  }

  return next
}

/** A bounce pad the companions can land on. Position is in chatbox-relative units: x is a fraction of the
 * chatbox width, lift is pixels above the top rim (negative below it), rotation is clockwise degrees. */
export interface Trampoline {
  readonly id: string
  readonly x: number
  readonly lift: number
  readonly rotation: number
}

export const TRAMPOLINE_LIMIT = { min: 0, max: 6 } as const

export const DEFAULT_TRAMPOLINES: Trampoline[] = [{ id: "trampoline-1", x: 0.88, lift: 0, rotation: 0 }]

const TRAMPOLINE_X_LIMIT = [-2, 3] as const
const TRAMPOLINE_LIFT_LIMIT = [-2000, 2000] as const

/** Keeps stored trampolines finite and counted, falling back to the shipped one when none were ever stored. */
export function clampTrampolines(trampolines: readonly Trampoline[] | undefined): Trampoline[] {
  if (trampolines === undefined) return DEFAULT_TRAMPOLINES.map((item) => ({ ...item }))
  if (!Array.isArray(trampolines)) return DEFAULT_TRAMPOLINES.map((item) => ({ ...item }))

  const clamp = (value: number, low: number, high: number) =>
    Number.isFinite(value) ? Math.min(high, Math.max(low, value)) : 0

  return trampolines
    .filter(
      (item): item is Trampoline =>
        Boolean(item) &&
        typeof item.id === "string" &&
        item.id.length > 0 &&
        typeof item.x === "number" &&
        typeof item.lift === "number" &&
        typeof item.rotation === "number",
    )
    .slice(TRAMPOLINE_LIMIT.min, TRAMPOLINE_LIMIT.max)
    .map((item) => ({
      id: item.id,
      x: clamp(item.x, TRAMPOLINE_X_LIMIT[0], TRAMPOLINE_X_LIMIT[1]),
      lift: clamp(item.lift, TRAMPOLINE_LIFT_LIMIT[0], TRAMPOLINE_LIFT_LIMIT[1]),
      rotation: clamp(item.rotation, -360, 360),
    }))
}

/** The tunables the Pets settings page writes. */
export interface PetsTuning {
  readonly enabled: boolean
  /** The companions the user picked, in roster order. An empty list means none share the rim. */
  readonly chosen: readonly PetID[]
  /** Animation speed multiplier applied to every pet. */
  readonly speed: number
  /** When false, a pet never wanders off on its own. */
  readonly roaming: boolean
  /** When false, clicks, doubles and peer greetings produce no reaction. */
  readonly reactions: boolean
  /** When true the pets keep animating but make no interface sound. */
  readonly muted: boolean
  /** When true a companion thrown into a window edge bursts and respawns on the chatbox. */
  readonly explode: boolean
  /** Chosen colourway per pet id. A pet with no entry uses its first skin. */
  readonly skins: Readonly<Record<string, string>>
  /** Custom colourway per pet id, layered over the chosen skin. */
  readonly colors: PetColorOverrides
  /** Bounce pads placed around the chatbox. */
  readonly trampolines: Trampoline[]
}

export const DEFAULT_PETS: PetsTuning = {
  enabled: true,
  chosen: ["snowman", "block-bot"],
  speed: 1,
  roaming: true,
  reactions: true,
  muted: false,
  explode: true,
  skins: {},
  colors: {},
  trampolines: DEFAULT_TRAMPOLINES.map((item) => ({ ...item })),
}

/** The tactile layer: keystroke ripples, generation glow, completion bursts, and the glass/blur/accent dials. */
export interface EffectTuning {
  readonly ripples: boolean
  readonly glow: boolean
  readonly bursts: boolean
  /** Glass panel transparency, 0 none to 1 full. */
  readonly glass: number
  /** Backdrop blur in CSS pixels. */
  readonly blur: number
  /** Accent tint strength, 0 none to 1 full. */
  readonly accent: number
}

export const DEFAULT_EFFECTS: EffectTuning = {
  ripples: true,
  glow: true,
  bursts: true,
  glass: 0.35,
  blur: 12,
  accent: 0.7,
}

export const EFFECT_LIMITS = {
  glass: [0, 1],
  blur: [0, 40],
  accent: [0, 1],
} as const satisfies Record<string, readonly [number, number]>

/** The effect tuning with every dial clamped, ready for the renderer. */
export function clampEffects(effects: EffectTuning): EffectTuning {
  const dial = (key: keyof typeof EFFECT_LIMITS, value: number) => {
    const [low, high] = EFFECT_LIMITS[key]

    return Number.isFinite(value) ? Math.min(high, Math.max(low, value)) : low
  }

  return {
    ripples: effects.ripples,
    glow: effects.glow,
    bursts: effects.bursts,
    glass: dial("glass", effects.glass),
    blur: dial("blur", effects.blur),
    accent: dial("accent", effects.accent),
  }
}

/** The pet tuning with its numbers clamped and its roster reduced to real, distinct ids in roster order. */
export function clampPets(pets: PetsTuning): PetsTuning {
  const chosen = PET_IDS.filter((id) => pets.chosen.includes(id)).slice(0, PET_LIMIT.max)

  return {
    ...pets,
    chosen,
    speed: Number.isFinite(pets.speed) ? Math.min(PET_SPEED_LIMIT[1], Math.max(PET_SPEED_LIMIT[0], pets.speed)) : 1,
    explode: Boolean(pets.explode),
    colors: clampPetColors(pets.colors),
    trampolines: clampTrampolines(pets.trampolines),
  }
}

/** Whether a pet is one of the chosen companions. */
export function isChosen(pets: PetsTuning, id: PetID) {
  return pets.chosen.includes(id)
}

/**
 * Adds or removes a companion, keeping the roster order and refusing to go past the limit.
 *
 * A full line-up ignores a new pick rather than dropping someone the user already chose, so a click never silently
 * removes a pet from the rim.
 */
export function toggleChosen(pets: PetsTuning, id: PetID): readonly PetID[] {
  if (pets.chosen.includes(id)) return pets.chosen.filter((current) => current !== id)
  if (pets.chosen.length >= PET_LIMIT.max) return pets.chosen

  return PET_IDS.filter((current) => current === id || pets.chosen.includes(current))
}

/** Scene layer kinds. `gradient` and `scene` are drawn by the renderer, `gif` and `video` from stored bytes. */
export const LAYER_KINDS = ["image", "gif", "video", "gradient", "scene", "particles"] as const

export type LayerKind = (typeof LAYER_KINDS)[number]

/** A prop is a small decoration the user drags onto the scene. `sticker` and `glyph` carry an emoji or short text. */
export const PROP_KINDS = ["sticker", "glyph", "shape"] as const

export type PropKind = (typeof PROP_KINDS)[number]

/** The optional small readouts that float on the scene. */
export const HUD_WIDGETS = ["cost", "tokens", "subagents", "jobs", "persona"] as const

export type HudWidget = (typeof HUD_WIDGETS)[number]

/** Narrows a stored widget name, so a document written by an older build cannot smuggle an unknown one through. */
export function isHudWidget(value: string): value is HudWidget {
  return HUD_WIDGETS.some((widget) => widget === value)
}

/** Snap grid, in CSS pixels. */
export const SNAP = [4, 8, 16, 32] as const

export const DEFAULT_SNAP = 8

export const OPACITY_LIMIT = [0, 1] as const

/** Parallax multiplier range: 0 pins a layer to the window, 1 moves with it. */
export const DEPTH_LIMIT = [-1, 2] as const

/**
 * Where a value lands after clamping. Used by the consumers of a stored tuning, so a corrupt or hand-edited value
 * never reaches the renderer.
 */
export function clamp(key: LimitKey, value: number) {
  const [low, high] = LIMITS[key]

  if (!Number.isFinite(value)) return low

  return Math.min(high, Math.max(low, value))
}

/** The whole tuning with every number clamped, ready for the renderer. */
export function clampWeather(tuning: WeatherTuning): WeatherTuning {
  return {
    mode: tuning.mode,
    size: clamp("size", tuning.size),
    density: clamp("density", tuning.density),
    speed: clamp("speed", tuning.speed),
    wind: clamp("wind", tuning.wind),
    buildup: clamp("buildup", tuning.buildup),
    band: clamp("band", tuning.band),
    accumulation: Math.max(0, tuning.accumulation),
    gust: Math.max(0, tuning.gust),
    cursor: Math.max(0, tuning.cursor),
    cursorMode: tuning.cursorMode,
    collapseOnFocus: tuning.collapseOnFocus,
    lightning: tuning.lightning,
  }
}
