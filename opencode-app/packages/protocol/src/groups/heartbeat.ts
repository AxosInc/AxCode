import { Location } from "@axcode/schema/location"
import { Heartbeat } from "@axcode/schema/heartbeat"
import { Context } from "effect"
import { HttpApiEndpoint, HttpApiGroup, OpenApi } from "effect/http-api"
import type { HttpApiMiddleware } from "effect/http-api"
import { Schema } from "effect"
import { ForbiddenError, InvalidRequestError } from "../errors.js"
import { LocationQuery, locationQueryOpenApi } from "./location.js"

const RunPayload = Schema.Struct({
  id: Schema.String.annotate({ description: "Target id from GET /api/heartbeat." }),
}).annotate({ identifier: "Heartbeat.RunPayload" })

const AckPayload = Schema.Struct({
  id: Schema.String.annotate({ description: "Alert id from the ring." }),
}).annotate({ identifier: "Heartbeat.AckPayload" })

const AckResponse = Schema.Struct({
  id: Schema.String,
  acked: Schema.Boolean,
}).annotate({ identifier: "Heartbeat.AckResponse" })

export const makeHeartbeatGroup = <LocationId extends HttpApiMiddleware.AnyId, LocationService>(
  locationMiddleware: Context.Key<LocationId, LocationService>,
) =>
  HttpApiGroup.make("server.heartbeat")
    .add(
      HttpApiEndpoint.get("heartbeat.status", "/api/heartbeat", {
        query: LocationQuery,
        success: Location.response(Heartbeat.Status),
        error: [ForbiddenError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "heartbeat.status",
            summary: "Heartbeat status",
            description:
              "Every heartbeat target with its automation, next run and most recent alert, plus the bounded alert ring.",
          }),
        ),
    )
    .add(
      HttpApiEndpoint.post("heartbeat.run", "/api/heartbeat/run", {
        query: LocationQuery,
        payload: RunPayload,
        success: Location.response(Heartbeat.CheckOutput),
        error: [ForbiddenError, InvalidRequestError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "heartbeat.run",
            summary: "Run a heartbeat target now",
            description:
              "Runs one target's checks immediately and records an alert when they need attention. Returns whether anything needs a person.",
          }),
        ),
    )
    .add(
      HttpApiEndpoint.post("heartbeat.ack", "/api/heartbeat/ack", {
        query: LocationQuery,
        payload: AckPayload,
        success: Location.response(AckResponse),
        error: [ForbiddenError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "heartbeat.ack",
            summary: "Acknowledge an alert",
            description: "Marks one alert acknowledged so it stops counting as unread.",
          }),
        ),
    )
    .middleware(locationMiddleware)
    .annotateMerge(
      OpenApi.annotations({
        title: "heartbeat",
        description: "Local always-on heartbeat: proactive target checks and their alert ring.",
      }),
    )
