/**
 * Companion behaviour: one pure machine per pet, plus the group pass that lets them react to each other.
 *
 * Movement is expressed on a 0..1 rail across the composer band rather than in pixels, so the same state replays at
 * any window width and a resize never moves a pet's mood.
 */

import { PET_IDS, type PetID, type PetState } from "../contract"

/** How long a pet spends in a mode before it may choose another, in seconds. */
export const DWELL: Record<PetState, number> = {
  idle: 3.2,
  walk: 2.4,
  hop: 0.55,
  rest: 6,
  perch: 12,
  "typing-reactive": 0.9,
  working: 60,
  error: 4,
  celebrate: 1.6,
  sleep: 30,
  clicked: 1.1,
}

/** Modes the machine may choose on its own once their dwell elapses. `working`, `error` and `celebrate` come from outside. */
const IDLE_CHOICES: readonly PetState[] = ["idle", "walk", "rest", "perch", "idle", "sleep"]

/** How high above the rim a companion can be carried, in CSS pixels. */
export const MAX_LIFT = 130

/** Downward pull on a thrown companion, in CSS pixels per second squared. */
export const GRAVITY = 1100

/** The fastest a companion can be thrown sideways, in rail lengths per second. */
export const MAX_DRIFT = 1.1

/** The fastest a companion can leave the hand, in CSS pixels per second. */
export const MAX_THROW = 900

/**
 * Where a companion is: standing on the rail, held by the pointer, or flying after a throw.
 *
 * Holding and throwing are their own phases because nothing else about the walk applies to them: a held pet does not
 * wander, and a thrown one only stops when it lands.
 */
export type PetPhase =
  | { readonly type: "ground" }
  | { readonly type: "held" }
  | { readonly type: "air"; readonly vy: number }

export const GROUND: PetPhase = { type: "ground" }

export interface Pet {
  readonly id: PetID
  readonly mode: PetState
  /** Position on the rail, 0 at the start edge and 1 at the end edge. */
  readonly x: number
  readonly facing: 1 | -1
  /** Seconds spent in the current mode. */
  readonly since: number
  /** Increments on every external interaction, so a driver can drop a stale reaction timer. */
  readonly attempt: number
  readonly phase: PetPhase
  /** Pixels above the rim while held or flying. */
  readonly lift: number
  /** Horizontal speed in rail lengths per second while flying. */
  readonly drift: number
}

export interface Options {
  /** Walk speed as a fraction of the rail per second, already multiplied by the user's animation speed. */
  readonly speed: number
  /** When false, a pet never picks `walk` on its own. */
  readonly roaming: boolean
  /** When false, clicks and double clicks produce no reaction at all. */
  readonly reactions: boolean
}

export type Event =
  | { readonly type: "tick"; readonly dt: number; readonly roll?: number }
  | { readonly type: "pet" }
  | { readonly type: "hop" }
  | { readonly type: "trick" }
  | { readonly type: "typing" }
  | { readonly type: "work"; readonly running: boolean }
  | { readonly type: "fail" }
  | { readonly type: "succeed" }
  | { readonly type: "grab" }
  | { readonly type: "carry"; readonly x: number; readonly lift: number }
  | { readonly type: "throw"; readonly vx: number; readonly vy: number }
  | { readonly type: "drag"; readonly x: number }
  | { readonly type: "peer"; readonly mode: PetState }

const RAIL_MARGIN = 0.04

/** Events a companion answers while held or flying. Everything else waits until it is back on the rail. */
const OFF_RAIL: ReadonlySet<Event["type"]> = new Set(["tick", "grab", "carry", "throw"])

/** A fresh line-up spread evenly across the rail, so startup never stacks them in one place. */
export function createPets(chosen: readonly PetID[]): Pet[] {
  const line = PET_IDS.filter((id) => chosen.includes(id))

  return line.map((id, index) => ({
    id,
    mode: "idle",
    x: line.length === 1 ? 0.5 : RAIL_MARGIN + ((1 - RAIL_MARGIN * 2) * index) / (line.length - 1),
    facing: index % 2 === 0 ? 1 : -1,
    since: 0,
    attempt: 0,
    phase: GROUND,
    lift: 0,
    drift: 0,
  }))
}

/** Clamps a rail position so a pet never walks off the end of the bar. */
export function rail(x: number) {
  return Math.min(1 - RAIL_MARGIN, Math.max(RAIL_MARGIN, x))
}

/** Clamps a carry height so a companion cannot be lifted past the top of the weather band. */
export function lift(amount: number) {
  return Math.min(MAX_LIFT, Math.max(0, amount))
}

