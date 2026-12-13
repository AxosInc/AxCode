export * as Command from "./command.js"

import { Command } from "@axcode/schema/command"
import type { PromptInput } from "@axcode/schema/prompt-input"
import type { Session } from "@axcode/schema/session"
import type { SessionInbox } from "@axcode/schema/session-inbox"
import { makeLocationNode } from "@axcode/util/effect/app-node"
import { Context, Effect, Layer, Schema } from "effect"
import { Bus } from "./bus.js"
import { State } from "./state.js"

export const Info = Command.Info
export type Info = Command.Info
export { Event } from "@axcode/schema/command"

export interface Invocation {
  readonly sessionID: Session.ID
  readonly prompt: PromptInput.Prompt
  readonly delivery: SessionInbox.Delivery
}

export interface Definition {
  readonly name: string
  readonly description?: string
  readonly kind?: Command.Kind
  readonly source?: Command.Source
  readonly plugin?: string
  readonly argumentHint?: string
  readonly aliases?: readonly string[]
  readonly hidden?: boolean
  readonly execute: (input: Invocation) => Effect.Effect<void, unknown>
}

export type Editor = {
  add: (definition: Definition) => void
}

export const precedence: Record<Command.Source, number> = {
  builtin: 0,
  mcp: 1,
  skill: 2,
  plugin: 3,
  marketplace: 4,
  config: 5,
  user: 6,
  project: 7,
}

export const reserved: ReadonlySet<string> = new Set([
  "model",
  "connect",
  "reload",
  "agent",
  "preset",
  "new",
  "undo",
  "redo",
  "compact",
  "fork",
  "export",
  "open",
  "mcp",
  "plugin",
])

export class NotFoundError extends Schema.TaggedError<NotFoundError>()("Command.NotFoundError", {
  command: Schema.String,
  message: Schema.String,
}) {}

export class ExecutionError extends Schema.TaggedError<ExecutionError>()("Command.ExecutionError", {
  command: Schema.String,
  message: Schema.String,
}) {}

export interface Interface extends State.Transformable<Editor> {
  readonly get: (name: string) => Effect.Effect<Info | undefined>
  readonly list: () => Effect.Effect<Info[]>
  readonly execute: (input: {
    readonly name: string
    readonly invocation: Invocation
  }) => Effect.Effect<void, NotFoundError | ExecutionError>
}

export class Service extends Context.Service<Service, Interface>()("@opencode/Command") {}

function resolve(commands: Map<string, Definition>, name: string) {
  return commands.get(name) ?? Array.from(commands.values()).find((definition) => definition.aliases?.includes(name))
}

export const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const bus = yield* Bus.Service
    const info = (definition: Definition) =>
      Info.make({
        name: definition.name,
        kind: definition.kind ?? "prompt",
        source: definition.source ?? "builtin",
        ...(definition.description === undefined ? {} : { description: definition.description }),
        ...(definition.plugin === undefined ? {} : { plugin: definition.plugin }),
        ...(definition.argumentHint === undefined ? {} : { argumentHint: definition.argumentHint }),
        ...(definition.aliases === undefined ? {} : { aliases: definition.aliases }),
        ...(definition.hidden === undefined ? {} : { hidden: definition.hidden }),
      })
    const state = State.create<Map<string, Definition>, Editor>({
      name: "command",
      initial: () => new Map(),
      editor: (editor) => ({
        add: (definition) => {
          if (reserved.has(definition.name) && definition.source !== "builtin") return
          const current = editor.get(definition.name)
          if (current && precedence[definition.source ?? "builtin"] < precedence[current.source ?? "builtin"]) return
          editor.set(definition.name, definition)
        },
      }),
      notify: State.changes(
        (commands) => Array.from(commands.values(), info),
        () => bus.publish(Command.Event.Updated, {}).pipe(Effect.asVoid),
      ),
    })

    return Service.of({
      reload: state.reload,
      transform: state.transform,
      get: Effect.fn("Command.get")((name) =>
        Effect.sync(() => {
          const definition = resolve(state.get(), name)
          return definition ? info(definition) : undefined
        }),
      ),
      list: Effect.fn("Command.list")(() => Effect.sync(() => Array.from(state.get().values(), info))),
      execute: Effect.fn("Command.execute")(function* (input) {
        const definition = resolve(state.get(), input.name)
        if (!definition)
          return yield* new NotFoundError({ command: input.name, message: `Command not found: ${input.name}` })
        return yield* definition.execute(input.invocation).pipe(
          Effect.tapError((error) => Effect.logError("command execution failed", { command: definition.name, error })),
          Effect.mapError((error) => new ExecutionError({ command: definition.name, message: errorMessage(error) })),
        )
      }),
    })
  }),
)

export const node = makeLocationNode({
  service: Service,
  layer,
  deps: [Bus.node],
})

/** Splits a command's argument text on whitespace, keeping quoted strings and `[Image N]` placeholders whole. */
export function parseArguments(input: string) {
  return (input.match(argsRegex) ?? []).map((argument) => argument.replace(quoteTrimRegex, ""))
}

const argsRegex = /(?:\[Image\s+\d+\]|"[^"]*"|'[^']*'|[^\s"']+)/gi
const quoteTrimRegex = /^["']|["']$/g

function errorMessage(error: unknown) {
  if (error instanceof Error) return error.message
  if (typeof error === "string") return error
  if (error && typeof error === "object" && "message" in error && typeof error.message === "string")
    return error.message
  return "Command execution failed"
}
