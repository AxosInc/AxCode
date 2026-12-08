export * as ConfigGuardrail from "./guardrail.js"

import { Schema } from "effect"
import { optional } from "../schema.js"

export const Mode = Schema.Literals(["deny", "warn"]).annotate({
  identifier: "Config.Guardrail.Mode",
  description: "deny stops the call before it runs; warn lets it run and records the decision.",
})

/** Files the model may read or write only through an explicit allow entry. */
export class Secrets extends Schema.Class<Secrets>("Config.Guardrail.Secrets")({
  mode: Mode.pipe(optional).annotate({
    description: 'What to do when a call touches a secret file (default: "deny").',
  }),
  patterns: Schema.String.pipe(Schema.Array, optional).annotate({
    description:
      'Glob patterns, relative to the project root, that count as secrets (default: .env*, *.pem, *.key, id_rsa*, .ssh/**, .aws/**, credential files).',
  }),
  allow: Schema.String.pipe(Schema.Array, optional).annotate({
    description: "Glob patterns that are always allowed even when they match a secret pattern, such as `.env.example`.",
  }),
}) {}

/** Shell commands that destroy work when they run by accident. */
export class Destructive extends Schema.Class<Destructive>("Config.Guardrail.Destructive")({
  mode: Mode.pipe(optional).annotate({
    description: 'What to do with a destructive command (default: "deny").',
  }),
  extra: Schema.String.pipe(Schema.Array, optional).annotate({
    description: "Extra regular expressions matched against the raw command line, in addition to the built-in set.",
  }),
  allow: Schema.String.pipe(Schema.Array, optional).annotate({
    description: "Regular expressions that are always allowed, even when they match a destructive pattern.",
  }),
}) {}

/**
 * Last line of defence in front of the tools: secret-bearing files and commands that destroy work are
 * stopped before they run, whether a model wrote the call or a Code Mode script did.
 */
export class Info extends Schema.Class<Info>("Config.Guardrail")({
  enabled: Schema.Boolean.pipe(optional).annotate({
    description: "Run the guardrail hook (default: true).",
  }),
  secrets: Secrets.pipe(optional),
  destructive: Destructive.pipe(optional),
}) {}
