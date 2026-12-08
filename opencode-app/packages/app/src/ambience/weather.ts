/**
 * The numbers behind the weather. Pure functions over a plain field value: no timers, no DOM, no randomness that
 * the caller cannot supply. The renderer owns particle positions; this module owns the pile on the rim, the gust
 * the typing leaves behind, and the lightning decay.
 */

import type { WeatherTuning } from "./contract"

/** The parts of the weather that survive a frame without an array of particles. */
export interface Field {
  /** Snow lying on the top rim, in CSS pixels of height, never above `tuning.buildup`. */
  readonly pile: number
  /** Extra horizontal wind from fast typing, in CSS pixels per second. Decays to zero. */
  readonly gust: number
  /** Lightning brightness, 1 at the strike, fading to 0. */
  readonly flash: number
  /** Seconds left of a collapse push; while positive the pile is pushed down hard. */
  readonly collapse: number
}

export const EMPTY_FIELD: Field = { pile: 0, gust: 0, flash: 0, collapse: 0 }

/** What the frame knows about the composer. */
export interface FrameInput {
  /** Seconds since the previous frame, already clamped by the caller. */
  readonly dt: number
  readonly tuning: WeatherTuning
  readonly focused: boolean
  /** Keystrokes seen in the last second; the renderer keeps its own decaying counter. */
  readonly keysPerSecond: number
  /** How long the current generation has been running, in seconds. */
  readonly running: number
  /** A uniform sample the caller drew for this frame; the lightning decision uses it so `step` stays pure. */
  readonly roll?: number
}

/** The pile grows at `accumulation` and shrinks three times faster, so a collapse reads as a drop. */
const COLLAPSE_RATE = 3

/** The gust left by one keystroke, as a fraction of `tuning.gust` per keystroke per second. */
const GUST_PER_KEY = 0.25

/** Gust decay, in reciprocal seconds: half its value every ~170 ms. */
const GUST_DECAY = 4

/** Flash decay: a strike is visible for about a third of a second. */
const FLASH_DECAY = 3

/** A long generation has to be running this long before a storm flashes. */
export const LIGHTNING_AFTER = 4

/** How long the collapse push lasts, in seconds. */
export const COLLAPSE_SECONDS = 0.45

/** True while this mode draws a pile on the rim at all. */
export function pilesUp(tuning: WeatherTuning) {
  return tuning.buildup > 0 && tuning.accumulation > 0
}

/** The target height the pile moves toward this frame. */
export function pileTarget(input: FrameInput) {
  if (!pilesUp(input.tuning)) return 0

  if (input.tuning.collapseOnFocus && input.focused) return 0

  return input.tuning.buildup
}

/**
 * One frame of pile, gust, flash and collapse.
 *
 * The pile approaches its target at the accumulation rate, and `COLLAPSE_RATE` times faster when it is shrinking.
 * A collapse push empties the pile immediately and holds it down for `COLLAPSE_SECONDS`, which is what makes a
 * focus or a keystroke read as snow falling off the bar rather than as a fade.
 */
export function step(field: Field, input: FrameInput): Field {
  const { dt, tuning } = input
  const target = pileTarget(input)
  const collapse = Math.max(0, field.collapse - dt)
  const pushed = collapse > 0
  const shrinking = target < field.pile || pushed
  const rate = (pushed ? tuning.accumulation * COLLAPSE_RATE * 3 : tuning.accumulation) * (shrinking ? COLLAPSE_RATE : 1)
  const pile = pushed ? 0 : moveTowards(field.pile, target, rate * dt)

  const kicked = Math.min(tuning.gust, field.gust + Math.min(24, input.keysPerSecond) * tuning.gust * GUST_PER_KEY * dt)
  const gust = decay(kicked, GUST_DECAY * dt)

  const strike =
    tuning.lightning && input.running >= LIGHTNING_AFTER && field.flash <= 0 && (input.roll ?? 0) < 0.04 * dt * 60

  return { pile, gust: decay(gust, 0), flash: strike ? 1 : decay(field.flash, FLASH_DECAY * dt), collapse }
}

/** Pushes the pile down and starts the collapse window. Idempotent within one window. */
export function collapse(field: Field): Field {
  if (field.collapse > 0 && field.pile === 0) return field

  return { ...field, pile: 0, collapse: COLLAPSE_SECONDS }
}

/** The wind this frame, tuning plus gust. */
export function wind(field: Field, tuning: WeatherTuning) {
  return tuning.wind + field.gust
}

/**
 * The force the caret applies to one particle, as a velocity delta in CSS pixels per second.
 *
 * `repel` pushes a particle away from the caret, `attract` pulls it in, and both stop at `tuning.cursor` pixels.
 * A particle outside the radius, or a tuning with no radius, gets nothing.
 */
export function cursorForce(
  tuning: WeatherTuning,
  particle: { readonly x: number; readonly y: number },
  caret: { readonly x: number; readonly y: number },
  dt: number,
) {
  if (tuning.cursor <= 0) return { x: 0, y: 0 }
  const dx = particle.x - caret.x
  const dy = particle.y - caret.y
  const distance = Math.hypot(dx, dy)

  if (distance === 0 || distance >= tuning.cursor) return { x: 0, y: 0 }
  const falloff = 1 - distance / tuning.cursor
  const magnitude = (tuning.cursorMode === "repel" ? 1 : -1) * falloff * falloff * tuning.cursor * 6 * dt

  return { x: (dx / distance) * magnitude, y: (dy / distance) * magnitude }
}

/** How many particles a band of this size carries at this density, capped so a huge window cannot stall a frame. */
export function particleCount(tuning: WeatherTuning, width: number, height: number, cap = 520) {
  const area = Math.max(0, width) * Math.max(0, height)

  return Math.min(cap, Math.round((area / 1000) * tuning.density))
}

function moveTowards(value: number, target: number, delta: number) {
  if (delta <= 0) return value

  if (value < target) return Math.min(target, value + delta)

  return Math.max(target, value - delta)
}

/** Exponential decay toward zero, frame-rate independent. */
function decay(value: number, amount: number) {
  if (value <= 0) return 0

  if (amount <= 0) return value

  return value * Math.exp(-amount)
}