export function transition(pet: Pet, event: Event, options: Options): Pet {
  // Carrying, throwing, catching and the clock are the only things that apply to a companion off the rail.
  if (pet.phase.type !== "ground" && !OFF_RAIL.has(event.type)) return pet

  switch (event.type) {
    case "tick": {
      if (event.dt <= 0) return pet

      if (pet.phase.type === "held") return pet

      if (pet.phase.type === "air") return fly(pet, pet.phase.vy, event.dt)

      const since = pet.since + event.dt

      const walked =
        pet.mode === "walk" ? { ...pet, x: rail(pet.x + pet.facing * options.speed * event.dt) } : pet

      // A pet that reached the end of the rail turns around instead of sitting against it.
      const facing: -1 | 1 = walked.facing === 1 ? -1 : 1

      const turned =
        pet.mode === "walk" && (walked.x <= RAIL_MARGIN || walked.x >= 1 - RAIL_MARGIN)
          ? { ...walked, facing }
          : walked

      if (since < DWELL[pet.mode]) return { ...turned, since }

      const next = choose(pet.mode, event.roll ?? 0, options)

      return { ...turned, mode: next, since: 0 }
    }

    case "pet":
      if (!options.reactions) return pet

      return react(pet, "clicked")
    case "hop":
      if (!options.reactions || pet.phase.type !== "ground") return pet

      return react(pet, "hop")
    case "trick":
      if (!options.reactions || pet.phase.type !== "ground") return pet

      return react(pet, "celebrate")
    case "grab":
      if (pet.phase.type === "held") return pet

      return { ...react(pet, "clicked"), phase: { type: "held" }, drift: 0 }
    case "carry":
      if (pet.phase.type !== "held") return pet

      return { ...pet, x: rail(event.x), lift: lift(event.lift) }
    case "throw": {
      if (pet.phase.type !== "held") return pet

      const vy = Math.min(MAX_THROW, Math.max(-MAX_THROW, event.vy))
      const drift = Math.min(MAX_DRIFT, Math.max(-MAX_DRIFT, event.vx))

      // A release with no flick is a drop: it falls from where it is instead of being launched.
      return { ...pet, phase: { type: "air", vy }, drift, attempt: pet.attempt + 1 }
    }
    case "typing":
      return pet.mode === "sleep" || pet.mode === "working" ? pet : react(pet, "typing-reactive")
    case "work":
      return event.running ? react(pet, "working") : pet.mode === "working" ? react(pet, "idle") : pet
    case "fail":
      return react(pet, "error")
    case "succeed":
      return react(pet, "celebrate")
    case "drag":
      return { ...pet, x: rail(event.x), mode: "walk", since: 0 }
    case "peer":
      // A peer's state only matters while this pet is free to answer it.
      if (!options.reactions || pet.mode === "working" || pet.mode === "error") return pet

      return react(pet, event.mode)
  }
}

/** One tick over the whole line-up, including their reactions to each other. */
export function step(pets: readonly Pet[], event: Extract<Event, { type: "tick" }>, options: Options): readonly Pet[] {
  const moved = pets.map((pet) => transition(pet, event, options))

  if (!options.reactions) return moved

  return meet(moved)
}

/**
 * Pets that ended up in the same place notice each other: one waves, the other hops, and two that have both been
 * still for a while nap beside each other instead. Returns the same array when nothing met, so the store does not
 * notify for a quiet frame.
 */
export function meet(pets: readonly Pet[]): readonly Pet[] {
  const threshold = 0.06
  let changed = false

  const next = pets.map((pet) => {
    // A companion being carried or still in the air has other things on its mind.
    if (pet.phase.type !== "ground") return pet

    const neighbour = pets.find((other) => other.id !== pet.id && Math.abs(other.x - pet.x) < threshold)

    if (!neighbour) return pet

    if (pet.mode === "sleep" && neighbour.mode === "sleep") return pet

    if (pet.mode === "working" || pet.mode === "error") return pet

    if (pet.mode === "idle" && neighbour.mode === "walk") {
      changed = true

      return { ...pet, mode: "hop" as const, since: 0, attempt: pet.attempt + 1 }
    }

    if (pet.mode === "rest" && neighbour.mode === "rest") {
      changed = true

      return { ...pet, mode: "sleep" as const, since: 0, attempt: pet.attempt + 1 }
    }

    return pet
  })

  return changed ? next : pets
}

/** The mode a pet picks when its dwell elapses. `roll` is a uniform sample the caller drew. */
function choose(current: PetState, roll: number, options: Options): PetState {
  const choices = options.roaming ? IDLE_CHOICES : IDLE_CHOICES.filter((state) => state !== "walk")
  const index = Math.floor(Math.max(0, Math.min(0.999_999, roll)) * choices.length)
  const picked = choices[index] ?? "idle"

  // Two rests in a row are dull; the same choice twice in a row re-rolls once.
  return picked === current ? choices[(index + 1) % choices.length] ?? "idle" : picked
}

/** One frame of a thrown companion: gravity on the lift, drift along the rail, and a landing that reads as a hop. */
function fly(pet: Pet, vy: number, dt: number): Pet {
  const nextLift = pet.lift + vy * dt

  if (nextLift <= 0)
    return { ...pet, phase: GROUND, lift: 0, drift: 0, mode: "hop", since: 0, attempt: pet.attempt + 1 }

  return {
    ...pet,
    phase: { type: "air", vy: vy - GRAVITY * dt },
    lift: Math.min(MAX_LIFT, nextLift),
    x: rail(pet.x + pet.drift * dt),
    since: pet.since + dt,
  }
}

function react(pet: Pet, mode: PetState): Pet {
  // Clicking a pet that is already mid-reaction restarts it instead of queueing a second one.
  return { ...pet, mode, since: 0, attempt: pet.attempt + 1 }
}
