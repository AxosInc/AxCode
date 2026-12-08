import { Location } from "@axcode/schema/location"
import { Marketplace } from "@axcode/schema/marketplace"
import { Context, Schema } from "effect"
import { HttpApiEndpoint, HttpApiGroup, OpenApi } from "effect/http-api"
import type { HttpApiMiddleware } from "effect/http-api"
import { ForbiddenError, InvalidRequestError } from "../errors.js"
import { LocationQuery, locationQueryOpenApi } from "./location.js"

const ItemPayload = Schema.Struct({
  name: Schema.String.annotate({ description: "Plugin name as the catalog lists it." }),
  source: Schema.String.pipe(Schema.optional).annotate({
    description: "Marketplace source, when two catalogs list a plugin with the same name.",
  }),
  scope: Marketplace.Scope.pipe(Schema.optional).annotate({
    description:
      'Where an install lands for this request: "global" writes into the global config directory, "project" into this location\'s .axcode directory. Omit to use the configured scope. MCP servers are always merged into the global config.',
  }),
  force: Schema.Boolean.pipe(Schema.optional).annotate({
    description: "Read the catalog and the plugin files again instead of using the cached copies.",
  }),
}).annotate({ identifier: "Marketplace.ItemPayload" })

const SearchPayload = Schema.Struct({
  query: Schema.String.pipe(Schema.optional).annotate({
    description: "Free text matched against name, description, category and tags. Omit to list everything.",
  }),
  force: Schema.Boolean.pipe(Schema.optional).annotate({
    description: "Read the catalogs again instead of using the cached copy.",
  }),
}).annotate({ identifier: "Marketplace.SearchPayload" })

const RemovePayload = Schema.Struct({
  name: Schema.String.annotate({ description: "Installed plugin name from GET /api/marketplace." }),
}).annotate({ identifier: "Marketplace.RemovePayload" })

const UpdatePayload = Schema.Struct({
  name: Schema.String.pipe(Schema.optional).annotate({
    description: "One installed plugin to update; every outdated plugin when omitted.",
  }),
}).annotate({ identifier: "Marketplace.UpdatePayload" })

const UpdateResponse = Schema.Struct({
  changes: Marketplace.Change.pipe(Schema.Array),
}).annotate({ identifier: "Marketplace.UpdateResponse" })

export const makeMarketplaceGroup = <LocationId extends HttpApiMiddleware.AnyId, LocationService>(
  locationMiddleware: Context.Key<LocationId, LocationService>,
) =>
  HttpApiGroup.make("server.marketplace")
    .add(
      HttpApiEndpoint.get("marketplace.status", "/api/marketplace", {
        query: LocationQuery,
        success: Location.response(Marketplace.Status),
        error: [ForbiddenError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "marketplace.status",
            summary: "Marketplace status",
            description:
              "Configured catalogs, install scope and the lock naming every file and MCP server an install owns.",
          }),
        ),
    )
    .add(
      HttpApiEndpoint.post("marketplace.search", "/api/marketplace/search", {
        query: LocationQuery,
        payload: SearchPayload,
        success: Location.response(Marketplace.Search),
        error: [ForbiddenError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "marketplace.search",
            summary: "Search the catalogs",
            description:
              "Every entry the configured catalogs list, joined with what this machine already has installed. Sources that fail to load are reported in `errors`.",
          }),
        ),
    )
    .add(
      HttpApiEndpoint.post("marketplace.preview", "/api/marketplace/preview", {
        query: LocationQuery,
        payload: ItemPayload,
        success: Location.response(Marketplace.Preview),
        error: [ForbiddenError, InvalidRequestError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "marketplace.preview",
            summary: "Preview an install",
            description:
              "Reads the entry's files and reports what installing would write, where it would land, and what it would skip.",
          }),
        ),
    )
    .add(
      HttpApiEndpoint.post("marketplace.install", "/api/marketplace/install", {
        query: LocationQuery,
        payload: ItemPayload,
        success: Location.response(Marketplace.Change),
        error: [ForbiddenError, InvalidRequestError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "marketplace.install",
            summary: "Install an entry",
            description:
              "Adapts the entry's skills, commands, agents and MCP servers into the config directory and records them in the install lock. Skills, commands and agents land in the requested scope; MCP servers are always merged into the global config.",
          }),
        ),
    )
    .add(
      HttpApiEndpoint.post("marketplace.update", "/api/marketplace/update", {
        query: LocationQuery,
        payload: UpdatePayload,
        success: Location.response(UpdateResponse),
        error: [ForbiddenError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "marketplace.update",
            summary: "Update installed entries",
            description:
              "Reinstalls every installed entry whose catalog version differs, or one named entry. Entries whose catalog gives no version are left alone.",
          }),
        ),
    )
    .add(
      HttpApiEndpoint.post("marketplace.remove", "/api/marketplace/remove", {
        query: LocationQuery,
        payload: RemovePayload,
        success: Location.response(Marketplace.Change),
        error: [ForbiddenError, InvalidRequestError],
      })
        .annotateMerge(locationQueryOpenApi)
        .annotateMerge(
          OpenApi.annotations({
            identifier: "marketplace.remove",
            summary: "Remove an installed entry",
            description:
              "Deletes exactly the files and MCP servers the install lock records for that entry, and nothing else.",
          }),
        ),
    )
    .middleware(locationMiddleware)
    .annotateMerge(
      OpenApi.annotations({
        title: "marketplace",
        description: "Claude Code style plugin marketplaces, adapted into this config on install.",
      }),
    )
