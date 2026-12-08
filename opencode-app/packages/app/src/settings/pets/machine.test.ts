import { describe, expect, test } from "bun:test"
import { DWELL } from "@/ambience/pets/machine"
import { previewing, STILL, transition } from "./machine"

describe("roster preview", () => {
  test("picking a pet plays it and titles the row", () => {
    const state = transition(STILL, { type: "preview", id: "snow-fox" })
    expect(previewing(state)).toBe("snow-fox")
  })

  test("the same pet clicked again restarts the pose instead of queueing a second one", () => {
    const playing = transition(STILL, { type: "preview", id: "slime" })
    const midway = transition(playing, { type: "tick", dt: DWELL.clicked / 2 })
    const restarted = transition(midway, { type: "preview", id: "slime" })
    expect(restarted).toEqual({ type: "previewing", id: "slime", since: 0 })
  })

  test("the pose ends on its own dwell", () => {
    const playing = transition(STILL, { type: "preview", id: "crab" })
    const half = transition(playing, { type: "tick", dt: DWELL.clicked / 2 })
    expect(previewing(half)).toBe("crab")
    expect(transition(half, { type: "tick", dt: DWELL.clicked })).toBe(STILL)
  })

  test("a zero frame and a clear on a still row write nothing", () => {
    const playing = transition(STILL, { type: "preview", id: "night-owl" })
    expect(transition(playing, { type: "tick", dt: 0 })).toBe(playing)
    expect(transition(STILL, { type: "clear" })).toBe(STILL)
    expect(previewing(transition(playing, { type: "clear" }))).toBeUndefined()
  })
})
