/**
 * Companion behaviour: one pure machine per pet, plus the group pass that lets them react to each other.
 *
 * Movement is expressed on a 0..1 rail across the composer band rather than in pixels, so the same state replays at
 * any window width and a resize never moves a pet's mood. Each pet brings its own pace and move weights from the
 * roster, and when two companions share a stretch of rail they may chat, wave, play, cuddle or startle each other.
 */

import { PET_IDS, type PetID, type PetState, type Trampoline } from "../contract"
import { PET_MOVES, natureOf, type PetMove } from "./roster"

/** How long a pet spends in a mode before it may choose another, in seconds. The stored dwell may stretch or
 * shrink this per visit so no two companions move to the same clock. */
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
  dash: 1.4,
  look: 2.2,
  snack: 3.4,
  groom: 3.8,
  stretch: 2.8,
  dance: 3.6,
  sing: 3.2,
  dig: 3.2,
  peek: 1.8,
  twirl: 1.6,
  follow: 4.5,
  wave: 1.2,
  chat: 2.8,
  play: 3.4,
  cuddle: 5,
  startle: 0.9,
}

/** Baseline odds for every autonomous move before the pet's own nature weights are applied. */
const BASE_WEIGHT: Readonly<Record<PetMove, number>> = {
  idle: 1.1,
  walk: 1.6,
  dash: 0.5,
  look: 1,
  snack: 0.8,
  groom: 0.7,
  stretch: 0.8,
  rest: 0.8,
  perch: 0.5,
  sleep: 0.55,
  dance: 0.6,
  sing: 0.5,
  dig: 0.5,
  peek: 0.6,
  twirl: 0.5,
  follow: 0.4,
  wave: 0.3,
}

/** Moves that need another companion to make sense. */
const WITH_PARTNER: ReadonlySet<PetMove> = new Set(["follow", "wave"])

/** Moves that change where a pet stands; roaming off keeps a companion in place. */
const MOVING: ReadonlySet<PetMove> = new Set(["walk", "dash", "follow"])

/** Modes a companion can drop into when it meets a neighbour. */
const OPEN_TO_OTHERS: ReadonlySet<PetState> = new Set([
  "idle",
  "walk",
  "dash",
  "look",
  "rest",
  "perch",
  "follow",
  "wave",
])

/** Shared modes that must not be re-triggered while a pair is already in them. */
const PAIRED: ReadonlySet<PetState> = new Set(["chat", "play", "cuddle"])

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
  | { readonly type: "exploded"; readonly remaining: number }

export const GROUND: PetPhase = { type: "ground" }

export interface Pet {
  readonly id: PetID
  readonly mode: PetState
  /** Position on the rail, 0 at the start edge and 1 at the end edge. */
  readonly x: number
  readonly facing: 1 | -1
  /** Seconds spent in the current mode. */
  readonly since: number
  /** Increments on every external interaction and autonomous change, so a driver can spot a fresh moment. */
  readonly attempt: number
  readonly phase: PetPhase
  /** Pixels above the rim while held or flying. */
  readonly lift: number
  /** Horizontal speed in rail lengths per second while flying. */
  readonly drift: number
  /** Seconds this visit lasts before the next choice; absent uses DWELL for the mode. */
  readonly dwell?: number
  /** Pace multiplier for the current mode (dashes run, strolls stroll). */
  readonly tempo?: number
  /** The companion this pet is trailing, facing, chatting with or cuddling up to. */
  readonly partner?: PetID
}

/** The window around the chatbox, which lets a thrown companion leave the rail and hit real edges. */
export interface Stage {
  /** Leftmost and rightmost rail x; outside 0..1 when the chatbox is narrower than the window. */
  readonly minX: number
  readonly maxX: number
  /** Highest lift in CSS pixels before the window's top edge. */
  readonly ceiling: number
  /** Lowest lift in CSS pixels (negative below the rim) before the window's bottom edge. */
  readonly floor: number
  /** Height of the solid chatbox below its top rim, in CSS pixels. */
  readonly boxHeight: number
  /** When true, hitting a window edge bursts the companion instead of bouncing it. */
  readonly explode: boolean
  /** Seconds an exploded companion stays gone before respawning on the chatbox. */
  readonly respawn: number
  /** Chatbox width in CSS pixels, needed to line companions up with trampolines. */
  readonly width?: number
  /** Bounce pads around the chatbox. */
  readonly trampolines?: readonly Trampoline[]
}

