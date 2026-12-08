import { Marketplace } from "@axcode/core/marketplace"
import { Flag } from "@axcode/core/flag"
import { ForbiddenError, InvalidRequestError } from "@axcode/protocol/errors"
import { Effect } from "effect"
import { HttpApiBuilder } from "effect/http-api"
import { Api } from "../api"
import { response } from "../location"

/** `marketplace.*`: reading catalogs and adapting what they list. Every route refuses when the flag is off. */
export const MarketplaceHandler = HttpApiBuilder.group(Api, "server.marketplace", (handlers) =>
  Effect.gen(function* () {
    const available = () => Flag.Service.use((flags) => flags.enabled("marketplace"))

    return handlers
      .handle(
        "marketplace.status",
        Effect.fn("server.marketplace.status")(function* () {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const marketplace = yield* Marketplace.Service
          return yield* response(marketplace.status)
        }),
      )
      .handle(
        "marketplace.search",
        Effect.fn("server.marketplace.search")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const marketplace = yield* Marketplace.Service
          return yield* response(marketplace.search(ctx.payload))
        }),
      )
      .handle(
        "marketplace.preview",
        Effect.fn("server.marketplace.preview")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const marketplace = yield* Marketplace.Service
          return yield* response(
            marketplace.preview(ctx.payload).pipe(
              Effect.catchTag("Marketplace.ItemNotFound", (error) =>
                Effect.fail(new InvalidRequestError({ message: error.message, kind: "marketplace" })),
              ),
            ),
          )
        }),
      )
      .handle(
        "marketplace.install",
        Effect.fn("server.marketplace.install")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const marketplace = yield* Marketplace.Service
          return yield* response(
            marketplace.install(ctx.payload).pipe(
              Effect.catchTags({
                "Marketplace.ItemNotFound": (error) =>
                  Effect.fail(new InvalidRequestError({ message: error.message, kind: "marketplace" })),
                "Marketplace.InstallFailed": (error) =>
                  Effect.fail(new InvalidRequestError({ message: error.message, kind: "marketplace" })),
              }),
            ),
          )
        }),
      )
      .handle(
        "marketplace.update",
        Effect.fn("server.marketplace.update")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const marketplace = yield* Marketplace.Service
          return yield* response(
            marketplace.update(ctx.payload).pipe(Effect.map((changes) => ({ changes: [...changes] }))),
          )
        }),
      )
      .handle(
        "marketplace.remove",
        Effect.fn("server.marketplace.remove")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const marketplace = yield* Marketplace.Service
          return yield* response(
            marketplace.remove(ctx.payload).pipe(
              Effect.catchTags({
                "Marketplace.ItemNotFound": (error) =>
                  Effect.fail(new InvalidRequestError({ message: error.message, kind: "marketplace" })),
                "Marketplace.InstallFailed": (error) =>
                  Effect.fail(new InvalidRequestError({ message: error.message, kind: "marketplace" })),
              }),
            ),
          )
        }),
      )
  }),
)

const disabled = () =>
  new ForbiddenError({
    message:
      "The marketplace is off. Enable it with experimental.marketplace, or drop -marketplace from OPENCODE_FLAGS.",
  })
