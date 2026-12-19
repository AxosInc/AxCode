export * as ConfigCommandPlugin from "./command.js"

import { define } from "@axcode/plugin/effect/plugin"
import type { Entry } from "@axcode/schema/config"
import { ConfigCommand } from "@axcode/schema/config/command"
import { AppProcess } from "@axcode/util/process"
import path from "path"
import { Effect, Result, SchemaIssue, SchemaParser, Stream } from "effect"
import { ChildProcess } from "effect/process"
import { Agent } from "../../agent.js"
import { Command } from "../../command.js"
import { Config } from "../../config.js"
import { Location } from "../../location.js"
import { Session } from "../../session.js"
import { SubagentJob } from "../../session/subagent-job.js"
import { ShellSelect } from "../../shell/select.js"
import { FSUtil } from "@axcode/util/fs-util"
import { Global } from "@axcode/util/global"
import { ConfigMarkdown } from "../markdown.js"
import { ConfigEntryObserver } from "./entry-observer.js"
import { ClaudePlugins } from "../../claude-plugins.js"

const decodeCommand = SchemaParser.decodeUnknownResult(ConfigCommand.Info)
const formatIssue = SchemaIssue.makeFormatterDefault()

export const Plugin = define({
  id: "opencode.config.command",
  effect: Effect.fn(function* (ctx) {
    const config = yield* Config.Service
    const fs = yield* FSUtil.Service
    const global = yield* Global.Service
    const loadEntry = Effect.fnUntraced(function* (entry: Entry) {
      if (entry.type === "document") return [{ commands: entry.info.commands, source: "config" as const }]
      if (entry.type !== "directory") return []
      const commands = yield* loadDirectory(fs, entry.path)
      return [
        {
          commands: Object.fromEntries(commands.map((command) => [command.name, command.info])),
          source: FSUtil.contains(global.config, entry.path) ? ("user" as const) : ("project" as const),
        },
      ]
    })
    const location = yield* Location.Service
    const loadPlugins = Effect.fnUntraced(function* () {
      const plugins = yield* ClaudePlugins.load(fs, global.home, location.directory)
      const documents: { commands: Record<string, ConfigCommand.Info>; source: "plugin"; plugin: string }[] = []
      for (const plugin of plugins) {
        for (const root of ClaudePlugins.roots(plugin).commands) {
          const commands = yield* loadDirectory(fs, root, plugin.name)
          if (commands.length === 0) continue
          documents.push({
            commands: Object.fromEntries(commands.map((command) => [command.name, command.info])),
            source: "plugin",
            plugin: plugin.name,
          })
        }
      }
      return documents
    })
    const processes = yield* AppProcess.Service
    const shell = yield* ShellSelect.Service
    const sessions = yield* Session.Service
    const agents = yield* Agent.Service
    const subagents = yield* SubagentJob.Service
    const compatibility = () =>
      config.compatibility
        ? config.compatibility()
        : Effect.succeed({ claude: [] as readonly string[], agents: [] as readonly string[] })
    const loadCompatibility = Effect.fnUntraced(function* () {
      const roots = yield* compatibility()
      const documents: { commands: Record<string, ConfigCommand.Info>; source: "user" | "project" }[] = []
      for (const root of [...roots.claude, ...roots.agents]) {
        const commands = yield* loadDirectory(fs, root)
        if (commands.length === 0) continue
        documents.push({
          commands: Object.fromEntries(commands.map((command) => [command.name, command.info])),
          source: path.dirname(root) === global.home ? "user" : "project",
        })
      }
      return documents
    })
    const load = Effect.fn("ConfigCommandPlugin.load")(function* () {
      const configured = yield* Effect.forEach(yield* config.entries(), loadEntry).pipe(
        Effect.map((documents) => documents.flat()),
      )
      return [...configured, ...(yield* loadCompatibility()), ...(yield* loadPlugins())]
    })
    const loaded = yield* ConfigEntryObserver.observeSources({
      config,
      event: ctx.event,
      directories: sourceDirectories,
      load,
      reload: ctx.command.reload(),
    })
    yield* config.changes().pipe(
      Stream.filterEffect((update) =>
        Effect.map(compatibility(), (roots) =>
          [...roots.claude, ...roots.agents].some(
            (root) => FSUtil.contains(root, update.path) || path.basename(update.path) === path.basename(root),
          ),
        ),
      ),
      Stream.debounce("100 millis"),
      Stream.runForEach(() =>
        load().pipe(
          Effect.tap((documents) => Effect.sync(() => (loaded.documents = documents))),
          Effect.andThen(ctx.command.reload()),
        ),
      ),
      Effect.forkScoped({ startImmediately: true }),
    )
    yield* ctx.command.transform((editor) => {
      for (const document of loaded.documents) {
        for (const [name, command] of Object.entries(document.commands ?? {})) {
          const subagent = command.subagent ?? command.subtask
          editor.add({
            name,
            description: command.description,
            source: document.source,
            plugin: "plugin" in document ? document.plugin : undefined,
            argumentHint: command["argument-hint"],
            aliases: typeof command.aliases === "string" ? [command.aliases] : command.aliases,
            hidden: command["user-invocable"] === false ? true : undefined,
            execute: (input) =>
              Effect.gen(function* () {
                const agent = command.agent === undefined ? undefined : Agent.ID.make(command.agent)
                const commandAgent = agent === undefined ? undefined : (yield* ctx.agent.get({ agentID: agent })).data
                const model =
                  command.model === undefined
                    ? commandAgent?.model
                    : {
                        id: command.model.model,
                        providerID: command.model.providerID,
                        ...(command.model.variant === undefined ? {} : { variant: command.model.variant }),
                      }
                const text = yield* evaluateTemplate(command.template, input.prompt.text, {
                  location,
                  processes,
                  shell,
                })
                if (subagent ?? commandAgent?.mode === "subagent") {
                  const parent = yield* sessions.get(input.sessionID)
                  const selected = yield* agents.select(agent ?? parent.agent)
                  const child = yield* sessions.create({
                    parentID: parent.id,
                    title: command.description ?? name,
                    agent: selected.id,
                    model: model ?? selected.info?.model ?? parent.model,
                  })
                  yield* sessions.prompt({
                    ...input.prompt,
                    sessionID: child.id,
                    text: ["You are a subagent spawned by another session.", text].join("\n"),
                    resume: false,
                  })
                  const recovery = {
                    kind: "subagent" as const,
                    parentSessionID: parent.id,
                    childSessionID: child.id,
                    agent: selected.id,
                    description: command.description ?? name,
                  }
                  yield* subagents.start(recovery)
                  return
                }
                if (agent !== undefined) {
                  const session = yield* ctx.session.get({ sessionID: input.sessionID })
                  if (session.agent !== agent) yield* ctx.session.switchAgent({ sessionID: input.sessionID, agent })
                }
                if (model !== undefined) yield* ctx.session.switchModel({ sessionID: input.sessionID, model })
                yield* ctx.session.prompt({
                  ...input.prompt,
                  sessionID: input.sessionID,
                  text,
                  delivery: input.delivery,
                })
              }).pipe(Effect.asVoid),
          })
        }
      }
    })
  }),
})

