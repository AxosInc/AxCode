import { For, Show, createEffect, createMemo, createSignal } from "solid-js"
import { useI18n } from "@axcode/ui/context/i18n"
import { Option, Schema } from "effect"
import "./plan-card.css"

type Step = { id: string; title: string; detail?: string; note?: string; status: string }

type PlanView = { phase: string; revision?: number; steps: Step[] }

type PlanMetadata = { readonly plan?: unknown }

type PlanInput = {
  readonly steps?: unknown
  readonly stepId?: unknown
  readonly status?: unknown
  readonly note?: unknown
}

const STATUSES = new Set(["pending", "in_progress", "done", "skipped", "blocked"])

const decodeSnapshot = Schema.decodeUnknownOption(
  Schema.Struct({
    phase: Schema.optional(Schema.String),
    revision: Schema.optional(Schema.Number),
    steps: Schema.optional(Schema.Array(Schema.Unknown)),
  }),
)

const decodeStep = Schema.decodeUnknownOption(
  Schema.Struct({
    id: Schema.String,
    title: Schema.String,
    status: Schema.String,
    detail: Schema.optional(Schema.String),
    note: Schema.optional(Schema.String),
  }),
)

const decodeDraftStep = Schema.decodeUnknownOption(
  Schema.Struct({ title: Schema.String, detail: Schema.optional(Schema.String) }),
)

const decodeInput = Schema.decodeUnknownOption(
  Schema.Struct({
    steps: Schema.optional(Schema.Array(Schema.Unknown)),
    stepId: Schema.optional(Schema.String),
    status: Schema.optional(Schema.String),
    note: Schema.optional(Schema.String),
  }),
)

/** Reads the plan snapshot a plan tool call stores in its metadata. Unknown shapes read as undefined. */
export function readPlanSnapshot(metadata: PlanMetadata, input?: PlanInput): PlanView | undefined {
  const parsed = Option.getOrUndefined(decodeSnapshot(metadata.plan))

  if (parsed) {
    const steps = (parsed.steps ?? []).flatMap((item): Step[] => {
      const step = Option.getOrUndefined(decodeStep(item))

      if (!step || !STATUSES.has(step.status)) return []

      const out: Step = { id: step.id, title: step.title, status: step.status }

      if (step.detail) out.detail = step.detail

      if (step.note) out.note = step.note

      return [out]
    })

    const view: PlanView = { phase: parsed.phase || "idle", steps }

    if (parsed.revision !== undefined) view.revision = parsed.revision

    return view
  }

  if (metadata.plan !== undefined) return undefined

  const draft = input ? Option.getOrUndefined(decodeInput(input)) : undefined

  if (!draft?.steps) return undefined

  const steps = draft.steps.flatMap((item, index): Step[] => {
    const step = Option.getOrUndefined(decodeDraftStep(item))

    if (!step) return []

    const out: Step = { id: `step-${index + 1}`, title: step.title, status: "pending" }

    if (step.detail) out.detail = step.detail

    return [out]
  })

  if (steps.length === 0) return undefined

  return { phase: "drafting", steps }
}

const GLYPHS = new Map<string, string>([
  ["done", "✓"],
  ["in_progress", "◐"],
  ["skipped", "–"],
  ["blocked", "!"],
  ["pending", "○"],
])

const glyph = (status: string) => GLYPHS.get(status) ?? "○"

/** Checklist card for a submitted plan: progress header, per-step states, collapses once everything is done. */
export function PlanCard(props: { plan: PlanView; title: string; progress: (done: number, total: number) => string }) {
  const i18n = useI18n()

  const doneCount = createMemo(
    () => props.plan.steps.filter((step) => step.status === "done" || step.status === "skipped").length,
  )

  const total = createMemo(() => props.plan.steps.length)
  const completed = createMemo(() => total() > 0 && doneCount() === total())
  const [open, setOpen] = createSignal(!completed())

  createEffect(() => {
    if (completed()) setOpen(false)
  })

  const percent = () => (total() === 0 ? 0 : Math.round((doneCount() / total()) * 100))

  return (
    <section
      data-component="plan-card"
      data-phase={props.plan.phase}
      data-complete={completed() ? "" : undefined}
      aria-label={props.title}
    >
      <button
        type="button"
        data-slot="plan-card-header"
        aria-expanded={open()}
        aria-label={open() ? i18n.t("plan.card.collapse") : i18n.t("plan.card.expand")}
        onClick={() => setOpen((value) => !value)}
      >
        <span data-slot="plan-card-title">{props.title}</span>
        <span data-slot="plan-card-count">{props.progress(doneCount(), total())}</span>
        <span data-slot="plan-card-bar" aria-hidden="true">
          <span data-slot="plan-card-bar-fill" style={{ width: `${percent()}%` }} />
        </span>
        <span data-slot="plan-card-chevron" data-open={open() ? "" : undefined} aria-hidden="true">
          <svg viewBox="0 0 16 16" fill="none">
            <path d="M4 6l4 4 4-4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </span>
      </button>
      <Show when={open()}>
        <ol data-slot="plan-card-steps">
          <For each={props.plan.steps}>
            {(step) => (
              <li data-slot="plan-card-step" data-status={step.status}>
                <span data-slot="plan-card-mark" aria-hidden="true">
                  {glyph(step.status)}
                </span>
                <span data-slot="plan-card-body">
                  <span data-slot="plan-card-step-title">{step.title}</span>
                  <Show when={step.detail}>
                    {(detail) => <span data-slot="plan-card-step-detail">{detail()}</span>}
                  </Show>
                  <Show when={step.note}>
                    {(note) => <span data-slot="plan-card-step-note">{note()}</span>}
                  </Show>
                </span>
              </li>
            )}
          </For>
        </ol>
      </Show>
    </section>
  )
}

/** One row for a plan_update call: which step moved to which state, with its note. */
export function PlanUpdateRow(props: { metadata: PlanMetadata; input: PlanInput }) {
  const i18n = useI18n()

  const parsed = createMemo(() => Option.getOrUndefined(decodeInput(props.input)))

  const step = createMemo(() => {
    const id = parsed()?.stepId
    const snapshot = readPlanSnapshot(props.metadata)

    return id ? snapshot?.steps.find((item) => item.id === id) : undefined
  })

  const status = createMemo(() => step()?.status ?? parsed()?.status ?? "pending")
  const note = createMemo(() => parsed()?.note ?? step()?.note)

  return (
    <div data-component="plan-update-row" data-status={status()}>
      <span data-slot="plan-update-glyph" aria-hidden="true">
        {glyph(status())}
      </span>
      <span data-slot="plan-update-text">
        <span data-slot="plan-update-title">{step()?.title ?? i18n.t("plan.card.updated")}</span>
        <Show when={note()}>
          {(value) => <span data-slot="plan-update-note">{value()}</span>}
        </Show>
      </span>
      <span data-slot="plan-update-status">{status()}</span>
    </div>
  )
}
