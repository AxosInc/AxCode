import { For, Show, createSignal } from "solid-js"
import { Button } from "@axcode/ui/button"
import type { Plan } from "@axcode/schema/plan"
import { useLanguage } from "@/runtime/i18n/language"

const statusMark = (status: Plan.StepStatus): string =>
  ({ done: "✓", in_progress: "◐", skipped: "–", blocked: "!", pending: "○" })[status]

/** Approval gate above the composer while a plan waits at the gate: edit steps, approve, or send change requests back. */
export function PlanGate(props: {
  state: Plan.State
  busy?: boolean
  onApprove: () => void
  onRequestChanges: (feedback: string) => void
  onEdit: (edit: Plan.Edit) => void
}) {
  const language = useLanguage()
  const [editing, setEditing] = createSignal(false)
  const [feedback, setFeedback] = createSignal("")
  const [renaming, setRenaming] = createSignal<string>()
  const [renameText, setRenameText] = createSignal("")
  const [noting, setNoting] = createSignal<string>()
  const [noteText, setNoteText] = createSignal("")
  const [newTitle, setNewTitle] = createSignal("")

  const startRename = (step: Plan.Step) => {
    setRenaming(step.id)
    setRenameText(step.title)
  }

  const commitRename = (step: Plan.Step) => {
    const title = renameText().trim()

    if (title && title !== step.title) props.onEdit({ kind: "rename", stepId: step.id, title })
    setRenaming(undefined)
  }

  const startNote = (step: Plan.Step) => {
    setNoting(step.id)
    setNoteText(step.note ?? "")
  }

  const commitNote = (step: Plan.Step) => {
    const note = noteText().trim()
    props.onEdit({ kind: "note", stepId: step.id, note: note || undefined })
    setNoting(undefined)
  }

  const addStep = () => {
    const title = newTitle().trim()

    if (!title) return
    props.onEdit({ kind: "add", step: { title } })
    setNewTitle("")
  }

  const submit = () => {
    const text = feedback().trim()

    if (!text) return
    props.onRequestChanges(text)
    setFeedback("")
    setEditing(false)
  }

  return (
    <section
      data-component="plan-gate"
      aria-label={language.t("plan.gate.title")}
      class="mx-auto mb-2 w-full overflow-hidden rounded-xl border border-v2-border-border-base bg-v2-background-bg-base shadow-[var(--v2-elevation-raised)]"
    >
      <header class="flex items-center justify-between gap-3 border-b border-v2-border-border-muted px-3 py-2">
        <span class="text-[13px] font-medium leading-[16px] text-v2-text-text-base">{language.t("plan.gate.title")}</span>
        <span class="text-[12px] leading-[16px] text-v2-text-text-faint">
          {language.t("plan.gate.steps", { count: props.state.steps.length })}
        </span>
      </header>
      <ol class="max-h-64 overflow-y-auto px-3 py-2" data-scrollable>
        <For each={props.state.steps}>
          {(step, index) => (
            <li
              class="group flex items-start gap-2 py-1 text-[13px] leading-[16px] text-v2-text-text-base"
              data-slot="plan-gate-step"
              data-step={step.id}
            >
              <span aria-hidden="true" class="w-3 shrink-0 text-center text-v2-text-text-faint">
                {statusMark(step.status)}
              </span>
              <div class="min-w-0 flex-1">
                <Show
                  when={renaming() === step.id}
                  fallback={
                    <button
                      type="button"
                      data-slot="plan-gate-step-title"
                      aria-label={language.t("plan.gate.rename")}
                      class="text-start font-medium hover:underline"
                      onClick={() => startRename(step)}
                    >
                      {step.title}
                    </button>
                  }
                >
                  <input
                    data-slot="plan-gate-rename"
                    aria-label={language.t("plan.gate.rename")}
                    class="w-full rounded-md border border-v2-border-border-base bg-v2-background-bg-base px-1.5 py-0.5 text-[13px] leading-[16px] text-v2-text-text-base focus:outline-none focus-visible:outline-2 focus-visible:outline-v2-border-border-focus"
                    value={renameText()}
                    ref={(input) => queueMicrotask(() => input.select())}
                    onInput={(event) => setRenameText(event.currentTarget.value)}
                    onBlur={() => commitRename(step)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") {
                        event.preventDefault()
                        commitRename(step)
                      }

                      if (event.key === "Escape") setRenaming(undefined)
                    }}
                  />
                </Show>
                <Show when={step.detail}>
                  {(detail) => <span class="text-v2-text-text-muted"> — {detail()}</span>}
                </Show>
                <Show when={noting() === step.id}>
                  <input
                    data-slot="plan-gate-note-input"
                    aria-label={language.t("plan.gate.note")}
                    placeholder={language.t("plan.gate.notePlaceholder")}
                    class="mt-1 w-full rounded-md border border-v2-border-border-base bg-v2-background-bg-base px-1.5 py-0.5 text-[12px] leading-[16px] text-v2-text-text-base focus:outline-none focus-visible:outline-2 focus-visible:outline-v2-border-border-focus"
                    value={noteText()}
                    ref={(input) => queueMicrotask(() => input.focus())}
                    onInput={(event) => setNoteText(event.currentTarget.value)}
                    onBlur={() => commitNote(step)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") {
                        event.preventDefault()
                        commitNote(step)
                      }

                      if (event.key === "Escape") setNoting(undefined)
                    }}
                  />
                </Show>
                <Show when={step.note && noting() !== step.id}>
                  {(note) => <span class="ms-1 text-[12px] italic text-v2-text-text-faint">({note()})</span>}
                </Show>
              </div>
              <div class="flex shrink-0 items-center gap-0.5 opacity-60 group-hover:opacity-100 group-focus-within:opacity-100">
                <button
                  type="button"
                  class="size-5 rounded-md text-[12px] text-v2-text-text-muted hover:bg-v2-background-bg-layer-02 hover:text-v2-text-text-base disabled:opacity-30"
                  aria-label={language.t("plan.gate.moveUp")}
                  disabled={props.busy || index() === 0}
                  onClick={() => props.onEdit({ kind: "move", stepId: step.id, to: index() - 1 })}
                >
                  ↑
                </button>
                <button
                  type="button"
                  class="size-5 rounded-md text-[12px] text-v2-text-text-muted hover:bg-v2-background-bg-layer-02 hover:text-v2-text-text-base disabled:opacity-30"
                  aria-label={language.t("plan.gate.moveDown")}
                  disabled={props.busy || index() === props.state.steps.length - 1}
                  onClick={() => props.onEdit({ kind: "move", stepId: step.id, to: index() + 1 })}
                >
                  ↓
                </button>
                <button
                  type="button"
                  class="size-5 rounded-md text-[12px] text-v2-text-text-muted hover:bg-v2-background-bg-layer-02 hover:text-v2-text-text-base"
                  aria-label={language.t("plan.gate.note")}
                  disabled={props.busy}
                  onClick={() => startNote(step)}
                >
                  ✎
                </button>
                <button
                  type="button"
                  class="size-5 rounded-md text-[12px] text-v2-text-text-muted hover:bg-v2-background-bg-layer-02 hover:text-v2-state-fg-danger disabled:opacity-30"
                  aria-label={language.t("plan.gate.delete")}
                  disabled={props.busy || props.state.steps.length <= 1}
                  onClick={() => props.onEdit({ kind: "remove", stepId: step.id })}
                >
                  ×
                </button>
              </div>
            </li>
          )}
        </For>
      </ol>
      <div class="flex items-center gap-2 border-t border-v2-border-border-muted px-3 py-2">
        <input
          data-slot="plan-gate-add-step"
          aria-label={language.t("plan.gate.addStep")}
          placeholder={language.t("plan.gate.addStepPlaceholder")}
          class="min-w-0 flex-1 rounded-md border border-v2-border-border-muted bg-v2-background-bg-base px-2 py-1 text-[12px] leading-[16px] text-v2-text-text-base focus:outline-none focus-visible:outline-2 focus-visible:outline-v2-border-border-focus"
          value={newTitle()}
          onInput={(event) => setNewTitle(event.currentTarget.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault()
              addStep()
            }
          }}
        />
        <Button
          type="button"
          variant="ghost-muted"
          size="normal"
          class="h-7 px-2.5"
          disabled={props.busy || !newTitle().trim()}
          onClick={addStep}
        >
          {language.t("plan.gate.addStep")}
        </Button>
      </div>
      <Show when={editing()}>
        <div class="border-t border-v2-border-border-muted px-3 py-2">
          <textarea
            data-slot="plan-gate-feedback"
            class="min-h-16 w-full resize-y rounded-lg border border-v2-border-border-base bg-v2-background-bg-base px-2 py-1.5 text-[13px] leading-[18px] text-v2-text-text-base focus:outline-none focus-visible:outline-2 focus-visible:outline-v2-border-border-focus"
            aria-label={language.t("plan.gate.feedback.label")}
            placeholder={language.t("plan.gate.feedback.placeholder")}
            value={feedback()}
            onInput={(event) => setFeedback(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
                event.preventDefault()
                submit()
              }
            }}
          />
        </div>
      </Show>
      <footer class="flex items-center justify-end gap-2 border-t border-v2-border-border-muted px-3 py-2">
        <Show
          when={editing()}
          fallback={
            <Button
              type="button"
              variant="ghost-muted"
              size="normal"
              data-slot="plan-gate-request-changes"
              class="h-7 px-2.5"
              disabled={props.busy}
              onClick={() => setEditing(true)}
            >
              {language.t("plan.gate.requestChanges")}
            </Button>
          }
        >
          <Button
            type="button"
            variant="ghost-muted"
            size="normal"
            class="h-7 px-2.5"
            onClick={() => {
              setEditing(false)
              setFeedback("")
            }}
          >
            {language.t("plan.gate.cancel")}
          </Button>
          <Button
            type="button"
            variant="submit"
            size="normal"
            data-slot="plan-gate-send-changes"
            class="h-7 px-2.5"
            disabled={props.busy || !feedback().trim()}
            onClick={submit}
          >
            {language.t("plan.gate.sendChanges")}
          </Button>
        </Show>
        <Show when={!editing()}>
          <Button
            type="button"
            variant="submit"
            size="normal"
            data-slot="plan-gate-approve"
            class="h-7 px-2.5"
            disabled={props.busy}
            onClick={props.onApprove}
          >
            {language.t("plan.gate.approve")}
          </Button>
        </Show>
      </footer>
    </section>
  )
}