/** Height of the bounce surface above a trampoline's base, in CSS pixels. */
const TRAMPOLINE_TOP = 16
/** Half-width of the bounce surface in CSS pixels. */
const TRAMPOLINE_HALF = 32

/** Seconds a companion spends off the chatbox after an explosion before respawning. */
export const RESPAWN = 5

/** Border walls and floor are surfaces; a pet that bounced around for this long settles back on the chatbox. */
const MAX_FLIGHT = 6

export interface Options {
  /** Walk speed as a fraction of the rail per second, already multiplied by the user's animation speed. */
  readonly speed: number
  /** When false, a pet never picks a moving move on its own. */
  readonly roaming: boolean
  /** When false, clicks, double clicks and neighbour reactions produce no reaction at all. */
  readonly reactions: boolean
  /** The whole line-up, present during a tick so a pet can see where its neighbours are. */
  readonly others?: readonly Pet[]
  /** The window around the chatbox; absent keeps the older rail-only throw. */
  readonly stage?: Stage
}

export type Event =
  | {
      readonly type: "tick"
      readonly dt: number
      readonly roll?: number
      /** One roll per companion, so neighbours never draw the same decision or respawn point. */
      readonly rolls?: readonly number[]
    }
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

interface Selection {
  readonly mode: PetState
  readonly dwell: number
  readonly tempo: number
  readonly partner?: PetID
}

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
    // Stagger every companion's first choice so a fresh line-up never moves in lockstep.
    dwell: DWELL.idle * (0.25 + Math.random() * 1.5),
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

      if (pet.phase.type === "exploded") return waitToRespawn(pet, pet.phase.remaining, event.dt, event.roll ?? 0)

      if (pet.phase.type === "held") return pet

      if (pet.phase.type === "air") return fly(pet, pet.phase.vy, event.dt, options)

      return tick(pet, event.dt, event.roll ?? 0, options)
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
      if (pet.phase.type === "held" || pet.phase.type === "exploded") return pet

      return { ...react(pet, "clicked"), phase: { type: "held" }, drift: 0 }
    case "carry":
      if (pet.phase.type !== "held") return pet

      return carryTo(pet, event.x, event.lift, options)
    case "throw": {
      if (pet.phase.type !== "held") return pet

      const vy = Math.min(MAX_THROW, Math.max(-MAX_THROW, event.vy))
      const stage = options.stage
      const limit = stage ? Math.max(MAX_DRIFT, stage.maxX - stage.minX) : MAX_DRIFT
      const drift = Math.min(limit, Math.max(-limit, event.vx))

      // A release with no flick is a drop: it falls from where it is instead of being launched.
      return { ...pet, phase: { type: "air", vy }, drift, since: 0, attempt: pet.attempt + 1 }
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
      return { ...pet, x: rail(event.x), mode: "walk", since: 0, dwell: undefined, tempo: undefined, partner: undefined }
    case "peer":
      // A peer's state only matters while this pet is free to answer it.
      if (!options.reactions || pet.mode === "working" || pet.mode === "error") return pet

      return react(pet, event.mode)
  }
}

