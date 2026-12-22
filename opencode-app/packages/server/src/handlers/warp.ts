import { WarpPool } from "@axcode/core/warp/index"
import { Effect } from "effect"
import { HttpApiBuilder } from "effect/http-api"
import { Api } from "../api"

export const WarpHandler = HttpApiBuilder.group(Api, "server.warp", (handlers) =>
  handlers
    .handle("experimental.warp.state", () => Effect.sync(() => WarpPool.diagnostics()))
    .handle("experimental.warp.configure", (ctx) =>
      Effect.promise(() => WarpPool.setEnabled(ctx.payload.enabled)),
    )
    .handle("experimental.warp.rotate", (ctx) =>
      Effect.gen(function* () {
        const payload = ctx.payload
        if (payload.all) yield* Effect.promise(() => WarpPool.rotateAll())
        if (payload.slot !== undefined) yield* Effect.promise(() => WarpPool.rotateSlot(payload.slot!))
        if (!payload.all && payload.slot === undefined && payload.key)
          yield* Effect.promise(() => WarpPool.rotateFor(payload.key!, "manual"))
        return WarpPool.diagnostics()
      }),
    ),
)
