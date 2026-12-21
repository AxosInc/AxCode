import { createEffect, createSignal, For, Index, onCleanup, onMount, Show, type Accessor } from "solid-js"
import { uuid } from "@axcode/util/uuid"
import { useLanguage } from "@/runtime/i18n/language"
import type { PetsTuning, PetID } from "../contract"
import type { Event, Pet } from "./machine"
import { cellColor, PETS, cheerful, distressed, pet, resolveSkin, resting } from "./roster"
import "./pets.css"

/** The companion events the layer sends: a click, a trick, or a hand on the pet. */
export type PetInput = Extract<Event, { type: "pet" | "hop" | "trick" | "grab" | "carry" | "throw" }>

/** Lines a companion says in its bubble. */
type SayKey =
  | "ambience.pets.say.hello"
  | "ambience.pets.say.hello.two"
  | "ambience.pets.say.petted"
  | "ambience.pets.say.petted.two"
  | "ambience.pets.say.petted.three"
  | "ambience.pets.say.trick"
  | "ambience.pets.say.trick.two"
  | "ambience.pets.say.trick.three"
  | "ambience.pets.say.thrown"
  | "ambience.pets.say.thrown.two"
  | "ambience.pets.say.landed"
  | "ambience.pets.say.landed.two"
  | "ambience.pets.say.idle.one"
  | "ambience.pets.say.idle.two"
  | "ambience.pets.say.idle.three"
  | "ambience.pets.say.idle.four"

/** What a companion says for each kind of moment. One is picked at random, so a repeat never reads as a tic. */
const SAY: Readonly<Record<"hello" | "petted" | "trick" | "thrown" | "landed" | "idle", readonly SayKey[]>> = {
  hello: ["ambience.pets.say.hello", "ambience.pets.say.hello.two"],
  petted: ["ambience.pets.say.petted", "ambience.pets.say.petted.two", "ambience.pets.say.petted.three"],
  trick: ["ambience.pets.say.trick", "ambience.pets.say.trick.two", "ambience.pets.say.trick.three"],
  thrown: ["ambience.pets.say.thrown", "ambience.pets.say.thrown.two"],
  landed: ["ambience.pets.say.landed", "ambience.pets.say.landed.two"],
  idle: [
    "ambience.pets.say.idle.one",
    "ambience.pets.say.idle.two",
    "ambience.pets.say.idle.three",
    "ambience.pets.say.idle.four",
  ],
}

/** One key out of a pool. */
function pick(pool: readonly SayKey[]): SayKey {
  return pool[Math.floor(Math.random() * pool.length)] ?? "ambience.pets.say.hello"
}

/** How long a spoken line stays up, in milliseconds. */
const SAY_FOR = 2800

/** Distance from the pet's centre to the actions ring, in CSS pixels. */
const RING_RADIUS = 30

/** The actions around a pet, in ring order starting at the top. */
const RING: readonly {
  readonly id: "boop" | "trick" | "sound" | "settings"
  readonly label: "ambience.pets.feed" | "ambience.pets.trick" | "ambience.pets.mute" | "ambience.pets.settings"
  readonly glyph: readonly string[]
}[] = [
  {
    id: "boop",
    label: "ambience.pets.feed",
    glyph: [".XX.XX.", "XXXXXXX", "XXXXXXX", ".XXXXX.", "..XXX..", "...X...", "......."],
  },
  {
    id: "trick",
    label: "ambience.pets.trick",
    glyph: ["...X...", "...X...", ".XXXXX.", "..XXX..", ".XX.XX.", ".X...X.", "......."],
  },
  {
    id: "sound",
    label: "ambience.pets.mute",
    glyph: ["..X....", ".XX.XX.", "XXX.X.X", "XXX.X.X", "XXX.X.X", ".XX.XX.", "..X...."],
  },
  {
    id: "settings",
    label: "ambience.pets.settings",
    glyph: ["..XXX..", ".X...X.", "X..X..X", "X.XXX.X", "X..X..X", ".X...X.", "..XXX.."],
  },
]

/** A pointer must travel this far before a press becomes a carry instead of a click. */
const DRAG_SLOP = 5

/** A short-lived heart or spark drawn where the user clicked. */
interface Spark {
  id: string
  pet: PetID
  x: number
  y: number
}

