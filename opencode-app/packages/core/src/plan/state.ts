export * as PlanState from "./state.js"

import { Plan } from "@axcode/schema/plan"
import { Option, Schema } from "effect"

export const empty = (): Plan.State => ({ phase: "idle", steps: [], revision: 0, updatedAt: 0 })

const decodeState = Schema.decodeUnknownOption(Plan.State)
const encodeState = Schema.encodeSync(Plan.State)

export function read(metadata: Readonly<Record<string, unknown>> | undefined): Plan.State | undefined {
  const raw = metadata?.[Plan.MetadataKey]
  if (raw === undefined) return undefined
  return Option.getOrUndefined(decodeState(raw))
}

export const ModeSchema = Plan.Mode
const decodeMode = Schema.decodeUnknownOption(Plan.Mode)

export function readMode(metadata: Readonly<Record<string, unknown>> | undefined): Plan.Mode {
  return Option.getOrUndefined(decodeMode(metadata?.[Plan.ModeKey])) ?? "build"
}

export function readAllow(metadata: Readonly<Record<string, unknown>> | undefined): ReadonlyArray<string> | undefined {
  const raw = metadata?.[Plan.AllowKey]
  if (!Array.isArray(raw)) return undefined
  return raw.filter((item): item is string => typeof item === "string")
}

export const encode = (state: Plan.State): Schema.Json => encodeState(state)

export const withState = (
  metadata: Readonly<Record<string, unknown>> | undefined,
  state: Plan.State,
): Record<string, Schema.Json> => ({
  ...((metadata ?? {}) as Record<string, Schema.Json>),
  [Plan.MetadataKey]: encode(state),
})

export const withMode = (
  metadata: Readonly<Record<string, unknown>> | undefined,
  mode: Plan.Mode,
): Record<string, Schema.Json> => ({
  ...((metadata ?? {}) as Record<string, Schema.Json>),
  [Plan.ModeKey]: mode,
})

/** A session is read-only in Plan mode, during Auto before approval, or while any plan waits at the gate. */
export function readonly(mode: Plan.Mode, state: Plan.State | undefined): boolean {
  if (mode === "plan") return true
  if (state?.phase === "awaiting-approval") return true
  if (mode === "auto") return state?.phase !== "approved" && state?.phase !== "building" && state?.phase !== "done"
  return false
}

export const READONLY_TOOLS: ReadonlySet<string> = new Set([
  "read",
  "glob",
  "grep",
  "lsp",
  "todowrite",
  "plan",
  "plan_update",
  "question",
  "skill",
  "subagent",
  "webfetch",
  "websearch",
  "opencode.session.list",
  "opencode.session.get",
  "opencode.session.messages",
  "opencode.session.search",
])
