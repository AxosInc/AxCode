export * as Heartbeat from "./heartbeat.js"

import { Automation } from "@axcode/schema/automation"
import { Heartbeat as HeartbeatSchema } from "@axcode/schema/heartbeat"
import { ConfigHeartbeat } from "@axcode/schema/config/heartbeat"
import { makeLocationNode } from "@axcode/util/effect/app-node"
import { Clock, Context, DateTime, Effect, Layer, Option, Schema } from "effect"
import type { Entry } from "@axcode/schema/config"
import { Automation as AutomationService } from "./automation.js"
import { Config } from "./config.js"
import { Flag } from "./flag.js"
import { HeartbeatAlert } from "./heartbeat/alert.js"
import { HeartbeatCheck } from "./heartbeat/check.js"
import { KV } from "./kv.js"

export const NAME_PREFIX = "heartbeat:"
export const DEFAULT_EVERY = "15 minutes"
export const DEFAULT_MAX_RUNS_PER_DAY = 96
export const CheckOutput = HeartbeatSchema.CheckOutput
export type CheckOutput = HeartbeatSchema.CheckOutput

export interface Interface {
  /** The heartbeat as configured, joined with the automation that carries each target. */
  readonly status: Effect.Effect<HeartbeatSchema.Status>
  /** Runs one target's checks now, raises an alert when they need attention, and reports the decision. */
  readonly check: (id: string) => Effect.Effect<CheckOutput, TargetNotFound>
  /** Reconciles automations with config: creates missing targets, removes ones whose config is gone. */
  readonly sync: Effect.Effect<{ created: readonly string[]; removed: readonly string[]; kept: readonly string[] }>
  readonly ack: (id: string) => Effect.Effect<HeartbeatSchema.Alert | undefined>
  readonly alerts: Effect.Effect<readonly HeartbeatSchema.Alert[]>
}

export class TargetNotFound extends Schema.TaggedError<TargetNotFound>()("Heartbeat.TargetNotFound", {
  message: Schema.String,
  id: Schema.String,
}) {}

export class Service extends Context.Service<Service, Interface>()("@opencode/Heartbeat") {}

/** What a target is set to do. Config is the only source; the automation row is derived from it. */
export const targets = Effect.fn("Heartbeat.targets")(function* () {
  const config = yield* Config.Service
  return heartbeatConfig(yield* config.entries())
})

export const heartbeatConfig = (entries: readonly Entry[]): ConfigHeartbeat.Info => {
  const info = Config.latest(entries, "heartbeat")
  return info instanceof ConfigHeartbeat.Info ? info : new ConfigHeartbeat.Info({})
}

export const enabled = Effect.fn("Heartbeat.enabled")(function* () {
  if (!(yield* Flag.enabled("heartbeat"))) return false
  return (yield* targets()).enabled !== false
})

const directoryOf = (target: HeartbeatSchema.Target) => target.directory ?? process.cwd()

/**
 * The Code Mode body a target's automation runs. It asks the `heartbeat.check` tool whether anything needs a
 * person and returns no `send` when the answer is no, which is how a quiet heartbeat stays quiet.
 */
export const actionCode = (target: HeartbeatSchema.Target, prompt: string) => {
  const call = `const result = await tools.heartbeat.check({ id: ${JSON.stringify(target.id)} })`
  if (target.session) {
    return [
      call,
      "if (!result.attention) return",
      `return { send: { prompt: ${JSON.stringify(prompt)} } }`,
    ].join("\n")
  }
  if (target.agent) {
    return [
      call,
      "if (!result.attention) return",
      `return { send: { prompt: ${JSON.stringify(prompt)}, to: { subagent: ${JSON.stringify(target.agent)} } } }`,
    ].join("\n")
  }
  // No session and no agent: the check records the alert and nothing is spoken anywhere.
  return [call, "return"].join("\n")
}

export const promptFor = (target: HeartbeatSchema.Target) =>
  target.prompt ??
  [
    `Heartbeat target "${target.name ?? target.id}" raised an alert.`,
    "Read the alert details, decide whether anything needs doing, and act only if it does.",
    "If nothing needs doing, say so in one line and stop.",
  ].join(" ")

