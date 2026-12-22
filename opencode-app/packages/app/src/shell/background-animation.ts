import { Option, Schema } from "effect"
import { lightModes } from "./light-modes"
import { createAnimation, type Animation } from "./background-renderer"

/**
 * Animated walls, and the settings that drive them.
 *
 * A mode is either the built-in two-pass `brushed-light` or one of the Light collection bodies.
 * The chosen mode, its five colour stops and the shared render settings live in this app's local
 * storage, next to the picture background's, so they survive a restart without touching the config
 * file or the server. The wall itself is painted by `background-renderer`.
 */

export type Resolution = "native" | "1920x1080" | "2560x1440" | "3840x2160"

export type Quality = 360 | 540 | 900

export type Fps = 0 | 24 | 30 | 60 | 120

export type Stops = readonly [string, string, string, string, string]

export type AnimationSettings = {
  /** `none`, `brushed-light`, or a Light collection mode id. */
  mode: string
  preset: PresetName | "Custom" | "Default"
  colors: Stops
  cycle: boolean
  seed: number
  resolution: Resolution
  quality: Quality
  fps: Fps
  speed: number
  intensity: number
  soft: number
  detail: number
  contrast: number
  glow: number
  paused: boolean
}

export const presets = {
  Original: ["#121d42", "#23416f", "#434e70", "#817288", "#f7edee"],
  Sunset: ["#240b32", "#6a1b5c", "#b4476f", "#ef9a7e", "#fff0dc"],
  Aurora: ["#041d27", "#0a4a52", "#168066", "#78cfa8", "#e9fcf1"],
  Ocean: ["#06122f", "#0c3f77", "#1b7fb0", "#6fcbd3", "#eef9ff"],
  Mono: ["#111214", "#2d3138", "#565c66", "#999ea6", "#f3f3f4"],
  Ember: ["#2a0509", "#6e1216", "#a93d17", "#e58e24", "#ffedc4"],
} as const satisfies Record<string, Stops>

export type PresetName = keyof typeof presets

// SAFETY: the object's own keys are exactly PresetName, which the type is built from.
export const presetNames = Object.keys(presets) as PresetName[]

export const isPresetName = (value: string): value is PresetName => Object.hasOwn(presets, value)

/** A copy of `colors` with one stop replaced. Built as a literal so the five-stop shape survives. */
export const withStop = (colors: Stops, index: number, value: string): Stops => [
  index === 0 ? value : colors[0],
  index === 1 ? value : colors[1],
  index === 2 ? value : colors[2],
  index === 3 ? value : colors[3],
  index === 4 ? value : colors[4],
]

export { lightModes }

/** The mode's own palette, which is what "Default" means in the preset list. */
export const paletteFor = (mode: string): Stops =>
  lightModes.find((item) => item.id === mode)?.palette ?? presets.Original

export const modeName = (mode: string) =>
  mode === "brushed-light" ? "Brushed Light" : (lightModes.find((item) => item.id === mode)?.name ?? mode)

const readPreset = (value: string | undefined, fallback: AnimationSettings["preset"]): AnimationSettings["preset"] => {
  if (value === "Custom" || value === "Default") return value

  if (value && isPresetName(value)) return value

  return fallback
}

const KEY = "opencode.infinite.background.animation"

export const resolutions: Resolution[] = ["native", "1920x1080", "2560x1440", "3840x2160"]

export const qualities: Quality[] = [360, 540, 900]

export const rates: Fps[] = [24, 30, 60, 120, 0]

// oxlint-disable-next-line anti-slop/no-unknown-parameters -- a stored field is compared against its allowed values
const pick = <T>(values: readonly T[], value: unknown): T | undefined => values.find((item) => item === value)

const defaults = (): AnimationSettings => ({
  mode: "none",
  preset: "Default",
  colors: presets.Original,
  cycle: false,
  seed: 7,
  resolution: "native",
  quality: 540,
  fps: 30,
  speed: 1,
  intensity: 1,
  soft: 1,
  detail: 40,
  contrast: 1,
  glow: 1,
  // Same courtesy the page does: a reader who asked for less motion gets a still frame until they press play.
  paused: globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true,
})

const isHex = (value: string) => /^#[0-9a-f]{6}$/i.test(value)

const readStops = (value: readonly string[] | undefined): Stops | undefined => {
  const [a, b, c, d, e] = value ?? []

  if (!a || !b || !c || !d || !e) return undefined

  if (!isHex(a) || !isHex(b) || !isHex(c) || !isHex(d) || !isHex(e)) return undefined

  return [a, b, c, d, e]
}

