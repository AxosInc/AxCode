export * as Heartbeat from "./heartbeat.js"

import { Schema } from "effect"
import { NonNegativeInt, optional } from "./schema.js"
import { SessionID } from "./session-id.js"

/** Stable slug for a heartbeat target, used in the automation name and the alert ring. */
export const ID = Schema.String.check(Schema.isPattern(/^[a-z0-9][a-z0-9_-]{0,63}$/)).pipe(
  Schema.brand("Heartbeat.ID"),
  Schema.annotate({ identifier: "Heartbeat.ID" }),
)
export type ID = typeof ID.Type

/** Which local signal a target looks at before it decides whether to speak. */
export const Check = Schema.Union([
  Schema.Struct({
    type: Schema.tag("file-changed"),
    path: Schema.String.annotate({ description: "File or directory to watch, relative to the target's directory." }),
    since: Schema.String.pipe(optional).annotate({
      description: 'Only report changes newer than this, as a duration such as "2 hours".',
    }),
  }),
  Schema.Struct({
    type: Schema.tag("git-status"),
    directory: Schema.String.pipe(optional).annotate({
      description: "Repository to inspect. Defaults to the target's directory.",
    }),
    cleanOnly: Schema.Boolean.pipe(optional).annotate({
      description: "Report only when the working tree has changes (default: true).",
    }),
  }),
  Schema.Struct({
    type: Schema.tag("log-tail"),
    path: Schema.String.annotate({ description: "Log file to read, relative to the target's directory." }),
    pattern: Schema.String.pipe(optional).annotate({
      description: "Regular expression a line must match to count as attention.",
    }),
    lines: NonNegativeInt.pipe(optional).annotate({ description: "How many trailing lines to read (default: 40)." }),
  }),
  Schema.Struct({
    type: Schema.tag("command-exit"),
    command: Schema.String.annotate({ description: "Command run with no shell interpretation." }),
    args: Schema.String.pipe(Schema.Array, optional).annotate({ description: "Arguments, passed literally." }),
    expect: Schema.Number.pipe(optional).annotate({
      description: "Exit code that means attention is needed (default: any non-zero).",
    }),
    timeout: NonNegativeInt.pipe(optional).annotate({ description: "Timeout in seconds (default: 20)." }),
  }),
]).pipe(Schema.toTaggedUnion("type"), Schema.annotate({ identifier: "Heartbeat.Check" }))
export type Check = typeof Check.Type

/** A quiet window: the target stays silent between `from` and `to`, both `HH:MM` in the target's zone. */
export const Window = Schema.Struct({
  from: Schema.String.check(Schema.isPattern(/^([01]\d|2[0-3]):[0-5]\d$/u)).annotate({
    description: "Start of the quiet window, as HH:MM.",
  }),
  to: Schema.String.check(Schema.isPattern(/^([01]\d|2[0-3]):[0-5]\d$/u)).annotate({
    description: "End of the quiet window, as HH:MM. May be earlier than `from` for a window past midnight.",
  }),
}).annotate({ identifier: "Heartbeat.Window" })
export type Window = typeof Window.Type

/** One heartbeat target, as stored in config and reported on the wire. */
export const Target = Schema.Struct({
  id: ID.annotate({ description: "Stable slug. Changing it renames the automation and starts the target over." }),
  name: Schema.String.pipe(optional).annotate({ description: "Label shown in lists (default: the id)." }),
  directory: Schema.String.pipe(optional).annotate({
    description: "Working directory for checks and the seeded automation.",
  }),
  prompt: Schema.String.pipe(optional).annotate({
    description: "Prompt sent to the target session when a check needs attention.",
  }),
  session: SessionID.pipe(optional).annotate({ description: "Session woken when a check needs attention." }),
  agent: Schema.String.pipe(optional).annotate({
    description: "Subagent started when a check needs attention, when no session is named.",
  }),
  checks: Check.pipe(Schema.Array, optional).annotate({ description: "Signals inspected on every run." }),
  quiet: Window.pipe(Schema.Array, optional).annotate({ description: "Windows the target never speaks in." }),
  enabled: Schema.Boolean.pipe(optional).annotate({ description: "Set false to keep the target but stop running it." }),
}).annotate({ identifier: "Heartbeat.Target" })
export type Target = typeof Target.Type

/** What a check decided, and why. `attention: false` means the target stays quiet. */
export const CheckResult = Schema.Struct({
  type: Schema.String,
  attention: Schema.Boolean,
  summary: Schema.String,
  detail: Schema.String.pipe(optional),
}).annotate({ identifier: "Heartbeat.CheckResult" })
export type CheckResult = typeof CheckResult.Type

/** What a check decided, and why. `attention: false` means the target stays quiet. */
export const CheckOutput = Schema.Struct({
  attention: Schema.Boolean,
  summary: Schema.String,
  prompt: Schema.String,
  digest: Schema.String,
  results: Schema.Array(CheckResult),
}).annotate({ identifier: "Heartbeat.CheckOutput" })
export type CheckOutput = typeof CheckOutput.Type

export const AlertKind = Schema.Literals(["check", "run", "error", "skipped"]).annotate({
  identifier: "Heartbeat.AlertKind",
})
export type AlertKind = typeof AlertKind.Type

/** One entry in the bounded alert ring. */
export const Alert = Schema.Struct({
  id: Schema.String.annotate({ description: "Alert id, stable for the target/digest pair inside the dedupe window." }),
  target: Schema.String.annotate({ description: "Target id that raised it." }),
  at: NonNegativeInt.annotate({ description: "When the alert was raised, in epoch milliseconds." }),
  kind: AlertKind,
  summary: Schema.String.annotate({ description: "One line a person can read on a phone." }),
  detail: Schema.String.pipe(optional),
  digest: Schema.String.annotate({ description: "Content digest used to suppress repeats." }),
  acked: Schema.Boolean.pipe(optional).annotate({ description: "True once acknowledged." }),
}).annotate({ identifier: "Heartbeat.Alert" })
export type Alert = typeof Alert.Type

/** A target as it stands right now, joined with the automation that carries it. */
export const TargetStatus = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  enabled: Schema.Boolean,
  automationID: Schema.String.pipe(optional).annotate({ description: "The automation seeded for this target." }),
  nextDueAt: NonNegativeInt.pipe(optional).annotate({ description: "Next run, in epoch milliseconds." }),
  lastRunAt: NonNegativeInt.pipe(optional).annotate({ description: "Last run, in epoch milliseconds." }),
  lastOutcome: Schema.String.pipe(optional).annotate({ description: "Outcome of the last run." }),
  lastAlert: Alert.pipe(optional),
}).annotate({ identifier: "Heartbeat.TargetStatus" })
export type TargetStatus = typeof TargetStatus.Type

/** The whole heartbeat surface: config, joined automation state, and the alert ring. */
export const Status = Schema.Struct({
  enabled: Schema.Boolean,
  every: Schema.String.pipe(optional),
  targets: TargetStatus.pipe(Schema.Array),
  alerts: Alert.pipe(Schema.Array),
  unacked: NonNegativeInt,
}).annotate({ identifier: "Heartbeat.Status" })
export type Status = typeof Status.Type
