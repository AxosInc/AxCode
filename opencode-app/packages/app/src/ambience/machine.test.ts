import { describe, expect, test } from "bun:test"
import { DEFAULT_WEATHER } from "./contract"
import { flash, live, moving, OFF, pile, transition, visible, type Event, type State } from "./machine"

const tuning = { ...DEFAULT_WEATHER, buildup: 10, accumulation: 6, collapseOnFocus: true }

function play(state: State, events: readonly Event[]) {
  return events.reduce((current, event) => transition(current, event, tuning), state)
}

function settle(state: State) {
  return play(
    state,
    Array.from({ length: 240 }, () => ({ type: "tick" as const, dt: 1 / 60 })),
  )
}

describe("ambience machine", () => {
  test("starts off and mounts nothing until it is enabled", () => {
    expect(visible(OFF)).toBe(false)
    expect(pile(OFF)).toBe(0)
    expect(flash(OFF)).toBe(0)
    // An event that does not apply keeps the same object, so nothing re-renders.
    expect(transition(OFF, { type: "tick", dt: 1 / 60 }, tuning)).toBe(OFF)
    expect(transition(OFF, { type: "calm", calm: true }, tuning)).toBe(OFF)
    expect(visible(transition(OFF, { type: "enabled", enabled: true }, tuning))).toBe(true)
  })

  test("the pile settles at the tuned height and stays there", () => {
    const settled = settle(live(false))
    expect(pile(settled)).toBeCloseTo(10, 5)
    expect(pile(settle(settled))).toBeCloseTo(10, 5)
  })

  test("focus knocks the snow off and blur lets it build again", () => {
    const settled = settle(live(false))
    const focused = play(settled, [{ type: "focus" }])
    expect(pile(focused)).toBe(0)
    expect(moving(focused)).toBe(true)

    const rested = settle(focused)
    expect(pile(rested)).toBe(0)

    const blurred = settle(play(rested, [{ type: "blur" }]))
    expect(pile(blurred)).toBeGreaterThan(9)
  })

  test("a keystroke collapses the pile once, and repeats still inside one window cost nothing", () => {
    const settled = settle(live(false))
    const first = play(settled, [{ type: "keys" }])
    expect(pile(first)).toBe(0)

    const again = play(first, [{ type: "keys" }])
    expect(pile(again)).toBe(0)
  })

  test("calm freezes the picture without unmounting it", () => {
    const settled = settle(live(false))
    const calm = play(settled, [{ type: "calm", calm: true }])

    expect(visible(calm)).toBe(true)
    expect(moving(calm)).toBe(false)
    expect(transition(calm, { type: "calm", calm: true }, tuning)).toBe(calm)

    // Nothing moves while calm: ticks, focus and keystrokes all leave the state object alone.
    expect(play(calm, [{ type: "tick", dt: 1 / 60 }])).toBe(calm)
    expect(play(calm, [{ type: "focus" }])).toBe(calm)
    expect(play(calm, [{ type: "keys" }])).toBe(calm)
    expect(pile(calm)).toBeCloseTo(10, 5)
  })

  test("leaving calm resumes from the pile it froze at", () => {
    const settled = settle(live(false))
    const calm = play(settled, [{ type: "calm", calm: true }])
    const resumed = play(calm, [{ type: "calm", calm: false }])
    expect(moving(resumed)).toBe(true)
    expect(pile(resumed)).toBeCloseTo(10, 5)
  })

  test("disabling tears everything down and re-enabling starts empty", () => {
    const settled = settle(live(false))
    const off = play(settled, [{ type: "enabled", enabled: false }])
    expect(visible(off)).toBe(false)
    expect(pile(off)).toBe(0)
    expect(pile(play(off, [{ type: "enabled", enabled: true }]))).toBe(0)
  })

  test("a zero or negative frame does not move the picture", () => {
    const settled = settle(live(false))
    expect(play(settled, [{ type: "tick", dt: 0 }])).toBe(settled)
    expect(play(settled, [{ type: "tick", dt: -1 }])).toBe(settled)
  })

  test("the generation clock only moves when it changes", () => {
    const running = play(live(false), [{ type: "running", seconds: 12 }])
    expect(play(running, [{ type: "running", seconds: 12 }])).toBe(running)
    expect(play(running, [{ type: "running", seconds: -4 }])).not.toBe(running)
  })
})
