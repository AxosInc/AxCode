export * as HeartbeatTools from "./heartbeat.js"

import { ToolFailure } from "@axcode/ai/effect"
import type { Context } from "@axcode/plugin/effect/plugin"
import { Heartbeat as HeartbeatSchema } from "@axcode/schema/heartbeat"
import { Effect, Schema } from "effect"
import { Heartbeat } from "../../heartbeat.js"
import { Environment } from "../../environment/index.js"

const AckInput = Schema.Struct({
  id: Schema.String.annotate({ description: "Alert id from heartbeat.status, heartbeat.list, or a heartbeat.alert line." }),
})

const AckOutput = Schema.Struct({
  id: Schema.String,
  acked: Schema.Boolean,
})

export const Plugin = {
  id: "opencode.tool.heartbeat",
  effect: Effect.fn("HeartbeatTools.Plugin")(function* (ctx: Context) {
    const environment = yield* Environment.Service
    // Heartbeat targets live at the server Location, like automations; a confined workspace has none.
    if (environment.id !== Environment.localID) return
    const heartbeat = yield* Heartbeat.Service
    const failure = (error: { readonly message: string }) => new ToolFailure({ message: error.message, error })

    yield* ctx.tool
      .transform((editor) => {
        editor.namespace({
          name: "heartbeat",
          description:
            "Inspect the local always-on heartbeat: what each target watches, when it last ran, and which alerts still need a person. A heartbeat stays quiet unless something actually needs attention.",
        })
        editor.add({
          name: "status",
          description:
            "The heartbeat as configured, joined with each target's automation and its most recent alert.",
          input: Schema.Struct({}),
          output: HeartbeatSchema.Status,
          options: { namespace: "heartbeat", codemode: { idempotent: true } },
          execute: () =>
            heartbeat.status.pipe(
              Effect.map((status) => ({ output: status, content: summary(status) })),
              Effect.orDie,
            ),
        })
        editor.add({
          name: "list",
          description: "Alerts in the bounded ring, newest first.",
          input: Schema.Struct({
            unackedOnly: Schema.Boolean.pipe(Schema.optional).annotate({
              description: "Only alerts nobody has acknowledged yet (default: false).",
            }),
          }),
          output: Schema.Struct({ alerts: HeartbeatSchema.Alert.pipe(Schema.Array) }),
          options: { namespace: "heartbeat", codemode: { idempotent: true } },
          execute: (input) =>
            heartbeat.alerts.pipe(
              Effect.map((alerts) => {
                const list = input.unackedOnly ? alerts.filter((alert) => !alert.acked) : alerts
                return {
                  output: { alerts: [...list] },
                  content:
                    list.length === 0
                      ? "No heartbeat alerts."
                      : list.map((alert) => `${alert.id} ${alert.target}: ${alert.summary}`).join("\n"),
                }
              }),
              Effect.orDie,
            ),
        })
        editor.add({
          name: "run",
          description:
            "Run one target's checks now. Returns whether anything needs attention, the one-line summary, and the alert digest. The automation calls this on its own schedule; call it yourself only when the user asks for a check right now.",
          input: Schema.Struct({
            id: HeartbeatSchema.ID.annotate({ description: "Target id from heartbeat.status." }),
          }),
          output: Heartbeat.CheckOutput,
          options: { namespace: "heartbeat", codemode: true },
          execute: (input) =>
            heartbeat.check(input.id).pipe(
              Effect.map((result) => ({
                output: result,
                content: `${result.attention ? "Needs attention" : "Quiet"}: ${result.summary}`,
              })),
              Effect.mapError(failure),
            ),
        })
        editor.add({
          name: "check",
          description:
            "Internal: the tool a seeded heartbeat automation calls to decide whether to speak. Records an alert when attention is needed.",
          input: Schema.Struct({
            id: HeartbeatSchema.ID.annotate({ description: "Target id." }),
          }),
          output: Heartbeat.CheckOutput,
          options: { namespace: "heartbeat", codemode: true },
          execute: (input) =>
            heartbeat.check(input.id).pipe(
              Effect.map((result) => ({
                output: result,
                content: `${result.attention ? "Needs attention" : "Quiet"}: ${result.summary}`,
              })),
              Effect.mapError(failure),
            ),
        })
        editor.add({
          name: "ack",
          description: "Acknowledge one alert so it stops counting as unread.",
          input: AckInput,
          output: AckOutput,
          options: { namespace: "heartbeat", codemode: true },
          execute: (input) =>
            heartbeat.ack(input.id).pipe(
              Effect.map((alert) => ({
                output: { id: input.id, acked: alert !== undefined },
                content: alert ? `Acknowledged ${input.id}.` : `No alert ${input.id}.`,
              })),
              Effect.orDie,
            ),
        })
      })
      .pipe(Effect.orDie)
  }),
}

function summary(status: HeartbeatSchema.Status) {
  if (status.targets.length === 0) return "No heartbeat targets configured."
  return [
    `Heartbeat ${status.enabled ? "on" : "off"}${status.every ? ` every ${status.every}` : ""}. ${status.unacked} unacknowledged alert${status.unacked === 1 ? "" : "s"}.`,
    ...status.targets.map((target) => {
      const next = target.nextDueAt ? ` next ${new Date(Number(target.nextDueAt)).toISOString()}` : ""
      const alert = target.lastAlert ? ` last alert: ${target.lastAlert.summary}` : ""
      return `${target.id}${target.enabled ? "" : " (disabled)"}:${next}${alert}`
    }),
  ].join("\n")
}
