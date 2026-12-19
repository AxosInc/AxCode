export * as LspTool from "./lsp.js"

import { ToolFailure } from "@axcode/ai/effect"
import type { Context } from "@axcode/plugin/effect/plugin"
import { Effect, Schema } from "effect"
import path from "node:path"
import { Environment } from "../../environment/index.js"
import { FileAccess } from "../../file-access.js"
import { Location } from "../../location.js"
import { Lsp } from "../../lsp.js"
import { Permission } from "../../permission.js"
import { toolFailure } from "../runtime.js"

export const name = "lsp"

export const PositionOutput = Schema.Struct({
  line: Schema.Number,
  character: Schema.Number,
})

export const RangeOutput = Schema.Struct({
  start: PositionOutput,
  end: PositionOutput,
})

export const DiagnosticOutput = Schema.Struct({
  path: Schema.String,
  server: Schema.String,
  range: RangeOutput,
  message: Schema.String,
  severity: Schema.optional(Schema.Number),
  code: Schema.optional(Schema.Union([Schema.String, Schema.Number])),
  source: Schema.optional(Schema.String),
})

export const LocationOutput = Schema.Struct({
  path: Schema.String,
  range: RangeOutput,
})

export const DiagnosticsInput = Schema.Struct({
  path: Schema.optionalKey(Schema.String).annotate({
    description: "File or directory to inspect. Omit to inspect the whole active project.",
  }),
})

export const DiagnosticsToolOutput = Schema.Struct({
  files: Schema.Number,
  truncated: Schema.Boolean,
  servers: Schema.Array(Schema.String),
  diagnostics: Schema.Array(DiagnosticOutput),
})

export const LocationInput = Schema.Struct({
  path: Schema.String.annotate({ description: "Path to the source file" }),
  line: Schema.Number.annotate({ description: "1-based line number" }),
  character: Schema.Number.annotate({ description: "1-based column number" }),
})

export const ReferencesInput = Schema.Struct({
  path: Schema.String.annotate({ description: "Path to the source file" }),
  line: Schema.Number.annotate({ description: "1-based line number" }),
  character: Schema.Number.annotate({ description: "1-based column number" }),
  includeDeclaration: Schema.optionalKey(Schema.Boolean).annotate({
    description: "Include the declaration itself in the results (default: true)",
  }),
})

const toZeroBased = (value: number) => (Number.isInteger(value) && value >= 1 ? value - 1 : undefined)


const severityLabel = (severity: number | undefined) => {
  if (severity === 1) return "error"
  if (severity === 2) return "warning"
  if (severity === 3) return "info"
  if (severity === 4) return "hint"
  return "diagnostic"
}

const mapLspError = (label: string) => (error: unknown) =>
  error instanceof Lsp.LspError ? new ToolFailure({ message: error.message }) : toolFailure(label)(error)

