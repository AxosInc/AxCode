import { createEffect, createSignal, For, onCleanup, type Accessor } from "solid-js"
import { uuid } from "@axcode/util/uuid"
import type { EffectTuning } from "./contract"
import "./effects.css"

/** A ripple born at the caret, in the composer's own coordinates. */
interface Ripple {
  id: string
  x: number
  y: number
}

export interface ComposerEffectsProps {
  effects: Accessor<EffectTuning>
  calm: Accessor<boolean>
  /** True while a generation is running, which lights the ring. */
  active: Accessor<boolean>
  /** Increments on every keystroke. */
  keys: Accessor<number>
  /** Increments when a generation finishes successfully. */
  completed: Accessor<number>
  /** Where the caret is inside the composer box, for the ripple. */
  caret: () => { x: number; y: number }
}

/**
 * The tactile layer: a ripple per keystroke, a ring while the model works, and a burst on completion. The glass,
 * blur and accent dials are written to the composer wrapper as custom properties by the host.
 */
export function ComposerEffects(props: ComposerEffectsProps) {
  const [ripples, setRipples] = createSignal<Ripple[]>([])
  const [burst, setBurst] = createSignal(false)
  const timers = new Map<string, ReturnType<typeof setTimeout>>()
  let seenKeys = 0
  let seenCompleted = props.completed()

  onCleanup(() => {
    for (const timer of timers.values()) clearTimeout(timer)
  })

  const spawn = () => {
    if (props.calm() || !props.effects().ripples) return
    const at = props.caret()
    const ripple: Ripple = { id: uuid(), x: at.x, y: at.y }
    // A ripple lives for its animation only; the list never grows past the last few hundred milliseconds of typing.
    setRipples((current) => [...current.slice(-12), ripple])
    timers.set(
      ripple.id,
      setTimeout(() => {
        setRipples((current) => current.filter((entry) => entry.id !== ripple.id))
        timers.delete(ripple.id)
      }, 620),
    )
  }

  createEffect(() => {
    const count = props.keys()

    if (count === seenKeys) return
    seenKeys = count
    spawn()
  })

  createEffect(() => {
    const count = props.completed()

    if (count === seenCompleted) return
    seenCompleted = count

    if (props.calm() || !props.effects().bursts) return
    setBurst(true)
    timers.set(
      "burst",
      setTimeout(() => {
        setBurst(false)
        timers.delete("burst")
      }, 700),
    )
  })

  return (
    <span class="ambience-effects" aria-hidden="true">
      <For each={ripples()}>
        {(ripple) => <span class="ambience-ripple" style={{ left: `${ripple.x}px`, top: `${ripple.y}px` }} />}
      </For>
      <span
        class="ambience-glow"
        classList={{
          "is-active": props.active() && props.effects().glow && !props.calm(),
          "is-bursting": burst(),
        }}
      />
    </span>
  )
}
