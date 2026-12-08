/**
 * The Ambience page's scene import, as a lifecycle: a document is chosen, decoded, and either applied or refused.
 *
 * Decoding is pure (`importScene`), so the machine holds the outcome and the page never keeps a half-applied scene.
 */

import { importScene, type SceneDoc } from "@/ambience/scene/layers"

export type State =
  | { readonly type: "idle" }
  | { readonly type: "importing" }
  | { readonly type: "failed" }
  | { readonly type: "applied"; readonly scene: SceneDoc }

export type Event =
  | { readonly type: "start" }
  /** The chosen file's text, or `undefined` when the file could not be read at all. */
  | { readonly type: "loaded"; readonly text: string | undefined }
  | { readonly type: "reset" }

export const IDLE: State = { type: "idle" }

/** One pure transition. A document that does not decode lands in `failed`, never in a partly applied scene. */
export function transition(state: State, event: Event): State {
  switch (event.type) {
    case "start":
      return state.type === "importing" ? state : { type: "importing" }
    case "loaded": {
      if (state.type !== "importing") return state

      if (event.text === undefined) return { type: "failed" }
      const scene = importScene(event.text)

      return scene ? { type: "applied", scene } : { type: "failed" }
    }

    case "reset":
      return state.type === "idle" ? state : IDLE
  }
}

/** The scene to store, once one has been applied. */
export function applied(state: State) {
  return state.type === "applied" ? state.scene : undefined
}

export function busy(state: State) {
  return state.type === "importing"
}

export function failed(state: State) {
  return state.type === "failed"
}
