import { createEffect, For, on, onCleanup } from "solid-js"
import { createStore } from "solid-js/store"
import { prefersReducedMotion } from "@axcode/ui/motion"

// The About page scrambles the wordmark before it settles. It scrambles the brand's own letters now.
const target = ["J", "e", "C", "o", "d", "e"] as const

const choices = ["J", "e", "C", "o", "d", "j", "c"] as const

export function AnimatedWordmark(props: { active: boolean }) {
  const [state, setState] = createStore<{ letters: string[] }>({ letters: [...target] })
  const timers = new Set<ReturnType<typeof setTimeout>>()

  createEffect(
    on(
      () => props.active,
      (active) => {
        timers.forEach(clearTimeout)
        timers.clear()

        if (!active || prefersReducedMotion()) {
          setState("letters", [...target])

          return
        }

        const starts = target.map(() => choices[Math.floor(Math.random() * choices.length)])
        const settles = target.map(() => 6 + Math.floor(Math.random() * 8))
        const last = Math.max(...settles)
        setState("letters", starts)

        Array.from({ length: last }, (_, index) => index + 1).forEach((tick) => {
          const timer = setTimeout(() => {
            setState(
              "letters",
              target.map((letter, index) =>
                tick >= settles[index] ? letter : choices[Math.floor(Math.random() * choices.length)],
              ),
            )
            timers.delete(timer)
          }, tick * 75)

          timers.add(timer)
        })
      },
    ),
  )

  onCleanup(() => timers.forEach(clearTimeout))

  return (
    <svg class="settings-about-wordmark" viewBox="0 0 234 42" role="img" aria-label="AxCode">
      <For each={state.letters}>
        {(letter, index) => (
          <text
            x={index() * 39}
            y="34"
            font-size="36"
            font-weight="700"
            fill="currentColor"
            style={{ "font-family": "var(--font-family-text, ui-sans-serif, system-ui, sans-serif)" }}
          >
            {letter}
          </text>
        )}
      </For>
    </svg>
  )
}
