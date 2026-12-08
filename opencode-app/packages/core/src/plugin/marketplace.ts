export * as MarketplacePlugin from "./marketplace.js"

import { define } from "@axcode/plugin/effect/plugin"
import { Cause, Effect } from "effect"
import { Marketplace } from "../marketplace.js"

/**
 * Runs the marketplace's auto-update once on activation.
 *
 * Nothing polls: a catalog is read when someone asks for it, and `autoUpdate` only means the already installed entries
 * catch up with their catalog at startup. A failed fetch leaves what is installed alone.
 */
export const Plugin = define({
  id: "opencode.marketplace",
  effect: Effect.fn("MarketplacePlugin.effect")(function* () {
    const marketplace = yield* Marketplace.Service
    const status = yield* marketplace.status.pipe(
      Effect.catchCause((cause) => {
        if (!Cause.hasInterruptsOnly(cause)) return Effect.logDebug("marketplace status unavailable", { cause })
        return Effect.undefined
      }),
    )
    if (!status?.enabled || !status.autoUpdate) return
    const changes = yield* marketplace.update().pipe(
      Effect.catchCause((cause) =>
        Effect.logWarning("marketplace auto-update failed", { cause }).pipe(Effect.as([])),
      ),
    )
    if (changes.length > 0)
      yield* Effect.logInfo("marketplace auto-update", {
        items: changes.map((change) => change.name),
      })
  }),
})
