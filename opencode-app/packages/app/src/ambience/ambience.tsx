import { createEffect, createMemo, createSignal, on, onCleanup, onMount, Show, type Accessor } from "solid-js"
import { useNavigate } from "@solidjs/router"
import { useSettings } from "@/settings/model"
import { ComposerEffects } from "./effects"
import { EMPTY_FIELD } from "./weather"
import { OFF, transition, type State } from "./machine"
import { WeatherLayer } from "./particles"
import { createPets, RESPAWN, step as stepPets, transition as petTransition, type Pet, type Stage } from "./pets/machine"
import { PetsLayer, type PetInput } from "./pets/pets"
import type { PetID } from "./contract"
import "./ambience.css"

export interface ComposerAmbienceProps {
  /** True while the session's model is working, from the session data. */
  running?: Accessor<boolean>
}

/**
 * The whole playful surface: the weather above the composer, the companions on its rim, and the tactile effects on the
 * field itself. One host, because they share the caret, the typing rate and Calm Mode, and a second host would need a
 * second copy of all three.
 */
export function ComposerAmbience(props: ComposerAmbienceProps) {
  const settings = useSettings()
  const navigate = useNavigate()

  const enabled = createMemo(() => settings.ambience.enabled())
  const calm = createMemo(() => settings.ambience.calm())
  const weather = createMemo(() => settings.ambience.weather())
  const effects = createMemo(() => settings.ambience.effects())
  const tuning = createMemo(() => settings.pets.tuning())
  const petsOn = createMemo(() => tuning().enabled && tuning().chosen.length > 0)

  const running = () => (props.running ? props.running() : false)

  const [state, setState] = createSignal<State>(OFF)
  const [rate, setRate] = createSignal(0)
  const [keys, setKeys] = createSignal(0)
  const [completed, setCompleted] = createSignal(0)
  const [caret, setCaret] = createSignal<{ x: number; y: number } | undefined>()
  const [pets, setPets] = createSignal<readonly Pet[]>([])

  // The field the weather is drawn from: the live phase's, or an empty one while the play is off. Declared after
  // `state` because `createMemo` runs its body at once, and reading the signal before its declaration throws.
  const field = createMemo(() => {
    const current = state()

    return current.type === "live" ? current.field : EMPTY_FIELD
  })

  let host: HTMLDivElement | undefined
  // Typing speed and the generation clock are frame-local state: they never need to notify a reader of their own.
  let strokes: number[] = []
  let started = 0
  let previousRunning = false

  const box = () => host?.getBoundingClientRect()

  onMount(() => {
    let frame = 0
    let last = 0

    const paint = (now: number) => {
      frame = requestAnimationFrame(paint)
      const dt = last === 0 ? 0 : Math.min(0.1, (now - last) / 1000)
      last = now

      strokes = strokes.filter((at) => now - at < 1000)
      const next = strokes.length

      if (next !== rate()) setRate(next)

      const current = state()

      if (current.type !== "live") return

      if (running() && started === 0) started = now

      if (!running() && started !== 0) started = 0

      setState(
        transition(current, {
          type: "tick",
          dt,
          keys: next,
          roll: Math.random(),
        }, weather()),
      )

      if (props.running && props.running() !== previousRunning) {
        previousRunning = !!props.running()

        if (previousRunning) {
          setPets((current) =>
            current.map((pet) => petTransition(pet, { type: "work", running: true }, options())),
          )
        } else {
          setCompleted((count) => count + 1)
          setPets((current) => current.map((pet) => petTransition(pet, { type: "succeed" }, options())))
        }
      }

      // The line-up is stepped with the same delta the frame used, so its walk matches the frame rate exactly.
      if (dt > 0)
        setPets((current) =>
          stepPets(
            current,
            // Every companion draws its own roll and keeps its own dwell, so choices never land in lockstep.
            { type: "tick", dt, rolls: current.map(() => Math.random()) },
            options(),
          ),
        )
    }

    frame = requestAnimationFrame(paint)
    onCleanup(() => cancelAnimationFrame(frame))
  })

  // The companions live in host coordinates: x is a fraction of the composer's width and lift is pixels above its rim.
  // Turning that into the window around the host lets a throw cross the whole screen while the chatbox stays solid.
  const stage = (): Stage | undefined => {
    const rect = host?.getBoundingClientRect()

    if (!rect || rect.width <= 0) return undefined

    const padX = 12 / rect.width
    const padTop = 24

    return {
      minX: -rect.left / rect.width + padX,
      maxX: (window.innerWidth - rect.left) / rect.width - padX,
      ceiling: rect.top - 2 - padTop,
      floor: rect.top - 2 - window.innerHeight,
      boxHeight: rect.height + 2,
      explode: tuning().explode,
      respawn: RESPAWN,
      width: rect.width,
      trampolines: tuning().trampolines,
    }
  }

  const options = () => ({
    speed: 0.06 * tuning().speed,
    roaming: tuning().roaming,
    reactions: tuning().reactions,
    stage: stage(),
  })

  // The machine is the single owner of "is the play on", so enabling, disabling and Calm Mode are one event each.
  createEffect(() => {
    const on = enabled()
    const quiet = calm()
    setState((current) => transition(transition(current, { type: "enabled", enabled: on }, weather()), { type: "calm", calm: quiet }, weather()))

    if (typeof document !== "undefined") document.documentElement.dataset.ambienceCalm = on && quiet ? "true" : "false"
  })

  // A changed line-up rebuilds the companions; ids from an older build that no longer name a pet are dropped by
  // `createPets`. The effect runs once at mount, so this is also where the pets are first created.
  createEffect(on(() => tuning().chosen.join(","), () => setPets(createPets(tuning().chosen))))

  onMount(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return

      if (!isEditable(event.target)) return

      if (!enabled() || calm()) return

      strokes.push(performance.now())
      setKeys((count) => count + 1)
      setState((current) => transition(current, { type: "keys" }, weather()))

      if (petsOn()) setPets((current) => current.map((pet) => petTransition(pet, { type: "typing" }, options())))
    }

    const onPointer = (event: PointerEvent) => {
      const rect = box()

      if (!rect) return

      // Client coordinates go straight through: the weather layer works out where its own band is.
      const near = event.clientX >= rect.left - 60 && event.clientX <= rect.right + 60
      setCaret(near ? { x: event.clientX, y: event.clientY } : undefined)
    }

    const onLeave = () => setCaret(undefined)

    const onFocus = (event: FocusEvent) => {
      setState((current) => transition(current, { type: isEditable(event.target) ? "focus" : "blur" }, weather()))
    }

    window.addEventListener("keydown", onKey, true)
    window.addEventListener("pointermove", onPointer, { passive: true })
    window.addEventListener("pointerleave", onLeave, { passive: true })
    window.addEventListener("focusin", onFocus, true)
    window.addEventListener("focusout", onFocus, true)

    onCleanup(() => {
      window.removeEventListener("keydown", onKey, true)
      window.removeEventListener("pointermove", onPointer)
      window.removeEventListener("pointerleave", onLeave)
      window.removeEventListener("focusin", onFocus, true)
      window.removeEventListener("focusout", onFocus, true)
    })
  })

  // The generation clock feeds the storm's lightning, so a long turn flashes and a short one does not.
  createEffect(() => {
    if (!running()) return

    const timer = setInterval(() => {
      if (started === 0) return
      setState((current) => transition(current, { type: "running", seconds: (performance.now() - started) / 1000 }, weather()))
    }, 500)

    onCleanup(() => clearInterval(timer))
  })

  const input = (id: PetID, event: PetInput) => {
    setPets((current) =>
      current.map((pet) => (pet.id === id ? petTransition(pet, event, options()) : pet)),
    )
  }

  return (
    <Show when={enabled()}>
      <div
        ref={host}
        data-component="composer-ambience"
        class="ambience-host ambience-glass"
        classList={{ "ambience-host-calm": calm() }}
        style={{
          "--ambience-glass": `${effects().glass}`,
          "--ambience-blur": `${effects().blur}px`,
          "--ambience-accent": `${effects().accent}`,
          "--ambience-accent-color": "var(--v2-text-text-accent)",
          "--ambience-band": `${weather().band}px`,
        }}
        aria-hidden="true"
      >
        <Show when={state().type === "live"}>
          <WeatherLayer
            weather={weather}
            calm={calm}
            wind={() => field().gust + weather().wind}
            pile={() => field().pile}
            flash={() => field().flash}
            caret={caret}
          />
        </Show>
        <Show when={petsOn()}>
          <PetsLayer
            pets={pets}
            tuning={tuning}
            skins={() => settings.pets.skins()}
            calm={calm}
            muted={() => tuning().muted}
            trampolines={() => tuning().trampolines}
            onInput={input}
            onMute={(muted) => settings.pets.set({ muted })}
            onTrampolines={(trampolines) => settings.pets.set({ trampolines: trampolines.map((item) => ({ ...item })) })}
            onOpenSettings={() => void navigate("/settings?tab=pets")}
          />
        </Show>
        <ComposerEffects
          effects={effects}
          calm={calm}
          active={() => running() && state().type === "live"}
          keys={keys}
          completed={completed}
          caret={() => caret() ?? { x: 0, y: 0 }}
        />
      </div>
    </Show>
  )
}

/**
 * Whether the event landed on a field the user types into. `event.target` is an `EventTarget`, so this narrows with a
 * real check instead of an assertion.
 */
function isEditable(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) return false

  return target.tagName === "TEXTAREA" || target.tagName === "INPUT" || target.isContentEditable
}
