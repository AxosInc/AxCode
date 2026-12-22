export * as ConfigMarketplace from "./marketplace.js"

import { Schema } from "effect"
import { Marketplace } from "../marketplace.js"
import { optional } from "../schema.js"

/**
 * Claude Code style plugin marketplaces, adapted on install: skills, commands, agents and MCP servers are written
 * where the config loaders already look for them. Hooks are listed and skipped, because installing one runs code.
 */
export class Info extends Schema.Class<Info>("Config.Marketplace")({
  enabled: Schema.Boolean.pipe(optional).annotate({
    description: "Read the configured catalogs at all (default: true).",
  }),
  sources: Schema.String.pipe(Schema.Array, optional).annotate({
    description:
      "Catalogs to read: `owner/repo` or a GitHub URL, a local directory holding marketplace.json, or a URL to the catalog file itself. Defaults to Anthropic's own marketplaces plus a few widely used community ones; setting this list replaces those defaults.",
  }),
  scope: Marketplace.Scope.pipe(optional).annotate({
    description: 'Where installs land (default: "global"). "project" writes into the project .axcode directory instead.',
  }),
  autoUpdate: Schema.Boolean.pipe(optional).annotate({
    description: "Update installed entries on startup when the catalog offers a newer version (default: false).",
  }),
  allowScripts: Schema.Boolean.pipe(optional).annotate({
    description:
      "Run install scripts a plugin ships. Off by default, and hooks are never installed either way: they execute command lines on every tool call.",
  }),
  pinned: Schema.String.pipe(Schema.Array, optional).annotate({
    description:
      "Plugin names that keep the version they were installed with. Update and reinstall refuse them; remove and a fresh install of an absent entry still work.",
  }),
  refresh: Schema.String.pipe(optional).annotate({
    description: 'How long a fetched catalog is reused before it is read again (default: "6 hours").',
  }),
}) {}
