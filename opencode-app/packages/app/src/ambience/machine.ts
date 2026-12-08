/**
 * The ambience phase machine: whether the play is on at all, and — when it is — the field the weather is drawn from.
 *
 * Calm Mode is a phase field rather than a second machine: everything observable stays mounted, it simply stops
 * moving and stops reacting to typing, which is what makes one toggle quiet the whole surface without tearing the
 * renderer down and losing the pile.
 */

import { DEFAULT_WEATHER, type WeatherTuning } from "./contract"
import { collapse, EMPTY_FIELD, step, type Field } from "./weather"

export type State =
  | { readonly type: "off" }
  | {
      readonly type: "live"
      readonly calm: boolean
      readonly focused: boolean
      readonly running: number
      readonly field: Field
    }

export type Event =
  | { readonly type: "enabled"; readonly enabled: boolean }
  | { readonly type: "calm"; readonly calm: boolean }
  | { readonly type: "focus" }
  | { readonly type: "blur" }
  /** The composer reports how long the current generation has been running, in seconds. */
  | { readonly type: "running"; readonly seconds: number }
  | { readonly type: "keys" }
  | { readonly type: "tick"; readonly dt: number; readonly keys?: number; readonly roll?: number }
  /** A deliberate collapse, such as a keystroke on the first frame of typing. */
  | { readonly type: "collapse" }

export const OFF: State = { type: "off" }

export function live(calm: boolean): State {
  return { type: "live", calm, focused: false, running: 0, field: EMPTY_FIELD }
}

/**
 * One pure transition. A tick carries no tuning, so the caller passes it: the same event stream then replays against
 * any preset, which is what the tests do.
 */
export function transition(state: State, event: Event, tuning: WeatherTuning = DEFAULT_WEATHER): State {
  if (event.type === "enabled") {
    if (!event.enabled) return state.type === "off" ? state : OFF

    return state.type === "off" ? live(false) : state
  }

  if (state.type === "off") return state

  if (event.type === "calm") return event.calm === state.calm ? state : { ...state, calm: event.calm }

  // Calm freezes the picture: no pile growth, no gust, no lightning, and focus does not knock the snow off.
  if (state.calm) return state

  switch (event.type) {
    case "focus":
      if (state.focused) return state

      return {
        ...state,
        focused: true,
        field: tuning.collapseOnFocus ? collapse(state.field) : state.field,
      }
    case "blur":
      return state.focused ? { ...state, focused: false } : state
    case "running": {
      // A keystroke collapses the pile; continuous motion is the tick's job.
      if (event.seconds === state.running) return state

      return { ...state, running: Math.max(0, event.seconds) }
    }

    case "keys":
      return { ...state, field: collapse(state.field) }
    case "collapse":
      return { ...state, field: collapse(state.field) }
    case "tick": {
      if (event.dt <= 0) return state

      const frame = {
        dt: Math.min(0.1, event.dt),
        tuning,
        focused: state.focused,
        keysPerSecond: event.keys ?? 0,
        running: state.running,
        roll: event.roll ?? 0,
      }

      const next = step(state.field, frame)

      if (
        next.pile === state.field.pile &&
        next.gust === state.field.gust &&
        next.flash === state.field.flash &&
        next.collapse === state.field.collapse
      )
        return state

      return { ...state, field: next }
    }
  }
}

/** True while the overlays should be painted at all. */
export function visible(state: State) {
  return state.type === "live"
}

/** The pile height in CSS pixels, zero when the play is off. */
export function pile(state: State) {
  return state.type === "live" ? state.field.pile : 0
}

/** Lightning brightness, zero when the play is off. */
export function flash(state: State) {
  return state.type === "live" ? state.field.flash : 0
}

/** Whether motion should be drawn this frame. Calm keeps the picture and drops the movement. */
export function moving(state: State) {
  return state.type === "live" && !state.calm
}