/** One frame on the rail: move according to the mode, then pick the next move when the dwell is spent. */
function tick(pet: Pet, dt: number, roll: number, options: Options): Pet {
  const launched = groundBounce(pet, options)

  if (launched) return launched

  const nature = natureOf(pet.id)
  const pace = options.speed * nature.pace * (pet.tempo ?? 1)
  const since = pet.since + dt
  let x = pet.x
  let facing = pet.facing

  if (pet.mode === "walk" || pet.mode === "dash") {
    x = rail(pet.x + facing * pace * dt)

    // A pet that reached the end of the rail turns around instead of sitting against it.
    if (x <= RAIL_MARGIN || x >= 1 - RAIL_MARGIN) facing = facing === 1 ? -1 : 1
    // A stroll occasionally changes its mind mid-rail, so walks never look like a metronome.
    else if (pet.mode === "walk" && since > 0.35 && roll > 0.996) facing = facing === 1 ? -1 : 1
  } else if (pet.mode === "follow" || pet.mode === "play") {
    const partner = options.others?.find((other) => other.id === pet.partner && other.phase.type === "ground")

    if (partner) {
      const dx = partner.x - pet.x
      facing = dx >= 0 ? 1 : -1
      const keep = pet.mode === "play" ? 0.035 : 0.06

      if (Math.abs(dx) > keep) {
        const step = Math.min(Math.abs(dx) - keep, pace * dt)
        x = rail(pet.x + facing * step)
      }
    }
  } else if (pet.mode === "chat" || pet.mode === "cuddle" || pet.mode === "wave") {
    const partner = options.others?.find((other) => other.id === pet.partner)

    if (partner && Math.abs(partner.x - pet.x) > 0.004) facing = partner.x >= pet.x ? 1 : -1
  }

  const moved: Pet = x !== pet.x || facing !== pet.facing ? { ...pet, x, facing, since } : { ...pet, since }
  const limit = pet.dwell ?? DWELL[pet.mode]

  if (since < limit) return moved

  const picked = choose(moved, roll, options)

  return {
    ...moved,
    mode: picked.mode,
    since: 0,
    dwell: picked.dwell,
    tempo: picked.tempo,
    partner: picked.partner,
    attempt: moved.attempt + 1,
  }
}

/** One tick over the whole line-up, including their reactions to each other. */
export function step(pets: readonly Pet[], event: Extract<Event, { type: "tick" }>, options: Options): readonly Pet[] {
  const withOthers = { ...options, others: pets }
  const rolls = pets.map((_, index) => event.rolls?.[index] ?? event.roll ?? 0)
  const moved = pets.map((pet, index) =>
    transition(pet, { type: "tick", dt: event.dt, roll: rolls[index] }, withOthers),
  )

  if (!options.reactions) return moved

  return meet(moved, event.roll ?? 0, event.rolls ? rolls : undefined)
}

/**
 * Pets that ended up in the same place notice each other: one waves, the other hops, and two that have both been
 * still for a while nap beside each other instead. A rare roll also turns a meeting into a chat, a wave, a game of
 * tag, a cuddle or a startled jump, so the group never settles into one repeated greeting. Returns the same array
 * when nothing met, so the store does not notify for a quiet frame.
 */
export function meet(pets: readonly Pet[], roll = 0, rolls?: readonly number[]): readonly Pet[] {
  const threshold = 0.06
  let changed = false

  const next = pets.map((pet, index) => {
    const ownRoll = rolls?.[index] ?? roll
    // A companion being carried or still in the air has other things on its mind.
    if (pet.phase.type !== "ground") return pet

    const neighbour = pets.find(
      (other) => other.id !== pet.id && other.phase.type === "ground" && Math.abs(other.x - pet.x) < threshold,
    )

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

    // Rarer social moments only land on companions that have been settled in their current mode for a beat, so a
    // fresh reaction or greeting is never stomped on the very next frame.
    if (!OPEN_TO_OTHERS.has(pet.mode) || !OPEN_TO_OTHERS.has(neighbour.mode) || pet.since < 0.5) return pet

    if (pet.mode === neighbour.mode && PAIRED.has(pet.mode)) return pet

    const social = Math.max(natureOf(pet.id).social, natureOf(neighbour.id).social)

    const shared =
      ownRoll >= 0.8 && ownRoll < 0.86
        ? "chat"
        : ownRoll >= 0.86 && ownRoll < 0.9
          ? "wave"
          : ownRoll >= 0.9 && ownRoll < 0.945 && social >= 0.7
            ? "play"
            : ownRoll >= 0.945 && ownRoll < 0.975
              ? "cuddle"
              : undefined

    if (shared) {
      changed = true

      return share(pet, shared, neighbour.id)
    }

    if (ownRoll >= 0.975 && ownRoll < 0.99 && pet.x <= neighbour.x) {
      changed = true

      // The left companion jumps away from its neighbour's sudden move.
      return {
        ...pet,
        mode: "startle" as const,
        facing: (neighbour.x >= pet.x ? -1 : 1) as -1 | 1,
        since: 0,
        attempt: pet.attempt + 1,
        dwell: undefined,
        tempo: undefined,
        partner: undefined,
      }
    }

    return pet
  })

  return changed ? next : pets
}

