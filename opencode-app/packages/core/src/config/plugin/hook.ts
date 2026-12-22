export * as ConfigHookPlugin from "./hook.js"

import { define } from "@axcode/plugin/effect/plugin"
import { Tool } from "@axcode/schema/tool"
import { FSUtil } from "@axcode/util/fs-util"
import { Global } from "@axcode/util/global"
import { AppProcess } from "@axcode/util/process"
import { ChildProcess } from "effect/process"
import { Effect, Option, Schema } from "effect"
import path from "path"
import { Config } from "../../config.js"
import { Location } from "../../location.js"
import { ShellSelect } from "../../shell/select.js"

const Command = Schema.Struct({
  type: Schema.Literal("command").pipe(Schema.optional),
  command: Schema.String,
  timeout: Schema.Number.pipe(Schema.optional),
})

const Group = Schema.Struct({
  matcher: Schema.String.pipe(Schema.optional),
  hooks: Schema.Array(Command),
})

/** Claude Code's hooks document: event name to matcher groups, each holding the commands it runs. */
const Document = Schema.Struct({ hooks: Schema.Record(Schema.String, Schema.Array(Group)) })

interface Entry {
  readonly event: string
  readonly matcher?: RegExp
  readonly command: string
  readonly timeout: number
}

/** Events with an engine counterpart; the rest are reported once and never run. */
const supported = new Set(["PreToolUse", "PostToolUse", "UserPromptSubmit", "Stop", "SessionEnd", "SubagentStop"])

const defaultTimeout = 60_000

