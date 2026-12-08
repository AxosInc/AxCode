import { Remote } from "@axcode/schema/remote"
import { Context, Schema } from "effect"
import { HttpApiEndpoint, HttpApiGroup, OpenApi } from "effect/http-api"
import type { HttpApiMiddleware } from "effect/http-api"
import { ForbiddenError, InvalidRequestError } from "../errors.js"
import { LocationQuery, locationQueryOpenApi } from "./location.js"

const SetBotPayload = Schema.Struct({
  type: Remote.BotType,
  token: Schema.String.pipe(Schema.optional).annotate({
    description: "The bot token. Omit to keep the one already stored for this type.",
  }),
  allow: Schema.String.pipe(Schema.Array, Schema.optional).annotate({
    description: "Chat or channel ids the bot answers. Omit to keep the stored list; an empty list refuses everyone.",
  }),
  remove: Schema.Boolean.pipe(Schema.optional).annotate({
    description: "Drop this bot from the config instead of writing it.",
  }),
}).annotate({ identifier: "Remote.SetBotPayload" })

/**
 * The bot command surface.
 *
 * Transports live in the server process but reach this table over its own API, so what a remote caller can do is
 * written once, next to the services that carry it out. The token never travels on this route: it travels once, from
 * the settings card to `remote.setBot`, and never comes back.
 */
export const makeRemoteGroup = <LocationId extends HttpApiMiddleware.AnyId, LocationService>(
  locationMiddleware: Context.Key<LocationId, LocationService>,
) =>
  HttpApiGroup.make("server.remote")
    .add(
      HttpApiEndpoint.get("remote.status", "/api/remote", {
        query: LocationQuery,
        success: Remote.Status,
        error: [ForbiddenError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "remote.status",
            summary: "Bot status",
            description:
              "Which bots are configured, whether each poll loop is up, its allow list and its last error. Tokens are never returned.",
          }),
        ),
    )
    .add(
      HttpApiEndpoint.post("remote.action", "/api/remote/action", {
        query: LocationQuery,
        payload: Remote.Action,
        success: Remote.Result,
        error: [ForbiddenError, InvalidRequestError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "remote.action",
            summary: "Run one bot command",
            description:
              "Runs one command from the closed bot set against this location and returns the text to send back. No shell, no config write, no automation creation.",
          }),
        ),
    )
    .add(
      HttpApiEndpoint.post("remote.setBot", "/api/remote/bot", {
        query: LocationQuery,
        payload: SetBotPayload,
        success: Remote.Status,
        error: [ForbiddenError, InvalidRequestError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "remote.setBot",
            summary: "Add, change or remove a bot",
            description:
              "Writes `remote.bots` in the highest-priority global config file. The token is written and never returned; the status this answers with reports state only.",
          }),
        ),
    )
    .annotateMerge(
      OpenApi.annotations({ title: "remote", description: "Telegram and Discord bots: status and commands." }),
    )
    .middleware(locationMiddleware)