/** Puts a pet into one of the shared modes and points it at the neighbour that triggered it. */
function share(pet: Pet, mode: PetState, partner: PetID): Pet {
  return { ...pet, mode, partner, since: 0, attempt: pet.attempt + 1, dwell: undefined, tempo: undefined }
}

/** The mode a pet picks when its dwell elapses. `roll` is a uniform sample the caller drew. */
function choose(pet: Pet, roll: number, options: Options): Selection {
  const nature = natureOf(pet.id)
  const partner = nearestOther(pet, options.others)
  const entries: { mode: PetState; weight: number }[] = []

  for (const move of PET_MOVES) {
    if (!options.roaming && MOVING.has(move)) continue
    if (WITH_PARTNER.has(move)) continue

    const weight = BASE_WEIGHT[move] * (nature.moves[move] ?? 1)

    if (weight > 0) entries.push({ mode: move, weight })
  }

  // Companion-facing moves only exist when there is someone to face: trailing, waving, chatting, playing, cuddling.
  if (partner && options.reactions) {
    const social = Math.max(0.2, nature.social)
    const paired = (mode: PetState, weight: number) => {
      if (weight > 0) entries.push({ mode, weight })
    }

    if (options.roaming) paired("follow", BASE_WEIGHT.follow * social)
    paired("wave", BASE_WEIGHT.wave * social)
    paired("chat", 0.35 * social)
    if (options.roaming) paired("play", 0.25 * social)
    paired("cuddle", 0.22 * social)
  }

  const clamped = Math.max(0, Math.min(0.999_999, roll))
  const total = entries.reduce((sum, entry) => sum + entry.weight, 0)

  if (total <= 0 || entries.length === 0) {
    return { mode: "idle", dwell: DWELL.idle, tempo: 1 }
  }

  let target = clamped * total
  let index = entries.length - 1

  for (let i = 0; i < entries.length; i += 1) {
    target -= entries[i].weight

    if (target < 0) {
      index = i
      break
    }
  }

  let picked = entries[index]

  // Two rests in a row are dull; the same choice twice in a row re-rolls once.
  if (picked.mode === pet.mode) {
    for (let offset = 1; offset <= entries.length; offset += 1) {
      const candidate = entries[(index + offset) % entries.length]

      if (candidate.mode !== pet.mode) {
        picked = candidate
        break
      }
    }
  }

  const mode: PetState = picked.mode
  const jitter = 0.75 + fract(clamped * 3.17 + 0.37) * 0.85
  const needsPartner = mode === "follow" || mode === "wave" || mode === "chat" || mode === "play" || mode === "cuddle"

  return {
    mode,
    dwell: DWELL[mode] * jitter,
    tempo: mode === "dash" ? 2.4 : mode === "play" ? 1.4 : mode === "follow" ? 1.15 : 1,
    partner: needsPartner ? partner?.id : undefined,
  }
}

/** Nearest companion that is standing on the rail and not busy with work or an error. */
function nearestOther(pet: Pet, others: readonly Pet[] | undefined): Pet | undefined {
  if (!others) return undefined

  let best: Pet | undefined
  let bestDistance = Infinity

  for (const other of others) {
    if (other.id === pet.id || other.phase.type !== "ground") continue
    if (other.mode === "working" || other.mode === "error") continue
    const distance = Math.abs(other.x - pet.x)

    if (distance < bestDistance) {
      bestDistance = distance
      best = other
    }
  }

  return best
}

function fract(value: number) {
  return value - Math.floor(value)
}

