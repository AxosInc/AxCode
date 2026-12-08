import { Heartbeat } from "@axcode/core/heartbeat"
import { Flag } from "@axcode/core/flag"
import { ForbiddenError, InvalidRequestError } from "@axcode/protocol/errors"
import { Effect } from "effect"
import { HttpApiBuilder } from "effect/http-api"
import { Api } from "../api"
import { response } from "../location"

/** `heartbeat.*`: the local always-on heartbeat. Every route refuses when the `heartbeat` flag is off. */
export const HeartbeatHandler = HttpApiBuilder.group(Api, "server.heartbeat", (handlers) =>
  Effect.gen(function* () {
    const available = () => Flag.Service.use((flags) => flags.enabled("heartbeat"))

    return handlers
      .handle(
        "heartbeat.status",
        Effect.fn("server.heartbeat.status")(function* () {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const heartbeat = yield* Heartbeat.Service
          return yield* response(heartbeat.status)
        }),
      )
      .handle(
        "heartbeat.run",
        Effect.fn("server.heartbeat.run")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const heartbeat = yield* Heartbeat.Service
          return yield* response(
            heartbeat.check(ctx.payload.id).pipe(
              Effect.catchTag("Heartbeat.TargetNotFound", (error) =>
                Effect.fail(new InvalidRequestError({ message: error.message, kind: "heartbeat" })),
              ),
            ),
          )
        }),
      )
      .handle(
        "heartbeat.ack",
        Effect.fn("server.heartbeat.ack")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const heartbeat = yield* Heartbeat.Service
          const alert = yield* heartbeat.ack(ctx.payload.id)
          return yield* response(Effect.succeed({ id: ctx.payload.id, acked: alert !== undefined }))
        }),
      )
  }),
)

const disabled = () =>
  new ForbiddenError({
    message: "The heartbeat is off. Enable it with experimental.heartbeat, or drop -heartbeat from OPENCODE_FLAGS.",
  })
