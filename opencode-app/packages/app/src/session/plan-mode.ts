import { Plan } from "@axcode/schema/plan"
import type { JsonValue, SessionMetadata } from "@axcode/client/promise"
import { Option, Schema } from "effect"

const decodeMode = Schema.decodeUnknownOption(Plan.Mode)

const decodeState = Schema.decodeUnknownOption(Plan.State)

const encodeState = Schema.encodeSync(Plan.State)

const toJson = (state: Plan.State): JsonValue => {
  // SAFETY: Schema.encodeSync validates Plan.State and emits plain JSON values.
  return JSON.parse(JSON.stringify(encodeState(state))) as JsonValue
}

const record = (metadata: SessionMetadata | undefined): SessionMetadata => ({ ...metadata })

const writeState = (metadata: SessionMetadata | undefined, state: Plan.State): SessionMetadata => ({
  ...record(metadata),
  [Plan.MetadataKey]: toJson(state),
})

export function readMode(metadata: SessionMetadata | undefined): Plan.Mode {
  return Option.getOrUndefined(decodeMode(metadata?.[Plan.ModeKey])) ?? "build"
}

export function readPlanState(metadata: SessionMetadata | undefined): Plan.State | undefined {
  return Option.getOrUndefined(decodeState(metadata?.[Plan.MetadataKey]))
}

export function modeTransition(metadata: SessionMetadata | undefined, mode: Plan.Mode, now: number): SessionMetadata {
  const base = record(metadata)
  base[Plan.ModeKey] = mode
  const state = readPlanState(metadata)

  if (mode === "build" && state?.phase === "awaiting-approval") {
    base[Plan.MetadataKey] = toJson({ ...state, phase: "building", updatedAt: now })
  }

  return base
}

export function approveTransition(metadata: SessionMetadata | undefined, now: number): SessionMetadata {
  const state = readPlanState(metadata)

  if (!state) return record(metadata)

  return {
    ...writeState(metadata, { ...state, phase: "building", updatedAt: now }),
    [Plan.ModeKey]: "build",
  }
}

export function changesTransition(metadata: SessionMetadata | undefined, feedback: string, now: number): SessionMetadata {
  const state = readPlanState(metadata)

  if (!state) return record(metadata)

  return writeState(metadata, { ...state, phase: "drafting", feedback, updatedAt: now })
}


type EditableStep = { -readonly [K in keyof Plan.Step]: Plan.Step[K] }

const applyEdit = (steps: ReadonlyArray<Plan.Step>, edit: Plan.Edit): Array<Plan.Step> => {
  if (edit.kind === "add") {
    const highest = steps.reduce((max, step) => {
      const match = /^step-(\d+)$/.exec(step.id)

      return match ? Math.max(max, Number(match[1])) : max
    }, 0)

    const next: EditableStep = { id: `step-${highest + 1}`, title: edit.step.title, status: "pending" }

    if (edit.step.detail !== undefined) next.detail = edit.step.detail

    if (edit.step.files !== undefined) next.files = [...edit.step.files]
    const at = edit.index === undefined ? steps.length : Math.max(0, Math.min(steps.length, Math.trunc(edit.index)))

    return [...steps.slice(0, at), next, ...steps.slice(at)]
  }

  if (!steps.some((step) => step.id === edit.stepId)) return [...steps]

  if (edit.kind === "rename") return steps.map((step) => (step.id === edit.stepId ? { ...step, title: edit.title } : step))

  if (edit.kind === "note") {
    return steps.map((step) => {
      if (step.id !== edit.stepId) return step
      const copy: EditableStep = { ...step }

      if (edit.note === undefined) delete copy.note
      else copy.note = edit.note

      return copy
    })
  }

  if (edit.kind === "remove") return steps.filter((step) => step.id !== edit.stepId)
  const from = steps.findIndex((step) => step.id === edit.stepId)
  const to = Math.max(0, Math.min(steps.length - 1, Math.trunc(edit.to)))

  if (from === to) return [...steps]
  const reordered = [...steps]
  const [moved] = reordered.splice(from, 1)
  reordered.splice(to, 0, moved)

  return reordered
}

export function editTransition(metadata: SessionMetadata | undefined, edit: Plan.Edit, now: number): SessionMetadata {
  const state = readPlanState(metadata)

  if (!state || (state.phase !== "awaiting-approval" && state.phase !== "drafting")) return record(metadata)

  return writeState(metadata, { ...state, steps: applyEdit(state.steps, edit), updatedAt: now })
}

export const APPROVE_PROMPT =
  "Plan approved. Begin building the steps in order. Mark each step with plan_update as you start and finish it."

export function phaseLabel(mode: Plan.Mode, state: Plan.State | undefined): "building" | "planning" | undefined {
  if (mode !== "auto") return undefined

  if (state?.phase === "approved" || state?.phase === "building" || state?.phase === "done") return "building"

  return "planning"
}
