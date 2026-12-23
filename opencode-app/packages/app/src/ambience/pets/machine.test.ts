import { describe, expect, test } from "bun:test"
import { DEFAULT_PETS, PET_IDS, PET_LIMIT, clampPets, toggleChosen } from "../contract"
import { createPets, DWELL, GROUND, MAX_LIFT, meet, rail, step, transition, type Options, type Pet } from "./machine"

const options: Options = { speed: 0.25, roaming: true, reactions: true }

const clicked: Pet = {
  id: "pixel-cat",
  mode: "idle",
  x: 0.5,
  facing: 1,
  since: 0,
  attempt: 0,
  phase: GROUND,
  lift: 0,
  drift: 0,
}

describe("carrying and throwing", () => {
  test("a press lifts the companion off the rail without moving it along it", () => {
    const held = transition(clicked, { type: "grab" }, options)
    expect(held.phase.type).toBe("held")
    expect(held.x).toBe(clicked.x)
    expect(transition(held, { type: "tick", dt: 1, roll: 0.9 }, options)).toBe(held)
  })

  test("a carried companion follows the pointer, clamped to the rail and to the band", () => {
    const held = transition(clicked, { type: "grab" }, options)
    expect(transition(held, { type: "carry", x: 0.8, lift: 40 }, options).x).toBeCloseTo(0.8, 5)
    expect(transition(held, { type: "carry", x: 9, lift: 9999 }, options).x).toBeCloseTo(1 - 0.04, 5)
    expect(transition(held, { type: "carry", x: 9, lift: 9999 }, options).lift).toBe(MAX_LIFT)
    expect(transition(held, { type: "carry", x: -9, lift: -50 }, options).lift).toBe(0)
  })

  test("carrying and throwing only apply to a companion already in hand", () => {
    expect(transition(clicked, { type: "carry", x: 0.8, lift: 40 }, options)).toBe(clicked)
    expect(transition(clicked, { type: "throw", vx: 0.5, vy: 400 }, options)).toBe(clicked)
  })

  test("a throw flies for as long as gravity keeps it up, then lands as a hop", () => {
    const held = { ...transition(clicked, { type: "grab" }, options), lift: 60 }
    const thrown = transition(held, { type: "throw", vx: 0.4, vy: 300 }, options)
    expect(thrown.phase.type).toBe("air")
    expect(thrown.drift).toBeCloseTo(0.4, 5)

    const rising = transition(thrown, { type: "tick", dt: 0.1 }, options)
    expect(rising.lift).toBeGreaterThan(thrown.lift)
    expect(rising.phase.type).toBe("air")

    // One second of flight is well past the speed the throw gave it, so it has to be down by then.
    let land = rising
    for (let frame = 0; frame < 100 && land.phase.type === "air"; frame += 1)
      land = transition(land, { type: "tick", dt: 1 / 60 }, options)
    expect(land.phase.type).toBe("ground")
    expect(land.lift).toBe(0)
    expect(land.mode).toBe("hop")
    expect(land.x).toBeGreaterThan(thrown.x)
  })

  test("a drop with no flick falls straight down from where it was let go", () => {
    const held = { ...transition(clicked, { type: "grab" }, options), lift: 30 }
    let pet = transition(held, { type: "throw", vx: 0, vy: 0 }, options)

    for (let frame = 0; frame < 100 && pet.phase.type === "air"; frame += 1)
      pet = transition(pet, { type: "tick", dt: 1 / 60 }, options)

    expect(pet.phase.type).toBe("ground")
    expect(pet.x).toBeCloseTo(clicked.x, 5)
  })

  test("a hold survives the clock and a trick only plays with all four feet on the rail", () => {
    const held = transition(clicked, { type: "grab" }, options)
    expect(transition(held, { type: "trick" }, options)).toBe(held)
    expect(transition(clicked, { type: "trick" }, options).mode).toBe("celebrate")
  })
})

