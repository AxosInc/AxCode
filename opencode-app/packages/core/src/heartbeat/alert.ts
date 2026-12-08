export * as HeartbeatAlert from "./alert.js"

import { Heartbeat } from "@axcode/schema/heartbeat"
import { Clock, Effect, Option, Schema } from "effect"
import { KV } from "../kv.js"

/** One bounded ring in the key-value store: old alerts fall off the back, nothing grows without limit. */
export const KEY = "heartbeat:alerts"
export const LIMIT = 200
/** A target that keeps failing the same check does not get a new entry every tick. */
export const DEDUPE_WINDOW = 30 * 60 * 1000

const decodeRing = Schema.decodeUnknownOption(Schema.Array(Heartbeat.Alert))

export interface Raise {
  readonly target: string
  readonly kind: Heartbeat.AlertKind
  readonly summary: string
  readonly detail?: string
  readonly digest: string
}

/** The ring, newest first. A ring that will not decode is treated as empty rather than failing a read. */
export const list = Effect.fn("HeartbeatAlert.list")(function* (kv: KV.Interface) {
  return Option.getOrElse(
    decodeRing(yield* kv.get(KEY).pipe(Effect.map((value) => value ?? []))),
    () => [] as readonly Heartbeat.Alert[],
  )
})

const write = (kv: KV.Interface, alerts: readonly Heartbeat.Alert[]) =>
  kv.set(
    KEY,
    alerts.slice(0, LIMIT).map((alert) => Schema.encodeSync(Heartbeat.Alert)(alert)),
  )

/**
 * Adds an alert unless the same target raised the same digest inside the dedupe window, in which case the
 * earlier entry is refreshed instead of duplicated.
 */
export const raise = Effect.fn("HeartbeatAlert.raise")(function* (kv: KV.Interface, input: Raise) {
  const now = yield* Clock.currentTimeMillis
  const existing = yield* list(kv)
  const duplicate = existing.find(
    (alert) => alert.target === input.target && alert.digest === input.digest && now - alert.at < DEDUPE_WINDOW,
  )
  if (duplicate) {
    const refreshed = { ...duplicate, at: now, summary: input.summary, detail: input.detail }
    yield* write(
      kv,
      [refreshed, ...existing.filter((alert) => alert.id !== duplicate.id)],
    )
    return refreshed
  }
  const alert: Heartbeat.Alert = {
    id: `ha_${now.toString(36)}_${Math.random().toString(36).slice(2, 8)}`,
    target: input.target,
    at: now,
    kind: input.kind,
    summary: input.summary,
    detail: input.detail,
    digest: input.digest,
    acked: false,
  }
  yield* write(kv, [alert, ...existing])
  return alert
})

/** Marks one alert acknowledged. Returns the alert, or undefined when the id is unknown. */
export const ack = Effect.fn("HeartbeatAlert.ack")(function* (kv: KV.Interface, id: string) {
  const existing = yield* list(kv)
  const found = existing.find((alert) => alert.id === id)
  if (!found) return undefined
  const next = { ...found, acked: true }
  yield* write(
    kv,
    existing.map((alert) => (alert.id === id ? next : alert)),
  )
  return next
})

/** Drops acknowledged alerts older than a day, so the ring stays readable. */
export const prune = Effect.fn("HeartbeatAlert.prune")(function* (kv: KV.Interface) {
  const now = yield* Clock.currentTimeMillis
  const existing = yield* list(kv)
  const kept = existing.filter((alert) => !alert.acked || now - alert.at < 24 * 60 * 60 * 1000)
  if (kept.length !== existing.length) yield* write(kv, kept)
})
