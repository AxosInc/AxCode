import { Show } from "solid-js"
import type { JSX } from "solid-js"
import { Switch } from "@axcode/ui/switch"

// The pieces the old settings dialog shared between its sections: the control classes, the group card and the
// on/off row. They keep the same shape the warp page and the background picture page grew up with.
export const chip = (active: boolean) =>
  `px-4 py-2 rounded-xl text-13-regular transition-colors disabled:opacity-50 ${active ? "bg-v2-background-bg-accent text-v2-text-text-base" : "bg-v2-background-bg-layer-02 text-v2-text-text-muted hover:bg-v2-overlay-simple-overlay-hover"}`

export const field =
  "w-full px-3.5 py-2.5 rounded-xl text-13-regular bg-v2-background-bg-layer-02 text-v2-text-text-base border border-v2-border-border-muted focus:outline-none focus:border-v2-background-bg-accent"

// A bordered group with a title and one line saying what it does. Every tab uses it, so the dialog reads the same everywhere.
export function Card(props: { title: string; hint?: string; children: JSX.Element }) {
  return (
    <section class="group flex flex-col gap-4 rounded-2xl border border-v2-border-border-muted bg-v2-background-bg-layer-01 p-5 transition-colors hover:border-v2-border-border-base">
      <div class="flex flex-col gap-1">
        <h3 class="text-13-medium text-v2-text-text-base">{props.title}</h3>
        <Show when={props.hint}>
          <p class="text-12-regular leading-relaxed text-v2-text-text-faint">{props.hint}</p>
        </Show>
      </div>
      {props.children}
    </section>
  )
}

// One setting that is on or off: the words on the left, the switch on the right. Same shape for every boolean.
export function ToggleRow(props: { title: string; hint?: string; checked: boolean; onChange: (next: boolean) => void; disabled?: boolean }) {
  return (
    <div class="flex items-start justify-between gap-6 rounded-xl bg-v2-background-bg-layer-02 px-4 py-3">
      <div class="flex min-w-0 flex-col gap-0.5">
        <span class="text-13-medium text-v2-text-text-base">{props.title}</span>
        <Show when={props.hint}>
          <span class="text-12-regular leading-relaxed text-v2-text-text-faint">{props.hint}</span>
        </Show>
      </div>
      <div class="pt-0.5">
        <Switch checked={props.checked} disabled={props.disabled} hideLabel onChange={props.onChange}>
          {props.title}
        </Switch>
      </div>
    </div>
  )
}
