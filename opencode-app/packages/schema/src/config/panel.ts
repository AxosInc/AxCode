export * as ConfigPanel from "./panel.js"

import { Schema } from "effect"
import { NonNegativeInt, optional } from "../schema.js"

/**
 * A small browser panel for a phone or tablet on the same network: bind it to a LAN address, guard it with a PIN, and
 * read session and automation state without the full app.
 */
export class Info extends Schema.Class<Info>("Config.Panel")({
  enabled: Schema.Boolean.pipe(optional).annotate({
    description: "Start the panel listener with the server (default: false).",
  }),
  host: Schema.String.pipe(optional).annotate({
    description:
      'Address to bind (default: "127.0.0.1"). "0.0.0.0" or "::" serves the whole network and is refused unless a PIN is set.',
  }),
  port: NonNegativeInt.pipe(optional).annotate({
    description: "Port for the panel listener (default: 4097), separate from the API port.",
  }),
  pin: Schema.String.pipe(optional).annotate({
    description:
      "PIN that unlocks the panel from another device. Required for a wildcard bind; rotating it closes every existing session.",
  }),
  readOnly: Schema.Boolean.pipe(optional).annotate({
    description: "Show state and alerts but refuse prompts and actions (default: false).",
  }),
  directory: Schema.String.pipe(optional).annotate({
    description: "Project the panel reads and prompts (default: the server's home directory).",
  }),
}) {}