const make = Effect.fn("Heartbeat.make")(function* () {
  const automations = yield* AutomationService.Service
  const kv = yield* KV.Service
  const config = yield* Config.Service
  const flag = yield* Flag.Service

  const configured = Effect.fn("Heartbeat.configuredTargets")(function* () {
    const info = heartbeatConfig(yield* config.entries())
    return { info, targets: info.targets ?? [] }
  })

  const byName = Effect.fn("Heartbeat.byName")(function* () {
    const list = yield* automations.list().pipe(Effect.orElseSucceed(() => [] as Automation.Info[]))
    return new Map(list.filter((item) => item.name.startsWith(NAME_PREFIX)).map((item) => [item.name, item]))
  })

  const check = Effect.fn("Heartbeat.check")(function* (id: string) {
    const { info, targets } = yield* configured()
    const target = targets.find((candidate) => candidate.id === id)
    if (!target) return yield* new TargetNotFound({ id, message: `No heartbeat target named ${id}.` })
    const now = yield* Clock.currentTimeMillis
    const directory = directoryOf(target)
    if (target.enabled === false)
      return { attention: false, summary: "target disabled", prompt: "", digest: "disabled", results: [] }
    if (quiet(target, now)) return { attention: false, summary: "quiet window", prompt: "", digest: "quiet", results: [] }
    if (!(yield* withinDailyCap(kv, id, info.maxRunsPerDay ?? DEFAULT_MAX_RUNS_PER_DAY)))
      return { attention: false, summary: "daily cap reached", prompt: "", digest: "capped", results: [] }

    const evaluation = yield* HeartbeatCheck.evaluate(directory, target.checks)
    if (!evaluation.attention) return { ...evaluation, prompt: "" }
    const prompt = promptFor(target)
    yield* HeartbeatAlert.raise(kv, {
      target: id,
      kind: "check",
      summary: evaluation.summary,
      detail: evaluation.results
        .filter((result) => result.attention)
        .map((result) => `${result.type}: ${result.summary}${result.detail ? `\n${result.detail}` : ""}`)
        .join("\n\n"),
      digest: evaluation.digest,
    })
    return { ...evaluation, prompt }
  })

  const status = Effect.fn("Heartbeat.status")(function* () {
    const { info, targets } = yield* configured()
    const rows = yield* byName()
    const alerts = yield* HeartbeatAlert.list(kv)
    const latest = new Map<string, HeartbeatSchema.Alert>()
    for (const alert of alerts) if (!latest.has(alert.target)) latest.set(alert.target, alert)
    return {
      enabled: info.enabled !== false && (yield* flag.enabled("heartbeat")),
      every: info.every,
      targets: targets.map((target) => {
        const row = rows.get(NAME_PREFIX + target.id)
        return {
          id: target.id,
          name: target.name ?? target.id,
          enabled: target.enabled !== false,
          automationID: row?.id,
          nextDueAt: row?.nextDueAt === undefined ? undefined : DateTime.toEpochMillis(row.nextDueAt),
          lastRunAt: row?.lastRunAt === undefined ? undefined : DateTime.toEpochMillis(row.lastRunAt),
          lastOutcome: row?.lastOutcome,
          lastAlert: latest.get(target.id),
        }
      }),
      alerts,
      unacked: alerts.filter((alert) => !alert.acked).length,
    } satisfies HeartbeatSchema.Status
  })

  const sync = Effect.fn("Heartbeat.sync")(function* () {
    const { info, targets } = yield* configured()
    const rows = yield* byName()
    const wanted = new Set(targets.map((target) => NAME_PREFIX + target.id))
    const created: string[] = []
    const kept: string[] = []
    const removed: string[] = []
    if (info.enabled === false) return { created, removed, kept: [...rows.keys()] }
    for (const target of targets) {
      if (target.enabled === false) continue
      const name = NAME_PREFIX + target.id
      if (rows.has(name)) {
        kept.push(name)
        continue
      }
      const directory = directoryOf(target)
      const request: Automation.CreateInput = {
        name,
        directory,
        trigger: { type: "every", every: info.every ?? DEFAULT_EVERY },
        action: { type: "code", code: actionCode(target, promptFor(target)) },
        ...(target.session ? { sessionID: target.session } : {}),
      }
      yield* automations.create(request).pipe(
        Effect.tap(() => Effect.sync(() => created.push(name))),
        Effect.catchCause((cause) => Effect.logWarning("heartbeat: could not seed a target", { name, cause })),
      )
    }
    for (const [name, row] of rows) {
      if (wanted.has(name)) continue
      yield* automations
        .remove(row.id)
        .pipe(Effect.tap(() => Effect.sync(() => removed.push(name))), Effect.catchCause(() => Effect.void))
    }
    return { created, removed, kept }
  })

  return Service.of({
    status: status(),
    check,
    sync: sync(),
    ack: (id) => HeartbeatAlert.ack(kv, id),
    alerts: HeartbeatAlert.list(kv),
  })
})

/** `HH:MM` windows, inclusive of `from` and exclusive of `to`, wrapping past midnight. */
export const quiet = (target: HeartbeatSchema.Target, now: number, zone = "UTC") => {
  const windows = target.quiet ?? []
  if (windows.length === 0) return false
  const zoneOption = DateTime.zoneMakeNamed(zone)
  if (Option.isNone(zoneOption)) return false
  const parts = DateTime.toParts(DateTime.setZone(DateTime.makeUnsafe(now), zoneOption.value))
  const minutes = parts.hour * 60 + parts.minute
  const parse = (value: string) => {
    const [hour, minute] = value.split(":").map(Number)
    return (hour ?? 0) * 60 + (minute ?? 0)
  }
  return windows.some((window) => {
    const from = parse(window.from)
    const to = parse(window.to)
    return from <= to ? minutes >= from && minutes < to : minutes >= from || minutes < to
  })
}

/** A per-target, per-day counter in the key-value store. */
export const withinDailyCap = Effect.fnUntraced(function* (kv: KV.Interface, id: string, cap: number) {
  const now = yield* Clock.currentTimeMillis
  const day = new Date(now).toISOString().slice(0, 10)
  const key = `heartbeat:runs:${id}:${day}`
  const current = yield* kv.get(key)
  const count = typeof current === "number" ? current : 0
  if (count >= cap) return false
  yield* kv.set(key, count + 1)
  return true
})

export const layer = Layer.effect(Service, make())

export const node = makeLocationNode({
  service: Service,
  layer,
  deps: [AutomationService.node, Config.node, KV.node, Flag.node],
})
