export * as Panel from "./panel.js"

import { Schema } from "effect"
import { optional } from "./schema.js"

/** Where the panel is listening, and how it is guarded. */
export const Status = Schema.Struct({
  enabled: Schema.Boolean.annotate({ description: "Whether the panel listener should run." }),
  running: Schema.Boolean.annotate({ description: "Whether the listener answered on its last start attempt." }),
  host: Schema.String,
  port: Schema.Number,
  pinSet: Schema.Boolean.annotate({ description: "Whether a PIN is configured. A wildcard bind needs one." }),
  readOnly: Schema.Boolean,
  directory: Schema.String,
  url: Schema.String.pipe(optional).annotate({ description: "Address a device can open, once the listener is up." }),
  error: Schema.String.pipe(optional).annotate({ description: "Why the listener is not running, when it is not." }),
}).annotate({ identifier: "Panel.Status" })
export type Status = typeof Status.Type

/** One session row the panel lists. */
export const Session = Schema.Struct({
  id: Schema.String,
  title: Schema.String.pipe(optional),
  updated: Schema.Number.pipe(optional),
  running: Schema.Boolean,
}).annotate({ identifier: "Panel.Session" })
export type Session = typeof Session.Type

/** One automation row the panel lists. */
export const Automation = Schema.Struct({
  id: Schema.String,
  name: Schema.String.pipe(optional),
  enabled: Schema.Boolean,
  nextRunAt: Schema.Number.pipe(optional),
  lastOutcome: Schema.String.pipe(optional),
}).annotate({ identifier: "Panel.Automation" })
export type Automation = typeof Automation.Type

/** One heartbeat alert, as the ring holds it. */
export const Alert = Schema.Struct({
  id: Schema.String,
  target: Schema.String,
  summary: Schema.String,
  at: Schema.Number,
  acked: Schema.Boolean,
}).annotate({ identifier: "Panel.Alert" })
export type Alert = typeof Alert.Type

/** Everything the panel shows in one answer, so a phone redraws from one response. */
export const State = Schema.Struct({
  directory: Schema.String,
  readOnly: Schema.Boolean,
  sessions: Session.pipe(Schema.Array),
  automations: Automation.pipe(Schema.Array),
  alerts: Alert.pipe(Schema.Array),
  unacked: Schema.Number,
  at: Schema.Number.annotate({ description: "When the state was read, in epoch milliseconds." }),
  errors: Schema.String.pipe(Schema.Array).annotate({ description: "Reads that failed, one line each." }),
}).annotate({ identifier: "Panel.State" })
export type State = typeof State.Type

/** The actions the panel may take. A closed set: no shell, no automation creation, no config writes. */
export const Action = Schema.Union([
  Schema.Struct({ type: Schema.tag("automation.pause"), id: Schema.String }),
  Schema.Struct({ type: Schema.tag("automation.resume"), id: Schema.String }),
  Schema.Struct({ type: Schema.tag("heartbeat.run"), id: Schema.String }),
  Schema.Struct({ type: Schema.tag("heartbeat.ack"), id: Schema.String }),
]).annotate({ identifier: "Panel.Action" })
export type Action = typeof Action.Type

/** What an action or prompt did. */
export const Result = Schema.Struct({
  ok: Schema.Boolean,
  message: Schema.String.pipe(optional),
  sessionID: Schema.String.pipe(optional).annotate({ description: "Session a prompt was admitted into." }),
}).annotate({ identifier: "Panel.Result" })
export type Result = typeof Result.Type

/** The panel's own view of its configuration, for the settings card and CLI. */
export const Config = Schema.Struct({
  enabled: Schema.Boolean,
  host: Schema.String,
  port: Schema.Number,
  pinSet: Schema.Boolean,
  readOnly: Schema.Boolean,
  directory: Schema.String,
}).annotate({ identifier: "Panel.Config" })
export type Config = typeof Config.Type

/** The writable half of the configuration. The PIN is rotated through its own route. */
export const ConfigPatch = Schema.Struct({
  enabled: Schema.Boolean.pipe(optional),
  host: Schema.String.pipe(optional),
  port: Schema.Number.pipe(optional),
  readOnly: Schema.Boolean.pipe(optional),
  directory: Schema.String.pipe(optional),
}).annotate({ identifier: "Panel.ConfigPatch" })
export type ConfigPatch = typeof ConfigPatch.Type