describe("companion picks", () => {
  test("adding a companion keeps the roster order", () => {
    expect(toggleChosen(DEFAULT_PETS, "crab")).toEqual(["snowman", "block-bot", "crab"])
  })

  test("picking a companion that is already on the bar takes it off", () => {
    expect(toggleChosen(DEFAULT_PETS, "snowman")).toEqual(["block-bot"])
  })

  test("a full bar ignores a new pick instead of dropping someone already chosen", () => {
    const full = { ...DEFAULT_PETS, chosen: PET_IDS.slice(0, PET_LIMIT.max) }
    expect(toggleChosen(full, PET_IDS[PET_LIMIT.max])).toEqual(full.chosen)
  })

  test("a stored line-up with unknown or repeated ids reduces to the real companions, in roster order", () => {
    const stored = { ...DEFAULT_PETS, chosen: ["slime", "not-a-pet", "slime", "crab"] as typeof DEFAULT_PETS.chosen }
    expect(clampPets(stored).chosen).toEqual(["crab", "slime"])
  })
})

describe("companion line-up", () => {
  test("spreads the chosen companions across the rail", () => {
    expect(createPets(PET_IDS.slice(0, 3)).map((pet) => pet.id)).toEqual(PET_IDS.slice(0, 3))
    expect(createPets([])).toEqual([])
    // Picked out of roster order, the line-up still runs along the bar in roster order.
    expect(createPets(["crab", "snowman"]).map((pet) => pet.id)).toEqual(["snowman", "crab"])
    // Positions are distinct, so startup never stacks two pets in one spot.
    const xs = createPets(PET_IDS.slice(0, 4)).map((pet) => pet.x)
    expect(new Set(xs).size).toBe(4)
  })

  test("a pet walks in its facing direction and turns at the end of the rail", () => {
    const walking: Pet = { ...clicked, mode: "walk", x: 0.5, facing: 1, since: 0 }
    const moved = transition(walking, { type: "tick", dt: 1 }, options)
    expect(moved.x).toBeGreaterThan(0.5)

    const atEdge: Pet = { ...clicked, mode: "walk", x: 0.96, facing: 1, since: 0 }
    const turned = transition(atEdge, { type: "tick", dt: 1 }, options)
    expect(turned.x).toBeCloseTo(0.96, 5)
    expect(turned.facing).toBe(-1)
  })

  test("a drag puts a pet where it was dropped and clamps it to the rail", () => {
    expect(transition(clicked, { type: "drag", x: 0.72 }, options).x).toBeCloseTo(0.72, 5)
    expect(transition(clicked, { type: "drag", x: 9 }, options).x).toBeCloseTo(1 - 0.04, 5)
    expect(transition(clicked, { type: "drag", x: -9 }, options).x).toBeCloseTo(0.04, 5)
    expect(rail(0.5)).toBe(0.5)
  })

  test("a pet changes its own mind once its dwell elapses, and not before", () => {
    const early = transition(clicked, { type: "tick", dt: DWELL.idle - 0.1, roll: 0.99 }, options)
    expect(early.mode).toBe("idle")

    const late = transition(clicked, { type: "tick", dt: DWELL.idle + 0.1, roll: 0.99 }, options)
    expect(late.mode).not.toBe("idle")
    expect(late.since).toBe(0)
  })

  test("a pet that may not roam never picks a walk on its own", () => {
    const still = { ...options, roaming: false }
    let pet = clicked

    for (const roll of [0, 0.2, 0.4, 0.6, 0.8, 0.99])
      pet = transition(pet, { type: "tick", dt: DWELL.idle + 1, roll }, still)
    expect(pet.mode).not.toBe("walk")
  })

  test("an interaction restarts the reaction and bumps the attempt", () => {
    const first = transition(clicked, { type: "pet" }, options)
    expect(first.mode).toBe("clicked")
    expect(first.attempt).toBe(1)

    const second = transition({ ...first, since: 0.9 }, { type: "pet" }, options)
    expect(second.mode).toBe("clicked")
    expect(second.since).toBe(0)
    expect(second.attempt).toBe(2)
  })

  test("interactions are inert when the user turned reactions off", () => {
    const quiet = { ...options, reactions: false }
    expect(transition(clicked, { type: "pet" }, quiet)).toBe(clicked)
    expect(transition(clicked, { type: "hop" }, quiet)).toBe(clicked)
    expect(transition(clicked, { type: "peer", mode: "hop" }, quiet)).toBe(clicked)
  })

  test("work state comes from outside and outranks typing", () => {
    const working = transition(clicked, { type: "work", running: true }, options)
    expect(working.mode).toBe("working")
    expect(transition(working, { type: "typing" }, options)).toBe(working)

    const done = transition(working, { type: "work", running: false }, options)
    expect(done.mode).toBe("idle")
  })

  test("a failure and a success each show their own face", () => {
    expect(transition(clicked, { type: "fail" }, options).mode).toBe("error")
    expect(transition(clicked, { type: "succeed" }, options).mode).toBe("celebrate")
  })

  test("a sleeping pet is not woken by typing", () => {
    const asleep: Pet = { ...clicked, mode: "sleep" }
    expect(transition(asleep, { type: "typing" }, options)).toBe(asleep)
  })
})