/** Moves a carried companion inside the window and keeps it out of the solid chatbox. */
function carryTo(pet: Pet, x: number, rawLift: number, options: Options): Pet {
  const stage = options.stage

  if (!stage) return { ...pet, x: rail(x), lift: lift(rawLift) }

  let nextX = Math.min(stage.maxX, Math.max(stage.minX, x))
  let nextLift = Math.min(stage.ceiling, Math.max(stage.floor, rawLift))

  // The chatbox is solid: a hand cannot push a companion through its box, so the nearest free side wins.
  if (nextX > 0 && nextX < 1 && nextLift < 0 && nextLift > -stage.boxHeight) {
    if (pet.lift >= 0) nextLift = 0
    else if (pet.lift <= -stage.boxHeight) nextLift = -stage.boxHeight
    else if (pet.x <= 0) nextX = 0
    else if (pet.x >= 1) nextX = 1
    else nextLift = 0
  }

  return { ...pet, x: nextX, lift: nextLift }
}

/** Puts a companion back on the chatbox after it leaves the rail. */
function settle(pet: Pet, x: number): Pet {
  return {
    ...pet,
    x: rail(x),
    phase: GROUND,
    lift: 0,
    drift: 0,
    mode: "hop",
    since: 0,
    attempt: pet.attempt + 1,
    dwell: undefined,
    tempo: undefined,
    partner: undefined,
  }
}

/** Bursts a companion on a window edge; it returns to the chatbox after the respawn delay. */
function explode(pet: Pet, x: number, liftY: number, stage: Stage): Pet {
  return {
    ...pet,
    x,
    lift: liftY,
    drift: 0,
    phase: { type: "exploded", remaining: stage.respawn },
    mode: "error",
    since: 0,
    attempt: pet.attempt + 1,
    dwell: undefined,
    tempo: undefined,
    partner: undefined,
  }
}

/** Counts down an exploded companion and brings it back at a random spot on top of the chatbox. */
function waitToRespawn(pet: Pet, remaining: number, dt: number, roll: number): Pet {
  const left = remaining - dt

  if (left > 0) return { ...pet, phase: { type: "exploded", remaining: left } }

  const clamped = Math.max(0, Math.min(0.999_999, roll))
  const x = RAIL_MARGIN + clamped * (1 - RAIL_MARGIN * 2)

  return { ...settle(pet, x), mode: "hop" }
}

/** Launches a ground companion that steps onto a trampoline near the rim. */
function groundBounce(pet: Pet, options: Options): Pet | undefined {
  const stage = options.stage

  if (!stage?.width || !stage.trampolines || stage.trampolines.length === 0) return
  if (pet.mode === "working" || pet.mode === "error" || pet.mode === "sleep") return

  for (const trampoline of stage.trampolines) {
    const surface = trampoline.lift + TRAMPOLINE_TOP

    if (surface - pet.lift > 28 || pet.lift > surface) continue
    if (Math.abs(pet.x - trampoline.x) > trampolineHalf(trampoline, stage.width)) continue

    return bounce(pet, trampoline, pet.lift, surface)
  }
}

/** A falling companion that crosses a trampoline mat bounces back up instead of landing. */
function trampolineHit(pet: Pet, x: number, liftY: number, vy: number, stage: Stage): Trampoline | undefined {
  if (!stage.width || !stage.trampolines || vy > 0) return

  for (const trampoline of stage.trampolines) {
    if (Math.abs(x - trampoline.x) > trampolineHalf(trampoline, stage.width)) continue
    const surface = trampoline.lift + TRAMPOLINE_TOP

    if (pet.lift >= surface - 0.5 && liftY <= surface) return trampoline
  }
}

function trampolineHalf(trampoline: Trampoline, width: number) {
  const slope = Math.abs(Math.sin((trampoline.rotation * Math.PI) / 180))

  return (TRAMPOLINE_HALF + slope * 8) / width
}

