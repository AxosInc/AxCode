export * as HeartbeatPlugin from "./heartbeat.js"

import { define } from "@axcode/plugin/effect/plugin"
import { Effect, Stream } from "effect"
import { Heartbeat } from "../heartbeat.js"

/**
 * Seeds one automation per heartbeat target and keeps them reconciled with config. The automations do the
 * scheduling; this plugin only makes sure the set of them matches what the user configured.
 */
export const Plugin = define({
  id: "opencode.heartbeat",
  effect: Effect.fn("HeartbeatPlugin.effect")(function* (ctx) {
    const heartbeat = yield* Heartbeat.Service

    yield* heartbeat.sync.pipe(
      Effect.tap((result) =>
        Effect.logDebug("heartbeat synced", {
          created: result.created,
          removed: result.removed,
          kept: result.kept.length,
        }),
      ),
      Effect.catchCause((cause) => Effect.logWarning("heartbeat could not reconcile its automations", { cause })),
    )

    yield* ctx.event.subscribe({ types: ["config.updated"] }).pipe(
      Stream.runForEach(() => heartbeat.sync.pipe(Effect.catchCause(() => Effect.void))),
      Effect.forkScoped({ startImmediately: true }),
    )
  }),
})
