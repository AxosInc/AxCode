import { Panel } from "@axcode/schema/panel"
import { Context, Schema } from "effect"
import { HttpApiEndpoint, HttpApiGroup, OpenApi } from "effect/http-api"
import type { HttpApiMiddleware } from "effect/http-api"
import { ForbiddenError } from "../errors.js"
import { LocationQuery, locationQueryOpenApi } from "./location.js"

const RotatePayload = Schema.Struct({
  pin: Schema.String.pipe(Schema.optional).annotate({
    description: "A new PIN. Omit to have a six-digit one generated and returned once.",
  }),
}).annotate({ identifier: "Panel.RotatePayload" })

const RotateResponse = Schema.Struct({
  pin: Schema.String.annotate({ description: "The PIN in effect now. It is not readable again after this response." }),
}).annotate({ identifier: "Panel.RotateResponse" })

/**
 * The LAN panel's own settings routes.
 *
 * The panel page itself lives on its own port and is not part of this API: these routes let the app and the CLI read
 * and change the panel without the PIN, because they already hold the server credential.
 */
export const makePanelGroup = <LocationId extends HttpApiMiddleware.AnyId, LocationService>(
  locationMiddleware: Context.Key<LocationId, LocationService>,
) =>
  HttpApiGroup.make("server.panel")
  .add(
    HttpApiEndpoint.get("panel.status", "/api/panel", {
      query: LocationQuery,
      success: Panel.Status,
      error: [ForbiddenError],
    })
      .annotateMerge(locationQueryOpenApi)
      .annotateMerge(
        OpenApi.annotations({
          identifier: "panel.status",
          summary: "Panel status",
          description: "Where the panel should listen, whether it is running, and why it is not when it is not.",
        }),
      ),
  )
  .add(
    HttpApiEndpoint.patch("panel.update", "/api/panel", {
      query: LocationQuery,
      payload: Panel.ConfigPatch,
      success: Panel.Config,
      error: [ForbiddenError],
    })
      .annotateMerge(locationQueryOpenApi)
      .annotateMerge(
        OpenApi.annotations({
          identifier: "panel.update",
          summary: "Update panel settings",
          description:
            "Writes panel.<key> into the highest-priority global config file. A host or port change applies on the next server start.",
        }),
      ),
  )
  .add(
    HttpApiEndpoint.post("panel.rotatePin", "/api/panel/pin/rotate", {
      query: LocationQuery,
      payload: RotatePayload,
      success: RotateResponse,
      error: [ForbiddenError],
    })
      .annotateMerge(locationQueryOpenApi)
      .annotateMerge(
        OpenApi.annotations({
          identifier: "panel.rotatePin",
          summary: "Rotate the panel PIN",
          description:
            "Writes a new PIN and applies it to the running listener, which signs out every device already unlocked.",
        }),
      ),
  )
  .annotateMerge(
    OpenApi.annotations({ title: "panel", description: "The PIN-guarded LAN panel's settings." }),
  )
  .middleware(locationMiddleware)

