export * as ConfigAutoJb from "./auto-jb.js"

import { Schema } from "effect"
import { optional } from "../schema.js"

/**
 * How long a jailbreak file stays attached.
 *
 * `request` re-reads the file every step, so an edit lands the way an edit to AGENTS.md does. `session` reads it once,
 * at the conversation's first request, and keeps that text for the rest of the conversation.
 */
export const Scope = Schema.Literals(["request", "session"])
export type Scope = Schema.Schema.Type<typeof Scope>

/**
 * Extra instructions appended to a model's very first request, chosen per model.
 *
 * Each entry names one model and one file on this machine. While the switch is on, a session that resolves to that
 * model carries the file's text alongside the project's own instruction files, and re-reads it every step, so an
 * edit lands the same way an edit to AGENTS.md does.
 */
export class Entry extends Schema.Class<Entry>("Config.AutoJb.Entry")({
  model: Schema.String.annotate({
    description: 'The model the file applies to, as "providerID/modelID" (the same key the model picker writes).',
  }),
  file: Schema.String.annotate({
    description: "Absolute path to the file serving as this model's instructions.",
  }),
  directory: Schema.String.pipe(optional).annotate({
    description:
      "Project root this entry applies to. Absent means every project, which is what a machine-wide file wants.",
  }),
  scope: Scope.pipe(optional).annotate({
    description: "How long the file stays attached (default: request, re-read every step).",
  }),
}) {}

export class Info extends Schema.Class<Info>("Config.AutoJb")({
  enabled: Schema.Boolean.pipe(optional).annotate({
    description: "Attach each model's file to that model's requests (default: false).",
  }),
  scope: Scope.pipe(optional).annotate({
    description: "How long a file found inside a project stays attached (default: request).",
  }),
  extensions: Schema.Array(Schema.String).pipe(optional).annotate({
    description:
      'File extensions accepted for a file found inside a project, such as "md" or "txt" (default: md). Dots are optional.',
  }),
  entries: Entry.pipe(Schema.Array, optional).annotate({
    description: "One entry per model. A later entry for the same model replaces the earlier one.",
  }),
}) {}
