import { describe, expect, test } from "bun:test"
import { clampWeather, DEFAULT_WEATHER, type WeatherTuning } from "./contract"
import {
  COLLAPSE_SECONDS,
  collapse,
  cursorForce,
  EMPTY_FIELD,
  LIGHTNING_AFTER,
  particleCount,
  step,
} from "./weather"

const idle = (tuning: WeatherTuning = DEFAULT_WEATHER) => ({
  dt: 1 / 60,
  tuning,
  focused: false,
  keysPerSecond: 0,
  running: 0,
  roll: 1,
})

/** Runs `seconds` of frames and returns the last field. */
function run(field: ReturnType<typeof step> = EMPTY_FIELD, seconds: number, input = idle()) {
  let current = field

  for (let elapsed = 0; elapsed < seconds; elapsed += input.dt) current = step(current, input)

  return current
}

describe("the pile on the rim", () => {
  test("grows toward the tuned height and never passes it", () => {
    const tuning = { ...DEFAULT_WEATHER, buildup: 12, accumulation: 6 }
    const settled = run(EMPTY_FIELD, 4, idle(tuning))

    expect(settled.pile).toBeCloseTo(12, 5)
    // Long past the target, it must still be exactly the target and not creep over it.
    expect(run(settled, 10, idle(tuning)).pile).toBeCloseTo(12, 5)
  })

  test("a tuning with no buildup never piles snow", () => {
    const tuning = { ...DEFAULT_WEATHER, buildup: 0 }
    expect(run(EMPTY_FIELD, 5, idle(tuning)).pile).toBe(0)
  })

  test("drains while the composer is focused, then rebuilds once it is not", () => {
    const tuning = { ...DEFAULT_WEATHER, buildup: 10, accumulation: 4, collapseOnFocus: true }
    const settled = run(EMPTY_FIELD, 4, idle(tuning))
    expect(settled.pile).toBeCloseTo(10, 5)

    const focused = run(settled, 2, { ...idle(tuning), focused: true })
    expect(focused.pile).toBe(0)

    expect(run(focused, 4, idle(tuning)).pile).toBeGreaterThan(9)
  })

  test("keeps the pile when the tuning says focus does not collapse it", () => {
    const tuning = { ...DEFAULT_WEATHER, buildup: 10, accumulation: 4, collapseOnFocus: false }
    const settled = run(EMPTY_FIELD, 4, idle(tuning))
    expect(run(settled, 2, { ...idle(tuning), focused: true }).pile).toBeCloseTo(10, 5)
  })

  test("a collapse empties the pile at once and holds it down for its window", () => {
    const tuning = { ...DEFAULT_WEATHER, buildup: 10, accumulation: 4 }
    const settled = run(EMPTY_FIELD, 4, idle(tuning))
    const dropped = collapse(settled)

    expect(dropped.pile).toBe(0)
    expect(dropped.collapse).toBe(COLLAPSE_SECONDS)

    // Halfway through the window it is still being pushed down.
    const midway = run(dropped, COLLAPSE_SECONDS / 2, idle(tuning))
    expect(midway.pile).toBe(0)

    // After the window the pile is back.
    expect(run(midway, COLLAPSE_SECONDS + 4, idle(tuning)).pile).toBeCloseTo(10, 5)
  })
})

describe("typing gusts", () => {
  test("fast typing pushes the wind and the push fades after the keys stop", () => {
    const tuning = { ...DEFAULT_WEATHER, gust: 40 }
    const typing = { ...idle(tuning), keysPerSecond: 12 }

    const blown = run(EMPTY_FIELD, 1, typing)
    expect(blown.gust).toBeGreaterThan(10)
    expect(blown.gust).toBeLessThanOrEqual(tuning.gust)

    const rested = run(blown, 1, idle(tuning))
    expect(rested.gust).toBeLessThan(blown.gust / 2)
  })

  test("a tuning with no gust stays still however fast the typing", () => {
    const tuning = { ...DEFAULT_WEATHER, gust: 0 }
    expect(run(EMPTY_FIELD, 1, { ...idle(tuning), keysPerSecond: 30 }).gust).toBe(0)
  })
})

