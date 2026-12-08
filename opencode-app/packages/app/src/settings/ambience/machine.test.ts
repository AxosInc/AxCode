import { describe, expect, test } from "bun:test"
import { exportScene, type SceneDoc } from "@/ambience/scene/layers"
import { applied, busy, failed, IDLE, transition } from "./machine"

const scene: SceneDoc = {
  version: 1,
  snap: 8,
  hud: ["cost"],
  props: [],
  layers: [
    {
      id: "sky",
      kind: "gradient",
      z: 0,
      opacity: 1,
      depth: 0,
      blur: 0,
      locked: true,
      visible: true,
      gradient: ["#000", "#111"],
    },
  ],
}

describe("scene import", () => {
  test("an exported document is applied whole", () => {
    const state = transition(transition(IDLE, { type: "start" }), {
      type: "loaded",
      text: exportScene(scene),
    })

    expect(busy(IDLE)).toBe(false)
    expect(busy(transition(IDLE, { type: "start" }))).toBe(true)
    expect(applied(state)).toEqual(scene)
  })

  test("a document that does not decode fails and applies nothing", () => {
    const state = transition(transition(IDLE, { type: "start" }), { type: "loaded", text: "{ nope" })
    expect(failed(state)).toBe(true)
    expect(applied(state)).toBeUndefined()
  })

  test("a file that could not be read fails the same way", () => {
    const state = transition(transition(IDLE, { type: "start" }), { type: "loaded", text: undefined })
    expect(failed(state)).toBe(true)
  })

  test("a result that arrives with no import running is ignored", () => {
    // The page was closed, or the reset came first: a late read must not replace the scene in view.
    expect(transition(IDLE, { type: "loaded", text: exportScene(scene) })).toBe(IDLE)
  })

  test("reset clears an outcome, and resetting an idle page writes nothing", () => {
    const appliedState = transition(transition(IDLE, { type: "start" }), {
      type: "loaded",
      text: exportScene(scene),
    })

    expect(transition(appliedState, { type: "reset" })).toBe(IDLE)
    expect(transition(IDLE, { type: "reset" })).toBe(IDLE)
  })
})
