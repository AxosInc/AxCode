export * as GuardrailPlugin from "./guardrail.js"

import { ToolFailure } from "@axcode/ai/effect"
import { define } from "@axcode/plugin/effect/plugin"
import { ConfigGuardrail } from "@axcode/schema/config/guardrail"
import { Effect, Option, Schema } from "effect"
import { Config } from "../config.js"
import { Environment } from "../environment/index.js"
import { Flag } from "../flag.js"
import { Session } from "../session.js"
import { GuardrailRules } from "./guardrail/rules.js"

export const FILE_TOOLS = ["read", "write", "edit", "patch", "glob", "grep"] as const
export const COMMAND_TOOLS = ["shell"] as const

const decodeInfo = Schema.decodeUnknownOption(ConfigGuardrail.Info)

/** Tools whose input names a file the guardrail inspects. */
export const touchesFile = (tool: string) => (FILE_TOOLS as readonly string[]).includes(tool)
export const runsCommand = (tool: string) => (COMMAND_TOOLS as readonly string[]).includes(tool)

/** A guardrail decision, kept pure so it can be tested without a session. */
export const decide = (
  tool: string,
  input: unknown,
  info: ConfigGuardrail.Info,
): { readonly block: boolean; readonly reason?: string } => {
  const secrets = info.secrets ?? new ConfigGuardrail.Secrets({})
  const destructive = info.destructive ?? new ConfigGuardrail.Destructive({})

  if (touchesFile(tool)) {
    const target = GuardrailRules.targetPath(tool, input)
    if (!target) return { block: false }
    if (!GuardrailRules.isSecretPath(target, { patterns: secrets.patterns, allow: secrets.allow })) return { block: false }
    if (secrets.mode === "warn") return { block: false }
    return {
      block: true,
      reason: [
        `The guardrail protects ${target}: it matches a secret file pattern.`,
        "Read or write it only when the user asks in this conversation, then repeat the call after they approve.",
        'An explicit allow entry in guardrail.secrets.allow (for example ".env.example") makes it callable again.',
      ].join(" "),
    }
  }

  if (runsCommand(tool)) {
    const command =
      typeof input === "object" && input !== null && typeof (input as { command?: unknown }).command === "string"
        ? (input as { command: string }).command
        : undefined
    if (!command) return { block: false }
    if (!GuardrailRules.isDestructiveCommand(command, { extra: destructive.extra, allow: destructive.allow }))
      return { block: false }
    if (destructive.mode === "warn") return { block: false }
    return {
      block: true,
      reason: [
        `The guardrail stopped a destructive command: ${command.length > 120 ? `${command.slice(0, 119)}\u2026` : command}`,
        "Ask the user to confirm it in their own words, then run the confirmed form.",
        "An explicit allow entry in guardrail.destructive.allow, or guardrail.destructive.mode: \"warn\", lets it through.",
      ].join(" "),
    }
  }

  return { block: false }
}

export const Plugin = define({
  id: "opencode.guardrail",
  effect: Effect.fn("GuardrailPlugin.effect")(function* (ctx) {
    const environment = yield* Environment.Service
    if (environment.id !== Environment.localID) return
    const config = yield* Config.Service
    const flag = yield* Flag.Service
    const sessions = yield* Session.Service

    const settings = Effect.fnUntraced(function* () {
      if (!(yield* flag.enabled("guardrails"))) return undefined
      const entries = yield* config.entries()
      const info = Config.latest(entries, "guardrail")
      if (info === undefined) return new ConfigGuardrail.Info({})
      if (info instanceof ConfigGuardrail.Info) return info
      return Option.getOrElse(decodeInfo(info), () => new ConfigGuardrail.Info({}))
    })

    yield* ctx.tool.hook("execute.before", (event) =>
      Effect.gen(function* () {
        if (!touchesFile(event.tool) && !runsCommand(event.tool)) return
        const info = yield* settings()
        if (!info || info.enabled === false) return
        const decision = decide(event.tool, event.input, info)
        if (!decision.block) return
        const session = yield* sessions
          .get(event.sessionID)
          .pipe(Effect.catchCause(() => Effect.succeed(undefined)))
        yield* Effect.logWarning("guardrail blocked a tool call", {
          tool: event.tool,
          sessionID: event.sessionID,
          directory: session?.location.directory,
        })
        return yield* Effect.fail(
          new ToolFailure({
            message: `${decision.reason} (guardrail)`,
            error: { tool: event.tool },
          }),
        )
      }),
    )
  }),
})
