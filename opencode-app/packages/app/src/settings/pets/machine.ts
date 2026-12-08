/**
 * The Pets page's roster preview: clicking a companion plays its `clicked` pose for the same dwell the overlay uses,
 * then the row settles.
 */

import type { PetID } from "@/ambience/contract"
import { DWELL } from "@/ambience/pets/machine"

export type State =
  | { readonly type: "still" }
  | { readonly type: "previewing"; readonly id: PetID; readonly since: number }

export type Event =
  | { readonly type: "preview"; readonly id: PetID }
  | { readonly type: "tick"; readonly dt: number }
  | { readonly type: "clear" }

export const STILL: State = { type: "still" }

export function transition(state: State, event: Event): State {
  switch (event.type) {
    case "preview":
      if (state.type === "previewing" && state.id === event.id && state.since === 0) return state

      return { type: "previewing", id: event.id, since: 0 }
    case "tick": {
      if (state.type !== "previewing" || event.dt <= 0) return state
      const since = state.since + event.dt

      return since >= DWELL.clicked ? STILL : { ...state, since }
    }

    case "clear":
      return state.type === "still" ? state : STILL
  }
}

/** The pet whose preview is playing, if any. */
export function previewing(state: State) {
  return state.type === "previewing" ? state.id : undefined
}
