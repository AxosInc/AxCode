import { For } from "solid-js"
import { Icon } from "@axcode/ui/icon"
import { useLanguage } from "@/runtime/i18n/language"
import type { Plan } from "@axcode/schema/plan"
import "./mode-switch.css"

const modes: readonly Plan.Mode[] = ["build", "plan", "auto"]

const DETENT_PX = 28

function HammerGlyph() {
  return (
    <svg data-slot="mode-switch-hammer" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M9.2 2.6l4.2 4.2-.1.1-1.6 1.6-.1-.1-1.1 1.1.1.1-4.6 4.6-2.3-.1-.1-2.3 4.6-4.6.1.1 1.1-1.1-.1-.1 1.6-1.6z"
        stroke="currentColor"
        stroke-width="1.3"
        stroke-linejoin="round"
      />
      <path d="M4.6 8.8l2.6 2.6" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
    </svg>
  )
}

function AutoGlyph() {
  return (
    <svg data-slot="mode-switch-auto" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M9.1 1.9L3.8 8.9h3.7l-.7 5.2 5.4-7.1H8.6l.5-5.1z"
        stroke="currentColor"
        stroke-width="1.3"
        stroke-linejoin="round"
        stroke-linecap="round"
      />
    </svg>
  )
}

function ModeGlyph(props: { mode: Plan.Mode }) {
  if (props.mode === "build") return <HammerGlyph />
  if (props.mode === "plan") return <Icon name="magnifying-glass" size="small" />
  return <AutoGlyph />
}

/** Compact three-detent icon lever: hammer for Build, magnifier for Plan, bolt for Auto. */
export function ModeSwitch(props: {
  mode: Plan.Mode
  onChange: (mode: Plan.Mode) => void
  label: string
  disabled?: boolean
}) {
  const language = useLanguage()
  const index = () => Math.max(0, modes.indexOf(props.mode))

  return (
    <div
      data-component="plan-mode-switch"
      data-mode={props.mode}
      role="radiogroup"
      aria-label={props.label}
      class="shrink-0"
    >
      <span data-slot="mode-switch-track">
        <span
          data-slot="mode-switch-nub"
          aria-hidden="true"
          style={{ transform: `translateX(${index() * DETENT_PX}px)` }}
        />
        <For each={modes}>
          {(mode) => (
            <button
              type="button"
              role="radio"
              aria-checked={props.mode === mode}
              aria-label={language.t(`composer.mode.${mode}`)}
              title={language.t(`composer.mode.${mode}`)}
              data-mode={mode}
              data-active={props.mode === mode ? "" : undefined}
              disabled={props.disabled}
              onMouseDown={(event: MouseEvent) => event.preventDefault()}
              onClick={() => props.mode !== mode && props.onChange(mode)}
            >
              <span data-slot="mode-switch-glyph">
                <ModeGlyph mode={mode} />
              </span>
            </button>
          )}
        </For>
      </span>
    </div>
  )
}