// Keep in sync with the loadDirectory scan pattern and the name-strip regex in decode.
const sourceDirectories = ["command", "commands"] as const

function loadDirectory(fs: FSUtil.Interface, directory: string, prefix?: string) {
  return Effect.gen(function* () {
    const files = yield* fs
      .scan("{command,commands}/**/*.md", { cwd: directory, absolute: true, dot: true, symlink: true })
      .pipe(Effect.orElseSucceed(() => [] as string[]))
    return yield* Effect.forEach(files.toSorted(), (filepath) =>
      fs.readFileStringSafe(filepath).pipe(
        Effect.flatMap((content) => (content === undefined ? Effect.undefined : decode(directory, filepath, content, prefix))),
        Effect.orElseSucceed(() => undefined),
      ),
    ).pipe(
      Effect.map((commands) =>
        commands.filter((command): command is { name: string; info: ConfigCommand.Info } => command !== undefined),
      ),
    )
  })
}

const decode = Effect.fnUntraced(function* (directory: string, filepath: string, content: string, prefix?: string) {
  const markdown = ConfigMarkdown.parseOption(content)
  if (!markdown) {
    yield* Effect.logWarning("command file skipped", { filepath, reason: "markdown" })
    return
  }
  const data = { ...ConfigMarkdown.joinLegacyVariant(markdown.data) }
  // Claude Code commands name a model by shorthand (`model: sonnet`), which is not a `provider/model` reference
  // here. Drop the field so the command runs on the session's model instead of the whole file failing to decode.
  if (typeof data.model === "string" && !data.model.includes("/")) delete data.model
  const info = decodeCommand({
    ...data,
    template: markdown.content.trim(),
  })
  if (Result.isFailure(info)) {
    yield* Effect.logWarning("command file skipped", {
      filepath,
      reason: "frontmatter",
      issue: formatIssue(info.failure),
    })
    return
  }
  const name = path
    .relative(directory, filepath)
    .replaceAll("\\", "/")
    .replace(/^(command|commands)\//, "")
    .replace(/\.md$/, "")
  return {
    name: prefix === undefined ? name : `${prefix}/${name}`,
    info: info.success,
  }
})

function evaluateTemplate(
  template: string,
  input: string,
  services: {
    readonly location: Location.Info
    readonly processes: AppProcess.Interface
    readonly shell: ShellSelect.Interface
  },
) {
  return Effect.gen(function* () {
    const args = Command.parseArguments(input)
    const placeholders = template.match(placeholderRegex) ?? []
    const last = Math.max(0, ...placeholders.map((item) => Number(item.slice(1))))
    const withArguments = template.replaceAll(argumentRegex, (match, index) => {
      if (match === "$ARGUMENTS") return input
      const position = Number(index)
      const argIndex = position - 1
      if (argIndex >= args.length) return ""
      if (position === last) return args.slice(argIndex).join(" ")
      return args[argIndex]
    })
    const text =
      placeholders.length === 0 && !template.includes("$ARGUMENTS") && input.trim()
        ? `${withArguments}\n\n${input}`.trim()
        : withArguments.trim()
    const matches = Array.from(text.matchAll(shellRegex))
    if (matches.length === 0) return text
    const shell = yield* services.shell.resolve({ priority: "config" })
    const outputs = yield* Effect.forEach(
      matches,
      (match) => {
        const source = match[1] ?? ""
        return services.processes
          .run(
            ChildProcess.make(shell, ShellSelect.args(shell, source), {
              cwd: services.location.directory,
              stdin: "ignore",
            }),
            { combineOutput: true },
          )
          .pipe(
            Effect.map((result) => (result.output ?? Buffer.concat([result.stdout, result.stderr])).toString("utf8")),
            Effect.mapError(
              (error) => new Error(`Shell interpolation failed for ${JSON.stringify(source)}: ${error.message}`),
            ),
          )
      },
      { concurrency: 2 },
    )
    const iterator = outputs[Symbol.iterator]()
    return text.replace(shellRegex, () => iterator.next().value ?? "")
  })
}

const placeholderRegex = /\$([1-9]\d*)/g
const argumentRegex = /\$(?:ARGUMENTS|([1-9]\d*))/g
const shellRegex = /!`([^`]+)`/g
