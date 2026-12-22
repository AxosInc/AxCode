export * as Command from "./command.js"

import { Schema } from "effect"
import { ephemeral, inventory } from "./event.js"
import { optional } from "./schema.js"

const Updated = ephemeral({ type: "command.updated", schema: {} })

export const Kind = Schema.Literals(["prompt", "local"]).annotate({ identifier: "Command.Kind" })
export type Kind = typeof Kind.Type

export const Source = Schema.Literals([
  "builtin",
  "config",
  "user",
  "project",
  "plugin",
  "marketplace",
  "mcp",
  "skill",
]).annotate({ identifier: "Command.Source" })
export type Source = typeof Source.Type

export interface Info extends Schema.Schema.Type<typeof Info> {}
export const Info = Schema.Struct({
  name: Schema.String,
  description: Schema.String.pipe(optional),
  kind: Kind.pipe(optional).annotate({
    description: "Whether the command expands to a prompt or runs on the client",
  }),
  source: Source.pipe(optional).annotate({
    description: "Where the command was discovered; also decides precedence between same-named commands",
  }),
  plugin: Schema.String.pipe(optional).annotate({
    description: "The plugin or marketplace entry that supplied the command",
  }),
  argumentHint: Schema.String.pipe(optional).annotate({
    description: "What the command expects after its name, e.g. <file> [reason]",
  }),
  aliases: Schema.String.pipe(Schema.Array, optional),
  hidden: Schema.Boolean.pipe(optional),
}).annotate({ identifier: "Command.Info" })

export const Event = {
  Updated,
  Definitions: inventory(Updated),
}