/**
 * What a previous build may have written, as far as this one can tell.
 *
 * Every field is optional and loose because the stored entry is only a preference: anything missing
 * or unreadable falls back to the default for that field, so an entry from an older build opens with
 * the parts it does understand.
 */
const Stored = Schema.Struct({
  mode: Schema.optional(Schema.String),
  preset: Schema.optional(Schema.String),
  colors: Schema.optional(Schema.Array(Schema.String)),
  cycle: Schema.optional(Schema.Boolean),
  seed: Schema.optional(Schema.Number),
  resolution: Schema.optional(Schema.String),
  quality: Schema.optional(Schema.Number),
  fps: Schema.optional(Schema.Number),
  speed: Schema.optional(Schema.Number),
  intensity: Schema.optional(Schema.Number),
  soft: Schema.optional(Schema.Number),
  detail: Schema.optional(Schema.Number),
  contrast: Schema.optional(Schema.Number),
  glow: Schema.optional(Schema.Number),
  paused: Schema.optional(Schema.Boolean),
})

const readStored = (raw: string | null) => {
  if (!raw) return undefined
  const decoded = Schema.decodeUnknownOption(Schema.fromJsonString(Schema.Unknown))(raw)

  if (Option.isNone(decoded)) return undefined

  return Option.getOrUndefined(Schema.decodeUnknownOption(Stored)(decoded.value))
}

let saved: AnimationSettings | undefined

/** The applied animation, or the defaults. Read on every frame, so a change paints at once. */
export function getAnimation(): AnimationSettings {
  if (saved) return saved
  const fallback = defaults()
  const raw = readStored(localStorage.getItem(KEY))

  if (!raw) return (saved = fallback)
  const mode = raw.mode && (raw.mode === "brushed-light" || lightModes.some((item) => item.id === raw.mode)) ? raw.mode : fallback.mode
  saved = {
    mode,
    preset: readPreset(raw.preset, fallback.preset),
    colors: readStops(raw.colors) ?? paletteFor(mode),
    cycle: raw.cycle ?? fallback.cycle,
    seed: raw.seed ?? fallback.seed,
    resolution: pick(resolutions, raw.resolution) ?? fallback.resolution,
    quality: pick(qualities, raw.quality) ?? fallback.quality,
    fps: pick(rates, raw.fps) ?? fallback.fps,
    speed: raw.speed ?? fallback.speed,
    intensity: raw.intensity ?? fallback.intensity,
    soft: raw.soft ?? fallback.soft,
    detail: raw.detail ?? fallback.detail,
    contrast: raw.contrast ?? fallback.contrast,
    glow: raw.glow ?? fallback.glow,
    paused: raw.paused ?? fallback.paused,
  }

  return saved
}

/** Applies a change to the wall: written here, then painted by `applyAnimation`. */
export function setAnimation(patch: Partial<AnimationSettings>) {
  saved = { ...getAnimation(), ...patch }

  try {
    localStorage.setItem(KEY, JSON.stringify(saved))
  } catch {
    // Storage can be blocked; the choice then lasts until the app restarts.
  }
}

/** True while an animated wall is the background: the picture layer stays off and the app stays translucent. */
export const animationOn = () => getAnimation().mode !== "none"

let layer: { canvas: HTMLCanvasElement; animation: Animation } | undefined

/**
 * Mounts, updates or removes the wall behind the app.
 *
 * The applied settings are read by the renderer on every frame, so a change needs no remount; only
 * the mode going to or from `none` adds or removes the canvas.
 */
export function applyAnimation() {
  const settings = getAnimation()

  if (settings.mode === "none") {
    destroy()

    return
  }

  if (layer) {
    // A paused wall still has to take a mode change, a new palette or a resolution picked in settings.
    layer.animation.wake()

    return
  }

  const canvas = document.createElement("canvas")
  canvas.id = "infinite-animation"
  Object.assign(canvas.style, {
    position: "fixed",
    inset: "0",
    width: "100%",
    height: "100%",
    objectFit: "cover",
    zIndex: "-1",
    pointerEvents: "none",
  })
  document.body.appendChild(canvas)
  layer = {
    canvas,
    animation: createAnimation({
      canvas,
      read: getAnimation,
      // The wall cycles on its own; the stored colours follow it once per preset.
      onCycle: (preset, colors) => setAnimation({ preset, colors }),
    }),
  }
}

export function destroy() {
  if (!layer) return
  layer.animation.destroy()
  layer.canvas.remove()
  layer = undefined
}