export const Plugin = define({
  id: "opencode.config.hook",
  effect: Effect.fn(function* (ctx) {
    const config = yield* Config.Service
    const fs = yield* FSUtil.Service
    const location = yield* Location.Service
    const global = yield* Global.Service
    const processes = yield* AppProcess.Service
    const shell = yield* ShellSelect.Service

    const discover = Effect.gen(function* () {
      const compatibility = yield* config.compatibility
        ? config.compatibility()
        : Effect.succeed({ claude: [] as readonly string[], agents: [] as readonly string[] })
      const directories = [...new Set([global.config, ...compatibility.claude.map(String)])]
      return yield* Effect.forEach(
        directories,
        (directory) =>
          Effect.gen(function* () {
            const hooks = path.join(directory, "hooks")
            if (!(yield* fs.isDir(hooks))) return []
            const names = yield* fs.readDirectory(hooks).pipe(Effect.orElseSucceed(() => [] as string[]))
            return names.filter((name) => name.endsWith(".json")).map((name) => path.join(hooks, name))
          }),
        { concurrency: "unbounded" },
      ).pipe(Effect.map((lists) => lists.flat().toSorted()))
    })

    const loadFile = Effect.fnUntraced(function* (file: string) {
      const text = yield* fs.readFileStringSafe(file).pipe(Effect.orElseSucceed(() => undefined))
      if (text === undefined) return []
      const parsed = yield* Schema.decodeUnknownEffect(Schema.fromJsonString(Document))(text).pipe(
        Effect.orElseSucceed(() => ({ hooks: {} }) as typeof Document.Type),
      )
      const list: Entry[] = []
      for (const [event, groups] of Object.entries(parsed.hooks)) {
        for (const group of groups) {
          const pattern = group.matcher !== undefined && group.matcher !== "" && group.matcher !== "*" ? group.matcher : undefined
          const matcher =
            pattern === undefined
              ? undefined
              : yield* Effect.try(() => new RegExp(`^(?:${pattern})$`, "u")).pipe(Effect.orElseSucceed(() => undefined))
          if (pattern !== undefined && matcher === undefined) continue
          for (const command of group.hooks)
            list.push({ event, command: command.command, timeout: command.timeout ?? defaultTimeout, matcher })
        }
      }
      return list
    })

    const run = (entry: Entry, payload: Record<string, unknown>) =>
      Effect.gen(function* () {
        const resolved = yield* shell.resolve({ priority: "config" })
        const result = yield* processes
          .run(ChildProcess.make(resolved, ShellSelect.args(resolved, entry.command), { cwd: location.directory }), {
            combineOutput: true,
            timeout: `${entry.timeout} millis`,
            stdin: JSON.stringify(payload),
          })
          .pipe(Effect.result)
        if (result._tag === "Failure") return { output: "", blocked: false, message: result.failure.message }
        const output = (result.success.output ?? result.success.stdout).toString("utf8").trim()
        return {
          output,
          blocked: result.success.exitCode === 2,
          message: result.success.exitCode === 0 ? undefined : output || `Hook exited ${result.success.exitCode}`,
        }
      })

    const entries = (yield* Effect.forEach(yield* discover, loadFile, { concurrency: "unbounded" })).flat()
    const skipped = [...new Set(entries.filter((entry) => !supported.has(entry.event)).map((entry) => entry.event))]
    if (skipped.length > 0) yield* Effect.logInfo("hooks skipped", { events: skipped })

    const matching = (event: string, name?: string) =>
      entries.filter(
        (entry) => entry.event === event && (entry.matcher === undefined || (name !== undefined && entry.matcher.test(name))),
      )

    const base = (sessionID: string) => ({ session_id: sessionID, cwd: location.directory, permission_mode: "default" })

    yield* ctx.tool.hook("execute.before", (event) => {
      const payload = {
        ...base(event.sessionID),
        hook_event_name: "PreToolUse",
        tool_name: event.tool,
        tool_input: event.input ?? {},
      }
      return Effect.gen(function* () {
        for (const entry of matching("PreToolUse", event.tool)) {
          const result = yield* run(entry, payload)
          if (result.blocked)
            return yield* Effect.fail(new Tool.Error({ message: result.message || "Hook blocked this tool call" }))
          const reason = denyReason(result.output)
          if (reason !== undefined) return yield* Effect.fail(new Tool.Error({ message: reason }))
        }
      })
    })

    yield* ctx.tool.hook("execute.after", (event) => {
      const payload = {
        ...base(event.sessionID),
        hook_event_name: "PostToolUse",
        tool_name: event.tool,
        tool_input: event.input ?? {},
        tool_response: event.status === "completed" ? event.result : { error: event.error.message },
      }
      return Effect.forEach(matching("PostToolUse", event.tool), (entry) => run(entry, payload), { discard: true })
    })

    yield* ctx.session.hook("prompt", (event) => {
      const payload = { ...base(event.sessionID), hook_event_name: "UserPromptSubmit", prompt: event.prompt.text }
      return Effect.gen(function* () {
        for (const entry of matching("UserPromptSubmit")) {
          const result = yield* run(entry, payload)
          if (!result.output) continue
          event.prompt.text = [event.prompt.text, result.output].filter(Boolean).join("\n\n")
        }
      })
    })

    yield* ctx.session.hook("experimental.idle", (event) => {
      const payload = { ...base(event.sessionID), hook_event_name: "Stop" }
      return Effect.forEach(
        [...matching("Stop"), ...matching("SessionEnd"), ...matching("SubagentStop")],
        (entry) => run(entry, payload),
        { discard: true },
      )
    })
  }),
})

/** Claude Code's JSON decision in a hook's stdout, when it denies the call. */
function denyReason(output: string) {
  if (!output.startsWith("{")) return undefined
  const parsed = Schema.decodeUnknownOption(
    Schema.fromJsonString(
      Schema.Struct({
        hookSpecificOutput: Schema.Struct({
          permissionDecision: Schema.Literal("deny"),
          permissionDecisionReason: Schema.String.pipe(Schema.optional),
        }),
      }),
    ),
  )(output)
  if (Option.isNone(parsed)) return undefined
  return parsed.value.hookSpecificOutput.permissionDecisionReason ?? "Hook denied this tool call"
}