describe("lightning", () => {
  test("only strikes a storm that is enabled and has been running past the threshold", () => {
    const tuning = { ...DEFAULT_WEATHER, lightning: true }

    const strike = (running: number) =>
      run(EMPTY_FIELD, 2, { ...idle(tuning), running, roll: 0 }).flash

    expect(strike(LIGHTNING_AFTER - 1)).toBe(0)
    expect(strike(LIGHTNING_AFTER + 1)).toBeGreaterThan(0)
  })

  test("never strikes when the tuning turns it off, or when the frame's roll misses", () => {
    const off = { ...DEFAULT_WEATHER, lightning: false }
    expect(run(EMPTY_FIELD, 2, { ...idle(off), running: 60, roll: 0 }).flash).toBe(0)
    expect(run(EMPTY_FIELD, 2, { ...idle({ ...DEFAULT_WEATHER, lightning: true }), running: 60, roll: 1 }).flash).toBe(0)
  })

  test("fades instead of staying lit", () => {
    const tuning = { ...DEFAULT_WEATHER, lightning: true }
    const struck = step(EMPTY_FIELD, { ...idle(tuning), running: LIGHTNING_AFTER + 1, roll: 0 })
    expect(struck.flash).toBe(1)
    expect(run(struck, 1, { ...idle(tuning), running: 0, roll: 1 }).flash).toBeLessThan(0.15)
  })
})

describe("cursor force", () => {
  const tuning = { ...DEFAULT_WEATHER, cursor: 100, cursorMode: "repel" as const }
  const caret = { x: 50, y: 50 }

  test("pushes a particle away from the caret within the radius", () => {
    const force = cursorForce(tuning, { x: 90, y: 50 }, caret, 1 / 60)
    expect(force.x).toBeGreaterThan(0)
    expect(Math.abs(force.y)).toBeLessThan(1e-6)
  })

  test("pulls toward the caret when the mode attracts", () => {
    const force = cursorForce({ ...tuning, cursorMode: "attract" }, { x: 90, y: 50 }, caret, 1 / 60)
    expect(force.x).toBeLessThan(0)
  })

  test("does nothing outside the radius, at the caret, or with no radius", () => {
    expect(cursorForce(tuning, { x: 400, y: 400 }, caret, 1 / 60)).toEqual({ x: 0, y: 0 })
    expect(cursorForce(tuning, caret, caret, 1 / 60)).toEqual({ x: 0, y: 0 })
    expect(cursorForce({ ...tuning, cursor: 0 }, { x: 51, y: 50 }, caret, 1 / 60)).toEqual({ x: 0, y: 0 })
  })
})

describe("budgets", () => {
  test("the particle count follows density and stops at the cap", () => {
    const tuning = { ...DEFAULT_WEATHER, density: 2 }
    expect(particleCount(tuning, 1000, 1000)).toBe(520)
    expect(particleCount(tuning, 100, 100)).toBe(20)
    expect(particleCount({ ...tuning, density: 0 }, 1000, 1000)).toBe(0)
    expect(particleCount(tuning, 0, 0)).toBe(0)
  })

  test("a stored tuning outside every range is clamped, not rejected", () => {
    const wild = {
      ...DEFAULT_WEATHER,
      size: 900,
      density: -3,
      speed: -8,
      wind: 5000,
      buildup: 999,
      accumulation: -1,
      gust: -4,
      cursor: -2,
    }

    const clamped = clampWeather(wild)
    expect(clamped.size).toBe(6)
    expect(clamped.density).toBe(0)
    expect(clamped.speed).toBe(4)
    expect(clamped.wind).toBe(320)
    expect(clamped.buildup).toBe(14)
    expect(clamped.accumulation).toBe(0)
    expect(clamped.gust).toBe(0)
    expect(clamped.cursor).toBe(0)
  })

  test("a non-finite value falls to the low end instead of reaching the renderer", () => {
    expect(clampWeather({ ...DEFAULT_WEATHER, size: Number.NaN }).size).toBe(0.5)
  })
})