/** Sends the companion up off the mat, with the trampoline's tilt nudging it sideways. */
function bounce(pet: Pet, trampoline: Trampoline, fromLift: number, surface: number): Pet {
  const radians = (trampoline.rotation * Math.PI) / 180
  const away = pet.x >= trampoline.x ? 1 : -1
  const drift = Math.sin(radians) * 0.55 + away * 0.16

  return {
    ...pet,
    mode: "hop",
    lift: surface,
    phase: { type: "air", vy: 470 + Math.min(180, Math.abs(fromLift - surface)) },
    drift: Math.max(-MAX_DRIFT * 1.6, Math.min(MAX_DRIFT * 1.6, drift)),
    since: 0,
    dwell: undefined,
    tempo: undefined,
    partner: undefined,
    attempt: pet.attempt + 1,
  }
}

/** One frame of a thrown companion: gravity on the lift, drift along the rail, and a landing that reads as a hop. */
function fly(pet: Pet, vy: number, dt: number, options: Options): Pet {
  const stage = options.stage

  if (!stage) {
    const nextLift = pet.lift + vy * dt

    if (nextLift <= 0) return settle(pet, pet.x)

    return {
      ...pet,
      phase: { type: "air", vy: vy - GRAVITY * dt },
      lift: Math.min(MAX_LIFT, nextLift),
      x: rail(pet.x + pet.drift * dt),
      since: pet.since + dt,
    }
  }

  const restitution = 0.45
  let x = pet.x + pet.drift * dt
  let liftY = pet.lift + vy * dt
  let nextVy = vy - GRAVITY * dt
  let drift = pet.drift
  let hitWall = false

  // Window edges: left, right, top and bottom.
  if (x <= stage.minX) {
    x = stage.minX
    hitWall = true
    if (drift < 0) drift = -drift * restitution
  } else if (x >= stage.maxX) {
    x = stage.maxX
    hitWall = true
    if (drift > 0) drift = -drift * restitution
  }

  if (liftY >= stage.ceiling) {
    liftY = stage.ceiling
    hitWall = true
    nextVy = -Math.abs(nextVy) * restitution
  } else if (liftY <= stage.floor) {
    liftY = stage.floor
    hitWall = true
    nextVy = Math.abs(nextVy) * restitution
  }

  if (hitWall && stage.explode) return explode(pet, x, liftY, stage)

  const trampoline = trampolineHit(pet, x, liftY, nextVy, stage)

  if (trampoline) return bounce(pet, trampoline, pet.lift, trampoline.lift + TRAMPOLINE_TOP)

  // The chatbox top is the floor the companions live on: crossing the rim inside its span lands there.
  if (pet.lift >= 0 && liftY <= 0 && x >= 0 && x <= 1 && nextVy <= 0)
    return settle(pet, Math.min(1 - RAIL_MARGIN, Math.max(RAIL_MARGIN, x)))

  // The rest of the chatbox is solid too: side walls and the underside stop a throw instead of passing through.
  if (liftY < 0 && liftY > -stage.boxHeight && x > 0 && x < 1) {
    if (pet.x <= 0) {
      x = 0
      drift = -Math.abs(drift) * 0.4
    } else if (pet.x >= 1) {
      x = 1
      drift = Math.abs(drift) * 0.4
    } else if (pet.lift <= -stage.boxHeight) {
      liftY = -stage.boxHeight
      nextVy = -Math.abs(nextVy) * 0.4
    } else if (x < 0.5) {
      x = 0
      drift = -Math.abs(drift) * 0.4
    } else {
      x = 1
      drift = Math.abs(drift) * 0.4
    }
  }

  const since = pet.since + dt
  const resting = liftY <= stage.floor + 0.5 && Math.abs(nextVy) < 80 && Math.abs(drift) < 0.15

  if (since > MAX_FLIGHT || (resting && since > 1.2)) return settle(pet, x)

  return {
    ...pet,
    phase: { type: "air", vy: nextVy },
    lift: liftY,
    x,
    drift,
    since,
  }
}

function react(pet: Pet, mode: PetState): Pet {
  // Clicking a pet that is already mid-reaction restarts it instead of queueing a second one.
  return {
    ...pet,
    mode,
    since: 0,
    attempt: pet.attempt + 1,
    dwell: undefined,
    tempo: undefined,
    partner: undefined,
  }
}