describe("roaming personality", () => {
  test("each companion walks at its own pace", () => {
    const fast: Pet = { ...clicked, id: "ghost-bat", mode: "walk", x: 0.5, facing: 1, since: 0, dwell: 10 }
    const slow: Pet = { ...clicked, id: "turtle", mode: "walk", x: 0.5, facing: 1, since: 0, dwell: 10 }
    const fastX = transition(fast, { type: "tick", dt: 0.5, roll: 0.2 }, options).x
    const slowX = transition(slow, { type: "tick", dt: 0.5, roll: 0.2 }, options).x
    expect(fastX).toBeGreaterThan(slowX)
    expect(slowX).toBeGreaterThan(0.5)
  })

  test("a wakeful companion with a high roll picks a favourite special move", () => {
    const idle: Pet = { ...clicked, id: "pixel-cat", mode: "idle", since: 0 }
    let pet = idle
    const seen = new Set<string>()
    for (let i = 0; i < 6; i += 1) {
      pet = transition(pet, { type: "tick", dt: 10, roll: 0.99 }, options)
      seen.add(pet.mode)
      expect(pet.dwell).toBeGreaterThan(0)
    }
    expect([...seen].some((mode) => mode !== "idle")).toBe(true)
  })

  test("a companion that may not roam keeps every moving move out", () => {
    const still = { ...options, roaming: false }
    const moving = new Set(["walk", "dash", "follow", "play"])
    let pet = clicked
    for (const roll of [0, 0.1, 0.25, 0.4, 0.55, 0.7, 0.85, 0.95, 0.99])
      pet = transition(pet, { type: "tick", dt: 10, roll }, still)
    expect(moving.has(pet.mode)).toBe(false)
  })

  test("a follower trails its partner along the rail", () => {
    const follower: Pet = { ...clicked, id: "slime", mode: "follow", x: 0.3, facing: 1, since: 0, dwell: 10, partner: "snow-fox", tempo: 1 }
    const partner: Pet = { ...clicked, id: "snow-fox", x: 0.8, facing: -1 }
    const moved = transition(follower, { type: "tick", dt: 0.5, roll: 0.3 }, { ...options, others: [follower, partner] })
    expect(moved.x).toBeGreaterThan(0.3)
    expect(moved.facing).toBe(1)
  })
})

describe("richer meetings", () => {
  const near = (id: Pet["id"], mode: Pet["mode"], x: number): Pet => ({ ...clicked, id, mode, x, since: 0.8 })

  test("a mid roll turns a meeting into a chat on both sides", () => {
    const a = near("slime", "idle", 0.5)
    const b = near("snow-fox", "idle", 0.52)
    const next = meet([a, b], 0.82)
    expect(next.every((pet) => pet.mode === "chat")).toBe(true)
    expect(next[0]?.partner).toBe("snow-fox")
    expect(next[1]?.partner).toBe("slime")
  })

  test("another band starts a game of tag, and a gentler one a cuddle", () => {
    const play = meet([near("slime", "idle", 0.5), near("snow-fox", "idle", 0.52)], 0.92)
    expect(play.every((pet) => pet.mode === "play")).toBe(true)
    const cuddle = meet([near("slime", "idle", 0.5), near("snow-fox", "idle", 0.52)], 0.95)
    expect(cuddle.every((pet) => pet.mode === "cuddle")).toBe(true)
  })

  test("a sudden roll startles only the left companion away from the right one", () => {
    const next = meet([near("slime", "idle", 0.5), near("snow-fox", "idle", 0.52)], 0.98)
    const left = next.find((pet) => pet.id === "slime")
    const right = next.find((pet) => pet.id === "snow-fox")
    expect(left?.mode).toBe("startle")
    expect(left?.facing).toBe(-1)
    expect(right?.mode).toBe("idle")
  })

  test("companions that are mid-move are not interrupted by the rarer greetings", () => {
    const next = meet([near("slime", "dance", 0.5), near("snow-fox", "dance", 0.52)], 0.82)
    expect(next.map((pet) => pet.mode)).toEqual(["dance", "dance"])
  })
})

