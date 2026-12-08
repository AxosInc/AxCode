export * as Remote from "./remote.js"

import { Schema } from "effect"
import { NonNegativeInt, optional } from "./schema.js"

/** The two transports, named as they are in config. */
export const BotType = Schema.Literals(["telegram", "discord"]).annotate({ identifier: "Remote.BotType" })
export type BotType = typeof BotType.Type

/** One configured bot as the server sees it. The token is deliberately absent. */
export const BotStatus = Schema.Struct({
  type: BotType,
  enabled: Schema.Boolean,
  allow: Schema.String.pipe(Schema.Array),
  running: Schema.Boolean.annotate({ description: "Whether this bot's poll loop is up." }),
  lastAt: NonNegativeInt.pipe(optional).annotate({ description: "Last message handled, in epoch milliseconds." }),
  error: Schema.String.pipe(optional).annotate({ description: "Why the loop stopped, without any credential." }),
}).annotate({ identifier: "Remote.BotStatus" })
export type BotStatus = typeof BotStatus.Type

export const Status = Schema.Struct({
  enabled: Schema.Boolean,
  running: Schema.Boolean,
  prefix: Schema.String,
  poll: Schema.String,
  bots: BotStatus.pipe(Schema.Array),
}).annotate({ identifier: "Remote.Status" })
export type Status = typeof Status.Type

/**
 * The commands a bot may run. A closed set: no shell, no config write, no automation creation, no arbitrary endpoint.
 *
 * The text a transport receives is parsed into one of these before anything else happens, so a new platform cannot
 * widen what a remote caller can do.
 */
export const Action = Schema.Union([
  Schema.Struct({ type: Schema.tag("status") }),
  Schema.Struct({ type: Schema.tag("sessions") }),
  Schema.Struct({ type: Schema.tag("jobs") }),
  Schema.Struct({ type: Schema.tag("usage") }),
  Schema.Struct({ type: Schema.tag("logs") }),
  Schema.Struct({ type: Schema.tag("diff") }),
  Schema.Struct({ type: Schema.tag("alerts") }),
  Schema.Struct({
    type: Schema.tag("prompt"),
    text: Schema.String.annotate({ description: "What to ask the agent." }),
    sessionID: Schema.String.pipe(optional).annotate({
      description: "Session to ask. Omitted creates one in the server's directory.",
    }),
  }),
  Schema.Struct({
    type: Schema.tag("wake"),
    sessionID: Schema.String.pipe(optional).annotate({
      description: "Session to resume. Omitted resumes the most recently updated one.",
    }),
  }),
  Schema.Struct({
    type: Schema.tag("run"),
    id: Schema.String.annotate({ description: "Heartbeat target id from `alerts` or `status`." }),
  }),
]).annotate({ identifier: "Remote.Action" })
export type Action = typeof Action.Type

/** The reply a bot sends back. `text` is already wrapped to the platform's message limit. */
export const Result = Schema.Struct({
  ok: Schema.Boolean,
  text: Schema.String,
}).annotate({ identifier: "Remote.Result" })
export type Result = typeof Result.Type
