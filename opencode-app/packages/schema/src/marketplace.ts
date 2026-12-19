export * as Marketplace from "./marketplace.js"

import { Schema } from "effect"
import { NonNegativeInt, optional } from "./schema.js"

/** What a marketplace entry can put into the project or global config directory. */
export const Kind = Schema.Literals(["skill", "command", "agent", "hook", "mcp"]).annotate({
  identifier: "Marketplace.Kind",
  description:
    'skill, command and agent are markdown files; mcp is a server entry merged into axcode.json; hook is listed but never installed because it runs code.',
})
export type Kind = typeof Kind.Type

/** Where an entry stands relative to what is already installed. */
export const ItemStatus = Schema.Literals(["available", "installed", "outdated"]).annotate({
  identifier: "Marketplace.ItemStatus",
})
export type ItemStatus = typeof ItemStatus.Type

/** Which config directory an entry was written to. */
export const Scope = Schema.Literals(["global", "project"]).annotate({ identifier: "Marketplace.Scope" })
export type Scope = typeof Scope.Type

/** One catalog entry, joined with whether this machine already has it. */
export const Item = Schema.Struct({
  name: Schema.String.annotate({ description: "Plugin name as the catalog declares it." }),
  source: Schema.String.annotate({ description: "Marketplace source the entry came from." }),
  description: Schema.String.pipe(optional),
  version: Schema.String.pipe(optional).annotate({ description: "Version the catalog declares, when it declares one." }),
  author: Schema.String.pipe(optional),
  homepage: Schema.String.pipe(optional),
  category: Schema.String.pipe(optional),
  tags: Schema.String.pipe(Schema.Array),
  kinds: Kind.pipe(Schema.Array).annotate({ description: "Kinds of file the entry ships." }),
  status: ItemStatus,
  installedVersion: Schema.String.pipe(optional),
  installedScope: Scope.pipe(optional),
  pinned: Schema.Boolean.pipe(optional).annotate({
    description:
      "Set when marketplace.pinned names this entry. A pinned entry keeps the files it was installed with: update and reinstall are refused until it is unpinned.",
  }),
}).annotate({ identifier: "Marketplace.Item" })
export type Item = typeof Item.Type

/** One file an install would write, and where it lands. */
export const File = Schema.Struct({
  path: Schema.String.annotate({ description: "Path inside the plugin, as the catalog ships it." }),
  kind: Kind,
  bytes: NonNegativeInt,
  target: Schema.String.pipe(optional).annotate({
    description:
      "Where the file lands, relative to the config directory. Absent when the file is listed but not installed.",
  }),
}).annotate({ identifier: "Marketplace.File" })
export type File = typeof File.Type

/** What installing one entry would do, before it happens. */
export const Preview = Schema.Struct({
  item: Item,
  files: File.pipe(Schema.Array),
  readme: Schema.String.pipe(optional).annotate({ description: "Plugin README, truncated for display." }),
  notes: Schema.String.pipe(Schema.Array).annotate({ description: "What the installer will skip, and why." }),
  mcp: Schema.String.pipe(Schema.Array).annotate({ description: "MCP server names that would be added to axcode.json." }),
  directory: Schema.String.annotate({ description: "Config directory the files would be written into." }),
}).annotate({ identifier: "Marketplace.Preview" })
export type Preview = typeof Preview.Type

/** One entry in the install lock. */
export const Installed = Schema.Struct({
  name: Schema.String,
  version: Schema.String.pipe(optional),
  source: Schema.String,
  scope: Scope,
  kinds: Kind.pipe(Schema.Array),
  files: Schema.String.pipe(Schema.Array).annotate({ description: "Files written, relative to the config directory." }),
  mcp: Schema.String.pipe(Schema.Array).annotate({ description: "MCP server names added to the config document." }),
  mcpScope: Scope.pipe(optional).annotate({
    description:
      "Config directory the MCP servers were merged into. Always global, because an MCP server entry is not project-local; absent in locks written before this field, where it matches `scope`.",
  }),
  at: NonNegativeInt.annotate({ description: "When it was installed, in epoch milliseconds." }),
}).annotate({ identifier: "Marketplace.Installed" })
export type Installed = typeof Installed.Type

/** The whole marketplace surface: sources, install lock and settings. */
export const Status = Schema.Struct({
  enabled: Schema.Boolean,
  sources: Schema.String.pipe(Schema.Array),
  scope: Scope,
  autoUpdate: Schema.Boolean,
  allowScripts: Schema.Boolean,
  installed: Installed.pipe(Schema.Array),
  fetchedAt: NonNegativeInt.pipe(optional).annotate({ description: "When the catalogs were last read, in epoch milliseconds." }),
  directory: Schema.String.annotate({ description: "Config directory installs land in, given the current scope." }),
}).annotate({ identifier: "Marketplace.Status" })
export type Status = typeof Status.Type

/** What a search returned, and which sources answered. */
export const Search = Schema.Struct({
  items: Item.pipe(Schema.Array),
  errors: Schema.String.pipe(Schema.Array).annotate({ description: "Sources that failed to load, one line each." }),
  fetchedAt: NonNegativeInt.pipe(optional),
}).annotate({ identifier: "Marketplace.Search" })
export type Search = typeof Search.Type

/** The result of an install, update or remove. */
export const Change = Schema.Struct({
  name: Schema.String,
  changed: Schema.Boolean,
  files: Schema.String.pipe(Schema.Array),
  mcp: Schema.String.pipe(Schema.Array),
  notes: Schema.String.pipe(Schema.Array),
}).annotate({ identifier: "Marketplace.Change" })
export type Change = typeof Change.Type