describe("pets meeting", () => {
  test("an idle pet hops when a neighbour walks past", () => {
    const idle: Pet = { ...clicked, id: "slime", mode: "idle", x: 0.5 }
    const walker: Pet = { ...clicked, id: "snow-fox", mode: "walk", x: 0.52 }
    const next = meet([idle, walker])
    expect(next.find((pet) => pet.id === "slime")?.mode).toBe("hop")
    // The walker is untouched by the greeting.
    expect(next.find((pet) => pet.id === "snow-fox")).toBe(walker)
  })

  test("two resting pets fall asleep beside each other", () => {
    const a: Pet = { ...clicked, id: "snowman", mode: "rest", x: 0.4 }
    const b: Pet = { ...clicked, id: "little-ghost", mode: "rest", x: 0.42 }
    const next = meet([a, b])
    expect(next.every((pet) => pet.mode === "sleep")).toBe(true)
  })

  test("a busy pet ignores a neighbour, and a quiet frame returns the same array", () => {
    const busy: Pet = { ...clicked, id: "block-bot", mode: "working", x: 0.5 }
    const walker: Pet = { ...clicked, id: "crab", mode: "walk", x: 0.51 }
    const together = [busy, walker]
    expect(meet(together)).toBe(together)

    const far: Pet[] = [clicked, { ...clicked, id: "slime", x: 0.9 }]
    expect(meet(far)).toBe(far)
  })

  test("a full step moves and greets in one pass", () => {
    const pets = createPets(PET_IDS.slice(0, 2))
    const next = step(pets, { type: "tick", dt: 1 / 60, roll: 0.5 }, options)
    expect(next).toHaveLength(2)
    expect(next.map((pet) => pet.id)).toEqual(pets.map((pet) => pet.id))
  })
})

describe("window stage and explosions", () => {
  const stage = { minX: -0.5, maxX: 1.5, ceiling: 300, floor: -800, boxHeight: 120, explode: true, respawn: 3 }
  const staged: Options = { ...options, stage }

  test("a carried companion can be taken across the whole window, not only along the rail", () => {
    const held = transition(clicked, { type: "grab" }, staged)
    const wide = transition(held, { type: "carry", x: -0.4, lift: 250 }, staged)
    expect(wide.x).toBeCloseTo(-0.4, 5)
    expect(wide.lift).toBe(250)
    const clamped = transition(held, { type: "carry", x: 9, lift: 9999 }, staged)
    expect(clamped.x).toBeCloseTo(1.5, 5)
    expect(clamped.lift).toBe(300)
  })

  test("the chatbox is solid: carrying a companion into its body keeps it on the nearest free side", () => {
    const held = transition({ ...clicked, lift: 40 }, { type: "grab" }, staged)
    const pushed = transition(held, { type: "carry", x: 0.5, lift: -40 }, staged)
    expect(pushed.x).toBeCloseTo(0.5, 5)
    expect(pushed.lift).toBe(0)
  })

  test("a thrown companion that hits a window wall bursts and respawns after the timer", () => {
    const held = { ...transition(clicked, { type: "grab" }, staged), lift: 80, x: 0.9 }
    let pet = transition(held, { type: "throw", vx: 3, vy: 0 }, staged)
    for (let frame = 0; frame < 120 && pet.phase.type === "air"; frame += 1)
      pet = transition(pet, { type: "tick", dt: 1 / 60 }, staged)
    expect(pet.phase.type).toBe("exploded")
    expect(pet.x).toBeCloseTo(1.5, 4)
    expect(transition(pet, { type: "grab" }, staged)).toBe(pet)
    const midway = transition(pet, { type: "tick", dt: 1 }, staged)
    expect(midway.phase.type).toBe("exploded")
    const back = transition(pet, { type: "tick", dt: 3 }, staged)
    expect(back.phase.type).toBe("ground")
    expect(back.mode).toBe("hop")
    expect(back.x).toBeGreaterThanOrEqual(0.04)
    expect(back.x).toBeLessThanOrEqual(0.96)
  })

  test("with explosions off a wall throw bounces instead of bursting", () => {
    const soft: Options = { ...options, stage: { ...stage, explode: false } }
    const held = { ...transition(clicked, { type: "grab" }, soft), lift: 80, x: 0.9 }
    let pet = transition(held, { type: "throw", vx: 3, vy: 0 }, soft)
    let burst = false
    for (let frame = 0; frame < 900 && pet.phase.type === "air"; frame += 1) {
      pet = transition(pet, { type: "tick", dt: 1 / 60 }, soft)
      if (pet.phase.type === "exploded") burst = true
    }
    expect(burst).toBe(false)
    expect(pet.phase.type).toBe("ground")
  })

  test("a companion thrown from below the chatbox bounces off its underside", () => {
    const held = { ...transition(clicked, { type: "grab" }, staged), lift: -200, x: 0.5 }
    const pet = transition(held, { type: "throw", vx: 0, vy: 700 }, staged)
    const next = transition(pet, { type: "tick", dt: 0.2 }, staged)
    expect(next.phase.type).toBe("air")
    expect(next.lift).toBeLessThanOrEqual(-stage.boxHeight + 0.001)
    expect(next.phase.type === "air" ? next.phase.vy : 0).toBeLessThan(0)
  })
})