export const Plugin = {
  id: "opencode.tool.lsp",
  effect: Effect.fn("LspTool.Plugin")(function* (ctx: Context) {
    const lsp = yield* Lsp.Service
    const access = yield* FileAccess.Service
    const location = yield* Location.Service
    const permission = yield* Permission.Service

    const display = (file: string) => {
      const relative = path.relative(location.directory, file)
      if (relative === "" || relative.startsWith("..") || path.isAbsolute(relative)) return file
      return relative
    }

    const authorize = (
      action: string,
      target: FileAccess.Target,
      context: FileAccess.Invocation,
      metadata: Record<string, unknown>,
    ) =>
      Effect.gen(function* () {
        yield* access.authorizeExternal([target], context)
        yield* permission.assert({
          action,
          resources: [target.resource],
          save: ["*"],
          metadata,
          ...Permission.invocation(context),
        })
      })

    const diagnosticsLines = (result: {
      readonly diagnostics: ReadonlyArray<{
        readonly path: string
        readonly server: string
        readonly range: { readonly start: { readonly line: number; readonly character: number } }
        readonly message: string
        readonly severity?: number
      }>
      readonly servers: readonly string[]
    }) => {
      if (result.diagnostics.length === 0) {
        return result.servers.length === 0 ? "No language servers configured." : "No diagnostics reported."
      }
      return result.diagnostics
        .map(
          (item) =>
            `${display(item.path)}:${item.range.start.line + 1}:${item.range.start.character + 1} [${severityLabel(item.severity)}] ${item.server}: ${item.message}`,
        )
        .join("\n")
    }

    const locationsLines = (locations: ReadonlyArray<{ readonly path: string; readonly range: { readonly start: { readonly line: number; readonly character: number } } }>) =>
      locations.length === 0
        ? "No locations found."
        : locations
            .map((item) => `${display(item.path)}:${item.range.start.line + 1}:${item.range.start.character + 1}`)
            .join("\n")

    yield* ctx.tool
      .transform((editor) => {
        editor.add({
          name: "lsp_diagnostics",
          options: { codemode: false },
          description:
            "Report language server diagnostics for a file, a directory, or the whole active project. Omit path to check the project.",
          input: DiagnosticsInput,
          output: DiagnosticsToolOutput,
          execute: (input, context) =>
            Effect.gen(function* () {
              const target = yield* access.resolve({ path: input.path ?? "." })
              yield* authorize("lsp_diagnostics", target, context, { path: input.path })
              const type = yield* Environment.typeFollowing(target.environment.files, target.absolute).pipe(
                Effect.catch((error) => toolFailure(`Unable to inspect ${input.path ?? "."}`)(error)),
              )
              if (type === "directory") {
                const result = yield* lsp.projectDiagnostics(target).pipe(
                  Effect.map((value) => ({
                    files: value.files,
                    truncated: value.truncated,
                    servers: [...value.servers],
                    diagnostics: [...value.diagnostics],
                  })),
                  Effect.mapError(mapLspError("Unable to collect LSP diagnostics")),
                )
                return {
                  output: result,
                  content: [
                    `Checked ${result.files} file(s)${result.truncated ? " (truncated)" : ""}.`,
                    diagnosticsLines(result),
                  ].join("\n"),
                  metadata: { files: result.files, truncated: result.truncated, servers: result.servers },
                }
              }
              const result = yield* lsp.diagnostics(target).pipe(
                Effect.map((value) => ({
                  files: 1,
                  truncated: false,
                  servers: [...value.servers],
                  diagnostics: [...value.diagnostics],
                })),
                Effect.mapError(mapLspError("Unable to collect LSP diagnostics")),
              )
              return {
                output: result,
                content: diagnosticsLines(result),
                metadata: { server: result.servers, count: result.diagnostics.length },
              }
            }).pipe(Effect.mapError((error) => (error instanceof ToolFailure ? error : toolFailure("Unable to collect LSP diagnostics")(error)))),
        })

        editor.add({
          name: "lsp_definition",
          options: { codemode: false },
          description: "Find the definition of a symbol at a 1-based line and column using configured language servers.",
          input: LocationInput,
          output: Schema.Array(LocationOutput),
          execute: (input, context) =>
            Effect.gen(function* () {
              const line = toZeroBased(input.line)
              const character = toZeroBased(input.character)
              if (line === undefined) return yield* new ToolFailure({ message: "line must be a positive integer" })
              if (character === undefined) return yield* new ToolFailure({ message: "character must be a positive integer" })
              const target = yield* access.resolve({ path: input.path, kind: "file" })
              yield* authorize("lsp_definition", target, context, {
                path: input.path,
                line: input.line,
                character: input.character,
              })
              const locations = yield* lsp.definition(target, { line, character }).pipe(
                Effect.map((items) => items.map((item) => ({ path: item.path, range: item.range }))),
                Effect.mapError(mapLspError("Unable to find definition")),
              )
              return {
                output: locations,
                content: locationsLines(locations),
                metadata: { count: locations.length },
              }
            }).pipe(Effect.mapError((error) => (error instanceof ToolFailure ? error : toolFailure("Unable to find definition")(error)))),
        })

        editor.add({
          name: "lsp_references",
          options: { codemode: false },
          description: "Find references to a symbol at a 1-based line and column using configured language servers.",
          input: ReferencesInput,
          output: Schema.Array(LocationOutput),
          execute: (input, context) =>
            Effect.gen(function* () {
              const line = toZeroBased(input.line)
              const character = toZeroBased(input.character)
              if (line === undefined) return yield* new ToolFailure({ message: "line must be a positive integer" })
              if (character === undefined) return yield* new ToolFailure({ message: "character must be a positive integer" })
              const target = yield* access.resolve({ path: input.path, kind: "file" })
              yield* authorize("lsp_references", target, context, {
                path: input.path,
                line: input.line,
                character: input.character,
                includeDeclaration: input.includeDeclaration,
              })
              const locations = yield* lsp.references(target, { line, character }, input.includeDeclaration ?? true).pipe(
                Effect.map((items) => items.map((item) => ({ path: item.path, range: item.range }))),
                Effect.mapError(mapLspError("Unable to find references")),
              )
              return {
                output: locations,
                content: locationsLines(locations),
                metadata: { count: locations.length },
              }
            }).pipe(Effect.mapError((error) => (error instanceof ToolFailure ? error : toolFailure("Unable to find references")(error)))),
        })
      })
      .pipe(Effect.orDie)
  }),
}