/** One carry in flight. Kept off the reactive graph: only the machine's state reaches the screen. */
interface Carry {
  readonly id: PetID
  readonly pointer: number
  readonly startX: number
  readonly startY: number
  /** Rail position and lift at the moment the pointer took hold. */
  readonly railX: number
  readonly lift: number
  /** Width of the rail in CSS pixels, so a horizontal move is a rail delta. */
  readonly width: number
  moved: boolean
  lastX: number
  lastY: number
  lastAt: number
  vx: number
  vy: number
}

export interface PetsLayerProps {
  pets: Accessor<readonly Pet[]>
  tuning: Accessor<PetsTuning>
  skins: Accessor<Readonly<Record<string, string>>>
  calm: Accessor<boolean>
  /** True while the companions should stay quiet about the turn, which the crowd shows with the working face. */
  muted: Accessor<boolean>
  onInput: (id: PetID, event: PetInput) => void
  onMute: (muted: boolean) => void
  onOpenSettings: () => void
}

/** The companions, drawn as pixel grids and hung on the rail above the composer. */
export function PetsLayer(props: PetsLayerProps) {
  const language = useLanguage()
  const [sparks, setSparks] = createSignal<Spark[]>([])
  const [menu, setMenu] = createSignal<{ id: PetID; x: number; y: number } | undefined>()
  const [speech, setSpeech] = createSignal<{ id: PetID; key: SayKey } | undefined>()
  const timers = new Map<string, ReturnType<typeof setTimeout>>()
  const clicks = new Map<string, ReturnType<typeof setTimeout>>()
  const quiet = new Map<PetID, number>()
  let layer: HTMLDivElement | undefined
  let carry: Carry | undefined

  const say = (id: PetID, pool: readonly SayKey[]) => {
    const key = pick(pool)
    const previous = timers.get(`say:${id}`)
    if (previous) clearTimeout(previous)
    setSpeech({ id, key })
    timers.set(
      `say:${id}`,
      setTimeout(() => {
        setSpeech((current) => (current?.id === id ? undefined : current))
        timers.delete(`say:${id}`)
      }, SAY_FOR),
    )
  }

  onMount(() => {
    // One hello when the session opens, then a line now and then, so the bar is never a row of silent sprites.
    const greeting = setTimeout(() => {
      const first = props.pets()[0]

      if (first) say(first.id, SAY.hello)
    }, 1200)

    const chatter = setInterval(
      () => {
        if (props.calm() || carry) return
        const line = props.pets()
        if (line.length === 0 || speech()) return
        const pick = line[Math.floor(Math.random() * line.length)]
        if (pick) say(pick.id, SAY.idle)
      },
      11000 + Math.random() * 6000,
    )

    onCleanup(() => {
      clearTimeout(greeting)
      clearInterval(chatter)
    })
  })

  onCleanup(() => {
    for (const timer of timers.values()) clearTimeout(timer)

    for (const timer of clicks.values()) clearTimeout(timer)
  })

  // A companion that just came down from a throw says so, which is the only feedback a landing gets.
  let phases = new Map<PetID, string>()

  createEffect(() => {
    const next = new Map<PetID, string>()

    for (const entry of props.pets()) {
      next.set(entry.id, entry.phase.type)

      if (phases.get(entry.id) === "air" && entry.phase.type === "ground") say(entry.id, SAY.landed)
    }

    phases = next
  })

  const burst = (id: PetID, event: MouseEvent) => {
    const box = event.currentTarget instanceof Element ? event.currentTarget.getBoundingClientRect() : undefined
    const spark: Spark = { id: uuid(), pet: id, x: event.clientX - (box?.left ?? 0), y: event.clientY - (box?.top ?? 0) }

    setSparks((current) => [...current, spark])
    timers.set(
      spark.id,
      setTimeout(() => {
        setSparks((current) => current.filter((entry) => entry.id !== spark.id))
        timers.delete(spark.id)
      }, 750),
    )
  }

  // One click pets, two clicks do a trick. The single-click action waits out the double-click window, so a fast second
  // click does not also fire the pet, which would restart the animation the trick just started.
  const click = (id: PetID, event: MouseEvent) => {
    const held = quiet.get(id)
    // A drag ends with a click on the same element; that release is a throw, not a boop.
    if (held !== undefined && performance.now() - held < 300) {
      quiet.delete(id)

      return
    }

    if (props.calm() || !props.tuning().reactions) return
    burst(id, event)
    const pending = clicks.get(id)

    if (pending) {
      clearTimeout(pending)
      clicks.delete(id)
      props.onInput(id, { type: "trick" })
      say(id, SAY.trick)

      return
    }

    clicks.set(
      id,
      setTimeout(() => {
        clicks.delete(id)
        props.onInput(id, { type: "pet" })
        say(id, SAY.petted)
      }, 220),
    )
  }

  const grab = (entry: Pet, event: PointerEvent) => {
    if (event.button !== 0) return
    const rect = layer?.getBoundingClientRect()

    if (!rect || rect.width === 0) return
    if (event.currentTarget instanceof Element) event.currentTarget.setPointerCapture(event.pointerId)
    carry = {
      id: entry.id,
      pointer: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      railX: entry.x,
      lift: entry.lift,
      width: rect.width,
      moved: false,
      lastX: event.clientX,
      lastY: event.clientY,
      lastAt: event.timeStamp,
      vx: 0,
      vy: 0,
    }
  }

  const move = (event: PointerEvent) => {
    if (!carry || carry.pointer !== event.pointerId) return
    const dx = event.clientX - carry.startX
    const dy = event.clientY - carry.startY

    if (!carry.moved) {
      if (Math.hypot(dx, dy) < DRAG_SLOP) return
      carry.moved = true
      setMenu(undefined)
      props.onInput(carry.id, { type: "grab" })
    }

    const spent = Math.max(1, event.timeStamp - carry.lastAt)
    carry.vx = ((event.clientX - carry.lastX) / spent) * 1000
    carry.vy = ((carry.lastY - event.clientY) / spent) * 1000
    carry.lastX = event.clientX
    carry.lastY = event.clientY
    carry.lastAt = event.timeStamp

    props.onInput(carry.id, {
      type: "carry",
      x: carry.railX + dx / carry.width,
      lift: carry.lift - dy,
    })
  }

  const release = (event: PointerEvent, thrown: boolean) => {
    if (!carry || carry.pointer !== event.pointerId) return
    const current = carry

    carry = undefined

    if (event.currentTarget instanceof Element && event.currentTarget.hasPointerCapture(event.pointerId))
      event.currentTarget.releasePointerCapture(event.pointerId)

    if (!current.moved) return

    quiet.set(current.id, performance.now())
    props.onInput(current.id, {
      type: "throw",
      // A flick is measured in pixels per second; a gentle release should barely leave the hand.
      vx: thrown ? (current.vx / current.width) * 0.55 : 0,
      vy: thrown ? current.vy * 0.45 : 0,
    })

    if (thrown) say(current.id, SAY.thrown)
  }

  return (
    <div
      ref={layer}
      data-component="ambience-pets"
      class="ambience-pets"
      classList={{ "ambience-pets-calm": props.calm() }}
      onPointerDown={(event) => {
        // A press inside the ring is a choice, not a dismissal; anything else closes it.
        if (event.target instanceof Element && event.target.closest(".ambience-pet-ring")) return
        setMenu(undefined)
      }}
    >
      <Index each={props.pets()}>
        {(live) => {
          // The roster order is fixed by `createPets`, so the id and the sprite never change for a slot; only the
          // position, mood and phase do, and those are read through `live()` so a tick repaints nothing else.
          const id = live().id
          const sprite = pet(id)
          const columns = sprite.grid[0]?.length ?? 1
          const colors = () => resolveSkin(id, props.skins()[id], props.tuning().colors[id])

          const frame = () => ({
            resting: resting(live().mode),
            happy: cheerful(live().mode),
            sad: distressed(live().mode),
          })

          return (
            <button
              type="button"
              class="ambience-pet"
              data-pet={id}
              data-mode={live().mode}
              data-phase={live().phase.type}
              data-trick={live().attempt % 4}
              style={{
                left: `${live().x * 100}%`,
                bottom: `${2 + live().lift}px`,
                "--pet-speed": `${props.tuning().speed}`,
              }}
              aria-label={language.t("ambience.pets.pet", { name: sprite.name })}
              onClick={(event) => click(id, event)}
              onPointerDown={(event) => grab(live(), event)}
              onPointerMove={move}
              onPointerUp={(event) => release(event, true)}
              onPointerCancel={(event) => release(event, false)}
              onContextMenu={(event) => {
                event.preventDefault()
                const box = event.currentTarget.getBoundingClientRect()
                setMenu({ id, x: box.left + box.width / 2, y: box.top + box.height / 2 })
              }}
            >
              <span class="ambience-pet-body" style={{ transform: `scaleX(${live().facing})` }}>
                <svg
                  viewBox={`0 0 ${columns} ${sprite.grid.length}`}
                  width={sprite.width}
                  height={(sprite.width * sprite.grid.length) / columns}
                  aria-hidden="true"
                >
                  <For each={sprite.grid}>
                    {(row, y) => (
                      <For each={row.split("")}>
                        {(cell, x) => (
                          <Show when={cell !== "."}>
                            <rect x={x()} y={y()} width={1} height={1} fill={cellColor(cell, colors())} />
                          </Show>
                        )}
                      </For>
                    )}
                  </For>
                </svg>
                <span
                  class="ambience-pet-face"
                  classList={{ "is-resting": frame().resting, "is-happy": frame().happy, "is-sad": frame().sad }}
                  style={{ "--pet-eye": colors().eye }}
                  aria-hidden="true"
                />
              </span>
              <Show when={speech()?.id === id}>
                <span class="ambience-pet-say" aria-hidden="true">
                  {language.t(speech()?.key ?? "ambience.pets.say.hello")}
                </span>
              </Show>
              <For each={sparks().filter((spark) => spark.pet === id)}>
                {(spark) => (
                  <span class="ambience-pet-spark" style={{ left: `${spark.x}px`, top: `${spark.y}px` }} />
                )}
              </For>
            </button>
          )
        }}
      </Index>

      <Show when={menu()}>
        {(current) => (
          <div
            class="ambience-pet-ring"
            role="menu"
            aria-label={language.t("ambience.pets.actions")}
            style={{ left: `${current().x}px`, top: `${current().y}px` }}
            onPointerLeave={() => setMenu(undefined)}
            onContextMenu={(event) => event.preventDefault()}
          >
            <For each={RING}>
              {(item, index) => {
                const angle = -Math.PI / 2 + (index() * Math.PI * 2) / RING.length
                const label = () => language.t(item.id === "sound" && props.muted() ? "ambience.pets.unmute" : item.label)

                return (
                  <button
                    type="button"
                    role="menuitem"
                    class="ambience-pet-ring-item"
                    style={{
                      left: `calc(50% + ${Math.cos(angle) * RING_RADIUS}px)`,
                      top: `calc(50% + ${Math.sin(angle) * RING_RADIUS}px)`,
                    }}
                    aria-label={label()}
                    title={label()}
                    onClick={() => {
                      const id = current().id

                      setMenu(undefined)

                      if (item.id === "boop") {
                        props.onInput(id, { type: "pet" })
                        say(id, SAY.petted)
                        return
                      }

                      if (item.id === "trick") {
                        props.onInput(id, { type: "trick" })
                        say(id, SAY.trick)
                        return
                      }

                      if (item.id === "sound") {
                        props.onMute(!props.muted())
                        return
                      }

                      props.onOpenSettings()
                    }}
                  >
                    <PixelGlyph rows={item.glyph} />
                  </button>
                )
              }}
            </For>
          </div>
        )}
      </Show>
    </div>
  )
}

/** One ring glyph, drawn on the same pixel grid as the companions so the actions speak the pets' own language. */
function PixelGlyph(props: { rows: readonly string[] }) {
  return (
    <svg viewBox={`0 0 7 ${props.rows.length}`} width="12" height="12" aria-hidden="true">
      <For each={props.rows}>
        {(row, y) => (
          <For each={row.split("")}>
            {(cell, x) => (
              <Show when={cell !== "."}>
                <rect x={x()} y={y()} width={1} height={1} fill="currentColor" />
              </Show>
            )}
          </For>
        )}
      </For>
    </svg>
  )
}

/** Every pet the roster offers, for the settings page to list. */
export const PET_CHOICES = PETS.map((entry) => ({ id: entry.id, name: entry.name, skins: entry.skins }))