describe("trampolines", () => {
  const pad = { id: "trampoline-1", x: 0.5, lift: 0, rotation: 0 }
  const arena: Options = {
    ...options,
    stage: {
      minX: -0.5,
      maxX: 1.5,
      ceiling: 300,
      floor: -800,
      boxHeight: 120,
      explode: false,
      respawn: 3,
      width: 600,
      trampolines: [pad],
    },
  }

  test("a walking companion bounces off a pad under its feet", () => {
    const walker: Pet = { ...clicked, id: "snowman", x: 0.5, mode: "walk", facing: 1, since: 0 }
    const next = transition(walker, { type: "tick", dt: 1 / 60 }, arena)
    expect(next.phase.type).toBe("air")
    expect(next.lift).toBe(16)
    expect(next.phase.type === "air" ? next.phase.vy : 0).toBeGreaterThan(0)
  })

  test("a falling companion is caught by the pad instead of landing", () => {
    const falling: Pet = { ...clicked, x: 0.5, lift: 20, phase: { type: "air", vy: -100 } }
    const next = transition(falling, { type: "tick", dt: 0.05 }, arena)
    expect(next.phase.type).toBe("air")
    expect(next.lift).toBe(16)
    expect(next.phase.type === "air" ? next.phase.vy : 0).toBeGreaterThan(0)
  })

  test("a tilted pad throws the companion sideways", () => {
    const tilted: Options = {
      ...arena,
      stage: { ...arena.stage!, trampolines: [{ ...pad, rotation: 35 }] },
    }
    const walker: Pet = { ...clicked, id: "snowman", x: 0.5, mode: "walk", facing: 1, since: 0 }
    const next = transition(walker, { type: "tick", dt: 1 / 60 }, tilted)
    expect(next.drift).toBeGreaterThan(0)
  })

  test("a respawn lands at the spot the roll picks on the chatbox", () => {
    const exploded: Pet = { ...clicked, x: 0.2, phase: { type: "exploded", remaining: 0.1 } }
    const back = transition(exploded, { type: "tick", dt: 1, roll: 0.75 }, arena)
    expect(back.phase.type).toBe("ground")
    expect(back.x).toBeCloseTo(0.04 + 0.75 * 0.92, 5)
  })

  test("each companion in a step draws its own roll", () => {
    const a: Pet = { ...clicked, id: "snowman", x: 0.1, since: 10 }
    const b: Pet = { ...clicked, id: "crab", x: 0.9, since: 10 }
    const next = step([a, b], { type: "tick", dt: 0.016, roll: 0.5, rolls: [0.001, 0.999] }, options)
    expect(next[0]?.mode).not.toBe(next[1]?.mode)
  })
})
