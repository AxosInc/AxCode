import { Schema } from "effect"
import { HttpApiEndpoint, HttpApiGroup, OpenApi } from "effect/http-api"

/**
 * The builtin WARP pool as the settings panel sees it.
 *
 * One slot is one registered Cloudflare device with its own tunnel. `ip` is the address the pool
 * keys the slot on (the IPv4 the provider sees), while `v4` and `v6` are the exits exactly as the
 * internet returned them, so two rows on one IPv4 show a rotation that changed nothing.
 */
export const WarpSlot = Schema.Struct({
  id: Schema.Int,
  status: Schema.String,
  ip: Schema.String,
  v4: Schema.String,
  v6: Schema.String,
  assigned: Schema.NullOr(Schema.String),
  socks: Schema.Int,
  http: Schema.Int,
  endpoint: Schema.String,
  since: Schema.Number,
  attempts: Schema.Int,
  progress: Schema.String,
  error: Schema.String,
  duplicate: Schema.Boolean,
}).annotate({ identifier: "Warp.Slot" })
export type WarpSlot = typeof WarpSlot.Type

export const WarpEvent = Schema.Struct({
  at: Schema.Number,
  kind: Schema.String,
  detail: Schema.String,
}).annotate({ identifier: "Warp.Event" })
export type WarpEvent = typeof WarpEvent.Type

export const WarpState = Schema.Struct({
  enabled: Schema.Boolean,
  active: Schema.Boolean,
  warm: Schema.Int,
  distinctWarm: Schema.Int,
  busy: Schema.Boolean,
  standing: Schema.Int,
  distinct: Schema.Int,
  slots: Schema.Array(WarpSlot),
  events: Schema.Array(WarpEvent),
}).annotate({ identifier: "Warp.State" })
export type WarpState = typeof WarpState.Type

const RotatePayload = Schema.Struct({
  all: Schema.optional(Schema.Boolean).annotate({
    description: "Rotate every agent and rebuild the warm bench.",
  }),
  slot: Schema.optional(Schema.Int).annotate({
    description: "Rebuild one slot in place, or move the agent assigned to it when one is.",
  }),
  key: Schema.optional(Schema.String).annotate({
    description: "Rotate one agent by its session id.",
  }),
}).annotate({ identifier: "Warp.RotatePayload" })
export type RotatePayload = typeof RotatePayload.Type

const ConfigurePayload = Schema.Struct({
  enabled: Schema.Boolean.annotate({
    description: "Turn the builtin pool on or off for this running service.",
  }),
}).annotate({ identifier: "Warp.ConfigurePayload" })
export type ConfigurePayload = typeof ConfigurePayload.Type

export const WarpGroup = HttpApiGroup.make("server.warp")
  .add(
    HttpApiEndpoint.get("experimental.warp.state", "/api/experimental/warp", {
      success: WarpState,
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "experimental.warp.state",
        summary: "Get the WARP pool",
        description:
          "Experimental: may change without compatibility guarantees. Return every tunnel in the builtin WARP pool with the exit it is on, the agent it carries, and the pool's recent events.",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.post("experimental.warp.rotate", "/api/experimental/warp/rotate", {
      payload: RotatePayload,
      success: WarpState,
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "experimental.warp.rotate",
        summary: "Rotate WARP tunnels",
        description:
          "Experimental: may change without compatibility guarantees. Move one agent, rebuild one slot, or rotate the whole pool onto fresh exits, then return the pool as it stands.",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.post("experimental.warp.configure", "/api/experimental/warp/configure", {
      payload: ConfigurePayload,
      success: WarpState,
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "experimental.warp.configure",
        summary: "Turn the builtin WARP pool on or off",
        description:
          "Experimental: may change without compatibility guarantees. Apply the connection the desktop has saved to the running service, which otherwise keeps the switch it started with, then return the pool as it stands.",
      }),
    ),
  )
  .annotateMerge(
    OpenApi.annotations({
      title: "warp",
      description: "Experimental builtin WARP pool routes.",
    }),
  )
