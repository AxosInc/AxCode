export * as PlanMachine from "./machine.js"

import { Plan } from "@axcode/schema/plan"

/** Pure transitions for the session plan. No I/O, timers or clocks: every event carries its time. */
export type Event =
  | { readonly type: "submit"; readonly steps: ReadonlyArray<Plan.DraftStep>; readonly summary?: string; readonly now: number }
  | { readonly type: "edit"; readonly edit: Plan.Edit; readonly now: number }
  | { readonly type: "approve"; readonly now: number }
  | { readonly type: "begin"; readonly now: number }
  | { readonly type: "request-changes"; readonly feedback: string; readonly now: number }
  | { readonly type: "step-update"; readonly stepId: string; readonly status: Plan.StepStatus; readonly note?: string; readonly now: number }
  | { readonly type: "compact" }
  | { readonly type: "dispose"; readonly now: number }

export const initial = (): Plan.State => ({ phase: "idle", steps: [], revision: 0, updatedAt: 0 })

const draftSteps = (steps: ReadonlyArray<Plan.DraftStep>): Array<Plan.Step> =>
  steps.map((step, index) => ({
    id: `step-${index + 1}`,
    title: step.title,
    ...(step.detail === undefined ? {} : { detail: step.detail }),
    ...(step.files === undefined ? {} : { files: [...step.files] }),
    status: "pending",
  }))

function applyEdit(steps: ReadonlyArray<Plan.Step>, edit: Plan.Edit): Array<Plan.Step> {
  if (edit.kind === "add") {
    const max = steps.reduce((highest, step) => {
      const match = /^step-(\d+)$/.exec(step.id)
      return match ? Math.max(highest, Number(match[1])) : highest
    }, 0)
    const next: Plan.Step = {
      id: `step-${max + 1}`,
      title: edit.step.title,
      ...(edit.step.detail === undefined ? {} : { detail: edit.step.detail }),
      ...(edit.step.files === undefined ? {} : { files: [...edit.step.files] }),
      status: "pending",
    }
    const index = edit.index === undefined ? steps.length : Math.max(0, Math.min(steps.length, Math.trunc(edit.index)))
    return [...steps.slice(0, index), next, ...steps.slice(index)]
  }
  if (!steps.some((step) => step.id === edit.stepId)) return [...steps]
  if (edit.kind === "rename") return steps.map((step) => (step.id === edit.stepId ? { ...step, title: edit.title } : step))
  if (edit.kind === "note")
    return steps.map((step) => {
      if (step.id !== edit.stepId) return step
      const { note: _removed, ...rest } = step
      return edit.note === undefined ? rest : { ...rest, note: edit.note }
    })
  if (edit.kind === "remove") return steps.filter((step) => step.id !== edit.stepId)
  const from = steps.findIndex((step) => step.id === edit.stepId)
  const to = Math.max(0, Math.min(steps.length - 1, Math.trunc(edit.to)))
  if (from === to) return [...steps]
  const reordered = [...steps]
  const [moved] = reordered.splice(from, 1)
  reordered.splice(to, 0, moved)
  return reordered
}

/** Returns the same object when the event does not apply to the current phase. */
export function transition(state: Plan.State, event: Event): Plan.State {
  switch (event.type) {
    case "submit": {
      if (event.steps.length === 0) return state
      return {
        phase: "awaiting-approval",
        steps: draftSteps(event.steps),
        revision: state.revision + 1,
        ...(event.summary === undefined ? {} : { summary: event.summary }),
        updatedAt: event.now,
      }
    }
    case "edit": {
      if (state.phase !== "awaiting-approval" && state.phase !== "drafting") return state
      const steps = applyEdit(state.steps, event.edit)
      return { ...state, steps, updatedAt: event.now }
    }
    case "approve": {
      if (state.phase !== "awaiting-approval") return state
      return { ...state, phase: "approved", updatedAt: event.now }
    }
    case "begin": {
      if (state.phase !== "approved") return state
      return { ...state, phase: "building", updatedAt: event.now }
    }
    case "request-changes": {
      if (state.phase !== "awaiting-approval") return state
      return { ...state, phase: "drafting", feedback: event.feedback, updatedAt: event.now }
    }
    case "step-update": {
      if (state.phase !== "approved" && state.phase !== "building" && state.phase !== "done") return state
      const index = state.steps.findIndex((step) => step.id === event.stepId)
      if (index === -1) return state
      const steps = state.steps.map((step, at) =>
        at === index
          ? {
              ...step,
              status: event.status,
              ...(event.note === undefined ? {} : { note: event.note }),
            }
          : step,
      )
      const allDone = steps.every((step) => step.status === "done" || step.status === "skipped")
      const phase: Plan.Phase = allDone ? "done" : "building"
      return { ...state, phase, steps, updatedAt: event.now }
    }
    case "compact":
      return state
    case "dispose":
      return { ...initial(), revision: state.revision, updatedAt: event.now }
  }
}

export const applyPlan = (state: Plan.State, event: Event): Plan.State => transition(state, event)

/** Compact form injected into model context; survives compaction. */
export function render(state: Plan.State, mode: Plan.Mode): string {
  const lines: Array<string> = [`Session mode: ${mode}.`]
  if (state.phase === "awaiting-approval") {
    lines.push("A plan is waiting for the user's approval. Tools are read-only until it is approved.")
  } else if (mode === "plan") {
    lines.push("Plan mode is read-only: inspect the workspace, then submit ordered steps with the plan tool.")
  } else if (mode === "auto") {
    lines.push("Auto mode plans read-only first; once the user approves, building starts automatically.")
  } else if (state.phase === "building" || state.phase === "approved") {
    lines.push("The plan is approved. Build the steps in order and report progress with plan_update.")
  }
  if (state.steps.length > 0) {
    lines.push(`Plan revision ${state.revision} (phase: ${state.phase}):`)
    for (const step of state.steps) {
      const detail = step.detail ? ` — ${step.detail}` : ""
      const note = step.note ? ` (note: ${step.note})` : ""
      lines.push(`- [${step.status}] ${step.id}: ${step.title}${detail}${note}`)
    }
  }
  if (state.feedback) lines.push(`User change request: ${state.feedback}`)
  return lines.join("\n")
}

/** List of steps relevant to a subagent prompt: token overlap first, otherwise every open step. */
export function relevantSteps(state: Plan.State | undefined, prompt: string): Array<Plan.Step> {
  if (!state || state.steps.length === 0) return []
  const tokens = new Set(
    prompt
      .toLowerCase()
      .split(/[^a-z0-9_./-]+/)
      .filter((token) => token.length >= 3),
  )
  const scored = state.steps.map((step) => {
    const text = `${step.title} ${step.detail ?? ""} ${(step.files ?? []).join(" ")}`.toLowerCase()
    let score = 0
    for (const token of tokens) if (text.includes(token)) score += 1
    return { step, score }
  })
  const matched = scored.filter((item) => item.score > 0).map((item) => item.step)
  if (matched.length > 0) return matched
  return state.steps.filter((step) => step.status !== "done" && step.status !== "skipped")
}
