export * as Plan from "./plan.js"

import { Schema } from "effect"
import { optional } from "./schema.js"

/** Session-level execution mode. */
export const Mode = Schema.Literals(["build", "plan", "auto"]).annotate({ identifier: "Plan.Mode" })
export type Mode = typeof Mode.Type

/** Lifecycle of the session's current plan. */
export const Phase = Schema.Literals([
  "idle",
  "drafting",
  "awaiting-approval",
  "approved",
  "building",
  "done",
]).annotate({ identifier: "Plan.Phase" })
export type Phase = typeof Phase.Type

export const StepStatus = Schema.Literals(["pending", "in_progress", "done", "skipped", "blocked"]).annotate({
  identifier: "Plan.StepStatus",
})
export type StepStatus = typeof StepStatus.Type

export interface Step extends Schema.Schema.Type<typeof Step> {}
export const Step = Schema.Struct({
  id: Schema.String.annotate({ description: "Stable step id, for example step-1." }),
  title: Schema.String.annotate({ description: "Short step title." }),
  detail: optional(Schema.String).annotate({ description: "One-line detail of what the step does." }),
  files: optional(Schema.Array(Schema.String)).annotate({ description: "Files the step touches." }),
  status: StepStatus,
  note: optional(Schema.String).annotate({ description: "Optional note kept by the user or the worker." }),
}).annotate({ identifier: "Plan.Step" })

export interface DraftStep extends Schema.Schema.Type<typeof DraftStep> {}
export const DraftStep = Schema.Struct({
  title: Schema.String.annotate({ description: "Short step title." }),
  detail: optional(Schema.String).annotate({ description: "One-line detail of what the step does." }),
  files: optional(Schema.Array(Schema.String)).annotate({ description: "Files the step touches." }),
}).annotate({ identifier: "Plan.DraftStep" })

/** User edits allowed while a plan waits for approval. */
export type Edit =
  | { readonly kind: "rename"; readonly stepId: string; readonly title: string }
  | { readonly kind: "move"; readonly stepId: string; readonly to: number }
  | { readonly kind: "remove"; readonly stepId: string }
  | { readonly kind: "note"; readonly stepId: string; readonly note?: string }
  | { readonly kind: "add"; readonly step: DraftStep; readonly index?: number }

export const Edit = Schema.Union([
  Schema.Struct({ kind: Schema.Literal("rename"), stepId: Schema.String, title: Schema.String }),
  Schema.Struct({ kind: Schema.Literal("move"), stepId: Schema.String, to: Schema.Number }),
  Schema.Struct({ kind: Schema.Literal("remove"), stepId: Schema.String }),
  Schema.Struct({ kind: Schema.Literal("note"), stepId: Schema.String, note: optional(Schema.String) }),
  Schema.Struct({
    kind: Schema.Literal("add"),
    step: DraftStep,
    index: optional(Schema.Number),
  }),
]).annotate({ identifier: "Plan.Edit" })

export interface State extends Schema.Schema.Type<typeof State> {}
export const State = Schema.Struct({
  phase: Phase,
  steps: Schema.Array(Step),
  revision: Schema.Number.annotate({ description: "Incremented on every submitted plan." }),
  summary: optional(Schema.String),
  feedback: optional(Schema.String).annotate({ description: "Latest change request from the user." }),
  updatedAt: Schema.Number.annotate({ description: "Epoch milliseconds of the last transition." }),
}).annotate({ identifier: "Plan.State" })

/** Actions the host may apply to a session's plan. */
export type Action =
  | { readonly type: "mode"; readonly mode: Mode }
  | { readonly type: "approve" }
  | { readonly type: "start" }
  | { readonly type: "request-changes"; readonly feedback: string }
  | { readonly type: "edit"; readonly edit: Edit }
  | {
      readonly type: "step-update"
      readonly stepId: string
      readonly status: StepStatus
      readonly note?: string
    }
  | { readonly type: "dispose" }

export const Action = Schema.Union([
  Schema.Struct({ type: Schema.Literal("mode"), mode: Mode }),
  Schema.Struct({ type: Schema.Literal("approve") }),
  Schema.Struct({ type: Schema.Literal("start") }),
  Schema.Struct({ type: Schema.Literal("request-changes"), feedback: Schema.String }),
  Schema.Struct({ type: Schema.Literal("edit"), edit: Edit }),
  Schema.Struct({
    type: Schema.Literal("step-update"),
    stepId: Schema.String,
    status: StepStatus,
    note: optional(Schema.String),
  }),
  Schema.Struct({ type: Schema.Literal("dispose") }),
]).annotate({ identifier: "Plan.Action" })

export interface Snapshot extends Schema.Schema.Type<typeof Snapshot> {}
export const Snapshot = Schema.Struct({
  mode: Mode,
  state: State,
}).annotate({ identifier: "Plan.Snapshot" })

/** Session metadata key holding the plan state. */
export const MetadataKey = "axcode.plan" as const
/** Session metadata key holding the execution mode. */
export const ModeKey = "axcode.mode" as const
/** Session metadata key holding a per-subagent tool allowlist. */
export const AllowKey = "axcode.subagent.allow" as const
