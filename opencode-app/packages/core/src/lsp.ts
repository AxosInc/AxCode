export * as Lsp from "./lsp.js"

import { AbsolutePath } from "./schema.js"
import { Bus } from "./bus.js"
import { Config } from "./config.js"
import { Environment } from "./environment/index.js"
import type { FileAccess } from "./file-access.js"
import { Location } from "./location.js"
import { LspEvent } from "@axcode/schema/lsp-event"
import { makeLocationNode } from "@axcode/util/effect/app-node"
import { isDeepStrictEqual } from "node:util"
import {
  Cause,
  Context,
  Deferred,
  Duration,
  Effect,
  Exit,
  Layer,
  Option,
  Queue,
  Schema,
  Scope,
  Stream,
} from "effect"
import { ChildProcess } from "effect/process"
import type { ChildProcessHandle } from "effect/process/ChildProcessSpawner"
import { KeyedMutex } from "./effect/keyed-mutex.js"
import { ConfigLsp } from "./lsp/config.js"
import type { ServerConfig } from "./lsp/config.js"
import { LspProtocol } from "./lsp/protocol.js"
import type { Framer, JsonRpcId, JsonRpcMessage, JsonRpcRequest, JsonRpcResponse } from "./lsp/protocol.js"
import { LspUri } from "./lsp/uri.js"

export interface Position {
  readonly line: number
  readonly character: number
}

export interface Range {
  readonly start: Position
  readonly end: Position
}

export interface Diagnostic {
  readonly path: string
  readonly server: string
  readonly range: Range
  readonly message: string
  readonly severity?: number
  readonly code?: string | number
  readonly source?: string
}

export interface DiagnosticLocation {
  readonly path: string
  readonly range: Range
}

export interface DiagnosticsResult {
  readonly diagnostics: readonly Diagnostic[]
  readonly servers: readonly string[]
}

export interface ProjectDiagnosticsResult extends DiagnosticsResult {
  readonly files: number
  readonly truncated: boolean
}

export class LspError extends Schema.TaggedError<LspError>()("Lsp.Error", {
  message: Schema.String,
  server: Schema.optional(Schema.String),
  code: Schema.optional(Schema.Number),
}) {}

export interface Interface {
  readonly diagnostics: (target: FileAccess.Target) => Effect.Effect<DiagnosticsResult, LspError>
  readonly projectDiagnostics: (target: FileAccess.Target) => Effect.Effect<ProjectDiagnosticsResult, LspError>
  readonly definition: (
    target: FileAccess.Target,
    position: Position,
  ) => Effect.Effect<readonly DiagnosticLocation[], LspError>
  readonly references: (
    target: FileAccess.Target,
    position: Position,
    includeDeclaration?: boolean,
  ) => Effect.Effect<readonly DiagnosticLocation[], LspError>
  readonly sync: (target: FileAccess.Target, content: string) => Effect.Effect<void>
  readonly close: (target: FileAccess.Target) => Effect.Effect<void>
}

export class Service extends Context.Service<Service, Interface>()("@opencode/Lsp") {}

interface OpenDocument {
  readonly uri: string
  readonly path: string
  readonly languageId: string
  version: number
  content: string
}

interface ServerEntry {
  config: ServerConfig
  readonly scope: Scope.Closeable
  readonly outgoing: Queue.Queue<Uint8Array, Cause.Done>
  readonly started: Deferred.Deferred<void, LspError>
  readonly pending: Map<JsonRpcId, Deferred.Deferred<JsonRpcResponse, LspError>>
  readonly open: Map<string, OpenDocument>
  readonly diagnostics: Map<string, readonly Diagnostic[]>
  readonly waiters: Map<string, Set<Deferred.Deferred<void>>>
  readonly framer: Framer
  phase: "starting" | "ready" | "failed" | "closed"
  disposed: boolean
  nextId: number
  stderrTail: string
  handle?: ChildProcessHandle
}

const OUTGOING_CAPACITY = 64
const WRITE_TIMEOUT = Duration.seconds(2)
const INITIALIZE_TIMEOUT = Duration.seconds(10)
const REQUEST_TIMEOUT = Duration.seconds(5)
const SHUTDOWN_TIMEOUT = Duration.seconds(1)
const EXIT_TIMEOUT = Duration.seconds(1)
const FORCE_KILL_AFTER = Duration.seconds(2)
const DIAGNOSTICS_WAIT = Duration.seconds(2)
const STDERR_TAIL = 2_000
const MAX_DOCUMENT_BYTES = 4 * 1024 * 1024
const MAX_PROJECT_DOCUMENT_BYTES = 1024 * 1024
const MAX_PROJECT_FILES = 200
const MAX_PROJECT_ENTRIES = 10_000
const MAX_PROJECT_DEPTH = 32

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value)

const errorMessage = (error: unknown) => (error instanceof Error ? error.message : String(error))

const causeToError = (cause: Cause.Cause<unknown>, server: string) => {
  const error = Cause.squash(cause)
  return error instanceof LspError ? error : new LspError({ message: errorMessage(error), server })
}

const sameLaunch = (left: ServerConfig, right: ServerConfig) =>
  isDeepStrictEqual(left.command, right.command) &&
  isDeepStrictEqual(left.env, right.env) &&
  isDeepStrictEqual(left.initialization, right.initialization)

const parsePosition = (value: unknown): Position | undefined => {
  if (!isRecord(value)) return
  const line = value.line
  const character = value.character
  if (typeof line !== "number" || !Number.isInteger(line) || line < 0) return
  if (typeof character !== "number" || !Number.isInteger(character) || character < 0) return
  return { line, character }
}

const parseRange = (value: unknown): Range | undefined => {
  if (!isRecord(value)) return
  const start = parsePosition(value.start)
  const end = parsePosition(value.end)
  if (!start || !end) return
  return { start, end }
}

const parseLocation = (value: unknown): DiagnosticLocation | undefined => {
  if (!isRecord(value)) return
  const uri = typeof value.uri === "string" ? value.uri : typeof value.targetUri === "string" ? value.targetUri : undefined
  const range = isRecord(value.range)
    ? parseRange(value.range)
    : isRecord(value.targetSelectionRange)
      ? parseRange(value.targetSelectionRange)
      : isRecord(value.targetRange)
        ? parseRange(value.targetRange)
        : undefined
  if (!uri || !range) return
  return { path: LspUri.fromFileUri(uri), range }
}

const parseLocations = (value: unknown) => {
  if (value === undefined || value === null) return [] as DiagnosticLocation[]
  const items = Array.isArray(value) ? value : [value]
  return items.flatMap((item) => {
    const location = parseLocation(item)
    return location ? [location] : []
  })
}

const dedupeLocations = (locations: readonly DiagnosticLocation[]) => {
  const seen = new Set<string>()
  return locations.filter((location) => {
    const key = `${location.path}:${location.range.start.line}:${location.range.start.character}:${location.range.end.line}:${location.range.end.character}`
    if (seen.has(key)) return false
    seen.add(key)
    return true
  })
}

const parseDiagnostic = (server: string, path: string, value: unknown): Diagnostic | undefined => {
  if (!isRecord(value)) return
  const range = parseRange(value.range)
  const message = value.message
  if (!range || typeof message !== "string") return
  return {
    path,
    server,
    range,
    message,
    ...(typeof value.severity === "number" ? { severity: value.severity } : {}),
    ...(typeof value.code === "string" || typeof value.code === "number" ? { code: value.code } : {}),
    ...(typeof value.source === "string" ? { source: value.source } : {}),
  }
}

const initializeParams = (location: Location.Interface, environment: Environment.Interface, config: ServerConfig) => ({
  processId: typeof process === "undefined" ? null : process.pid,
  clientInfo: { name: "axcode" },
  rootPath: location.directory,
  rootUri: LspUri.toFileUri(location.directory),
  workspaceFolders: [
    {
      uri: LspUri.toFileUri(location.directory),
      name: environment.path.basename(location.directory),
    },
  ],
  capabilities: {
    workspace: {
      configuration: true,
      workspaceFolders: true,
      didChangeConfiguration: { dynamicRegistration: false },
      applyEdit: false,
    },
    textDocument: {
      synchronization: { dynamicRegistration: false, willSave: false, willSaveWaitUntil: false, didSave: true },
      publishDiagnostics: { relatedInformation: true, versionSupport: true },
      definition: { linkSupport: true },
      references: { dynamicRegistration: false },
      diagnostic: { dynamicRegistration: false },
    },
    window: { workDoneProgress: true },
    general: { positionEncodings: ["utf-16"] },
  },
  ...(config.initialization === undefined ? {} : { initializationOptions: config.initialization }),
})

const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const config = yield* Config.Service
    const location = yield* Location.Service
    const environment = yield* Environment.Service
    const bus = yield* Bus.Service
    const root = yield* Effect.scope
    const serversScope = yield* Scope.fork(root, "parallel")
    const locks = KeyedMutex.makeUnsafe<string>()
    const entries = new Map<string, ServerEntry>()

    const resolved = () => Effect.map(config.entries(), (entries) => ConfigLsp.resolve(entries))

    const inScope = (target: FileAccess.Target) => {
      if (target.environment.id !== environment.id) return false
      if (!environment.available) return false
      const relative = target.environment.path.relative(location.directory, target.absolute)
      if (relative === "" || relative === "..") return false
      if (relative.startsWith(`..${target.environment.path.sep}`)) return false
      if (target.environment.path.isAbsolute(relative)) return false
      return true
    }

    const failPending = (entry: ServerEntry, error: LspError) =>
      Effect.gen(function* () {
        const pending = [...entry.pending.values()]
        entry.pending.clear()
        yield* Effect.forEach(pending, (deferred) => Deferred.fail(deferred, error).pipe(Effect.ignore), {
          discard: true,
        })
      })

    const signalAllWaiters = (entry: ServerEntry) =>
      Effect.gen(function* () {
        const waiters = [...entry.waiters.values()].flatMap((set) => [...set])
        entry.waiters.clear()
        yield* Effect.forEach(waiters, (deferred) => Deferred.succeed(deferred, undefined).pipe(Effect.ignore), {
          discard: true,
        })
      })

    const signalWaiters = (entry: ServerEntry, uri: string) =>
      Effect.gen(function* () {
        const waiters = entry.waiters.get(uri)
        if (!waiters) return
        entry.waiters.delete(uri)
        yield* Effect.forEach(waiters, (deferred) => Deferred.succeed(deferred, undefined).pipe(Effect.ignore), {
          discard: true,
        })
      })

    const enqueue = (entry: ServerEntry, message: JsonRpcMessage) =>
      Effect.gen(function* () {
        const offered = yield* Queue.offer(entry.outgoing, LspProtocol.encodeMessage(message)).pipe(
          Effect.timeoutOption(WRITE_TIMEOUT),
        )
        if (Option.isNone(offered) || !offered.value)
          return yield* new LspError({
            message: `Timed out writing to LSP server ${entry.config.name}`,
            server: entry.config.name,
          })
      })

    const sendNotification = (entry: ServerEntry, method: string, params?: unknown) =>
      enqueue(entry, { jsonrpc: "2.0", method, ...(params === undefined ? {} : { params }) })

    const sendRequest = (entry: ServerEntry, method: string, params: unknown, timeout: Duration.Duration) =>
      Effect.gen(function* () {
        const id = entry.nextId++
        const deferred = yield* Deferred.make<JsonRpcResponse, LspError>()
        entry.pending.set(id, deferred)
        yield* enqueue(entry, { jsonrpc: "2.0", id, method, ...(params === undefined ? {} : { params }) }).pipe(
          Effect.onError(() =>
            Effect.sync(() => {
              entry.pending.delete(id)
            }),
          ),
        )
        const response = yield* Deferred.await(deferred).pipe(
          Effect.timeoutOption(timeout),
          Effect.ensuring(
            Effect.sync(() => {
              entry.pending.delete(id)
            }),
          ),
        )
        if (Option.isNone(response))
          return yield* new LspError({
            message: `LSP request ${method} timed out on ${entry.config.name}`,
            server: entry.config.name,
          })
        const message = response.value
        if (message.error)
          return yield* new LspError({
            message: `LSP request ${method} failed on ${entry.config.name}: ${message.error.message}`,
            server: entry.config.name,
            code: message.error.code,
          })
        return message.result
      })

    const request = (entry: ServerEntry, method: string, params: unknown, timeout = REQUEST_TIMEOUT) => {
      if (entry.disposed || entry.phase === "failed" || entry.phase === "closed")
        return Effect.fail(
          new LspError({ message: `LSP server ${entry.config.name} is not running`, server: entry.config.name }),
        )
      return sendRequest(entry, method, params, timeout)
    }

    const respond = (entry: ServerEntry, id: JsonRpcId, result: unknown) =>
      enqueue(entry, { jsonrpc: "2.0", id, result }).pipe(
        Effect.catch((error) =>
          Effect.logDebug("lsp response write failed", { server: entry.config.name, error: error.message }),
        ),
      )

    const respondError = (entry: ServerEntry, id: JsonRpcId, code: number, message: string) =>
      enqueue(entry, { jsonrpc: "2.0", id, error: { code, message } }).pipe(
        Effect.catch((error) =>
          Effect.logDebug("lsp error response write failed", { server: entry.config.name, error: error.message }),
        ),
      )

    const handleServerRequest = (entry: ServerEntry, request: JsonRpcRequest) =>
      Effect.gen(function* () {
        const params = isRecord(request.params) ? request.params : {}
        switch (request.method) {
          case "workspace/configuration": {
            const items = Array.isArray(params.items) ? params.items : []
            yield* respond(entry, request.id, items.map(() => null))
            return
          }
          case "workspace/workspaceFolders":
            yield* respond(entry, request.id, [
              { uri: LspUri.toFileUri(location.directory), name: environment.path.basename(location.directory) },
            ])
            return
          case "workspace/applyEdit":
            yield* respond(entry, request.id, { applied: false })
            return
          case "window/showDocument":
            yield* respond(entry, request.id, { success: false })
            return
          case "window/showMessageRequest":
            yield* respond(entry, request.id, null)
            return
          case "client/registerCapability":
          case "client/unregisterCapability":
          case "window/workDoneProgress/create":
          case "workspace/semanticTokens/refresh":
          case "workspace/codeLens/refresh":
          case "workspace/inlayHint/refresh":
          case "workspace/inlineValue/refresh":
          case "workspace/diagnostic/refresh":
            yield* respond(entry, request.id, null)
            return
          default:
            yield* respondError(entry, request.id, -32601, `Method not found: ${request.method}`)
        }
      })

    const handleDiagnostics = (entry: ServerEntry, params: unknown) =>
      Effect.gen(function* () {
        if (!isRecord(params) || typeof params.uri !== "string" || !Array.isArray(params.diagnostics)) return
        const uri = params.uri
        const path = LspUri.fromFileUri(uri)
        const diagnostics = params.diagnostics.flatMap((item) => {
          const diagnostic = parseDiagnostic(entry.config.name, path, item)
          return diagnostic ? [diagnostic] : []
        })
        entry.diagnostics.set(uri, diagnostics)
        yield* signalWaiters(entry, uri)
        yield* bus.publish(LspEvent.Updated, {}).pipe(Effect.ignore)
      })

    const handleMessage = (entry: ServerEntry, message: JsonRpcMessage) =>
      Effect.gen(function* () {
        if (typeof (message as { method?: unknown }).method === "string") {
          if ("id" in message && message.id !== undefined) {
            yield* handleServerRequest(entry, message as JsonRpcRequest)
            return
          }
          const notification = message as { method: string; params?: unknown }
          if (notification.method === "textDocument/publishDiagnostics")
            return yield* handleDiagnostics(entry, notification.params)
          if (notification.method === "window/logMessage") {
            const params = isRecord(notification.params) ? notification.params : {}
            yield* Effect.logDebug("lsp server log", {
              server: entry.config.name,
              message: typeof params.message === "string" ? params.message : undefined,
            })
          }
          return
        }
        const response = message as JsonRpcResponse
        const deferred = entry.pending.get(response.id)
        if (!deferred) {
          yield* Effect.logDebug("lsp response without request", { server: entry.config.name, id: response.id })
          return
        }
        entry.pending.delete(response.id)
        yield* Deferred.succeed(deferred, response).pipe(Effect.ignore)
      })

    const failServer = (entry: ServerEntry, error: LspError) =>
      Effect.gen(function* () {
        if (entry.disposed) return
        entry.disposed = true
        entry.phase = "failed"
        if (entries.get(entry.config.name) === entry) entries.delete(entry.config.name)
        yield* failPending(entry, error)
        yield* signalAllWaiters(entry)
        yield* Deferred.fail(entry.started, error).pipe(Effect.ignore)
        const hadDiagnostics = entry.diagnostics.size > 0
        entry.diagnostics.clear()
        entry.open.clear()
        const stderr = entry.stderrTail.trim()
        yield* Effect.logWarning("lsp server stopped", {
          server: entry.config.name,
          error: error.message,
          ...(stderr === "" ? {} : { stderr }),
        })
        if (hadDiagnostics) yield* bus.publish(LspEvent.Updated, {}).pipe(Effect.ignore)
        yield* Effect.sync(() => Queue.endUnsafe(entry.outgoing))
        yield* Effect.forkIn(Scope.close(entry.scope, Exit.void).pipe(Effect.ignore), root, {
          startImmediately: true,
        })
      })

    const readStdout = (entry: ServerEntry, handle: ChildProcessHandle) =>
      handle.stdout.pipe(
        Stream.runForEach((chunk) =>
          Effect.gen(function* () {
            let messages: JsonRpcMessage[]
            try {
              messages = entry.framer.push(chunk)
            } catch (error) {
              return yield* new LspError({
                message: errorMessage(error),
                server: entry.config.name,
              })
            }
            yield* Effect.forEach(messages, (message) => handleMessage(entry, message), { discard: true })
          }),
        ),
        Effect.catchCause((cause) => failServer(entry, causeToError(cause, entry.config.name))),
        Effect.ensuring(
          failServer(
            entry,
            new LspError({ message: `LSP server ${entry.config.name} closed its stdout`, server: entry.config.name }),
          ),
        ),
      )

    const readStderr = (entry: ServerEntry, handle: ChildProcessHandle) =>
      handle.stderr.pipe(
        Stream.decodeText(),
        Stream.runForEach((chunk) =>
          Effect.sync(() => {
            entry.stderrTail = (entry.stderrTail + chunk).slice(-STDERR_TAIL)
          }),
        ),
        Effect.ignore,
      )

    const startServer = (entry: ServerEntry) =>
      Effect.gen(function* () {
        const command = entry.config.command
        if (command.length === 0)
          return yield* new LspError({ message: `LSP server ${entry.config.name} has no command`, server: entry.config.name })
        const handle = yield* environment.spawner
          .spawn(
            ChildProcess.make(command[0]!, command.slice(1), {
              cwd: location.directory,
              env: { ...entry.config.env },
              extendEnv: true,
              stdin: { stream: Stream.fromQueue(entry.outgoing), endOnDone: true },
              stdout: "pipe",
              stderr: "pipe",
              forceKillAfter: FORCE_KILL_AFTER,
            }),
          )
          .pipe(Scope.provide(entry.scope))
        entry.handle = handle
        yield* Effect.forkIn(readStdout(entry, handle), entry.scope, { startImmediately: true })
        yield* Effect.forkIn(readStderr(entry, handle), entry.scope, { startImmediately: true })
        yield* request(entry, "initialize", initializeParams(location, environment, entry.config), INITIALIZE_TIMEOUT)
        yield* sendNotification(entry, "initialized", {})
        entry.phase = "ready"
        yield* Deferred.succeed(entry.started, undefined)
        yield* Effect.logInfo("lsp server ready", { server: entry.config.name, command: entry.config.command })
      }).pipe(
        Effect.catchCause((cause) => failServer(entry, causeToError(cause, entry.config.name))),
      )

    const shutdownEntry = (entry: ServerEntry, graceful: boolean) =>
      Effect.gen(function* () {
        if (entry.disposed) return
        const ready = entry.phase === "ready"
        entry.disposed = true
        entry.phase = "closed"
        if (entries.get(entry.config.name) === entry) entries.delete(entry.config.name)
        const closed = new LspError({ message: `LSP server ${entry.config.name} stopped`, server: entry.config.name })
        yield* failPending(entry, closed)
        yield* signalAllWaiters(entry)
        yield* Deferred.fail(entry.started, closed).pipe(Effect.ignore)
        if (graceful && ready && entry.handle) {
          yield* Effect.timeoutOption(sendRequest(entry, "shutdown", undefined, SHUTDOWN_TIMEOUT), SHUTDOWN_TIMEOUT).pipe(
            Effect.ignore,
          )
          yield* Effect.timeoutOption(sendNotification(entry, "exit", undefined), SHUTDOWN_TIMEOUT).pipe(Effect.ignore)
        }
        yield* Effect.sync(() => Queue.endUnsafe(entry.outgoing))
        const handle = entry.handle
        if (handle) {
          const exited = yield* Effect.timeoutOption(handle.exitCode.pipe(Effect.ignore), EXIT_TIMEOUT)
          if (Option.isNone(exited)) {
            yield* handle.kill({ killSignal: "SIGTERM", forceKillAfter: FORCE_KILL_AFTER }).pipe(Effect.ignore)
          }
        }
        yield* Scope.close(entry.scope, Exit.void).pipe(Effect.ignore)
      })

    const ensureLocked = (server: ServerConfig) =>
      Effect.gen(function* () {
        const existing = entries.get(server.name)
        if (existing && !existing.disposed && sameLaunch(existing.config, server)) {
          existing.config = server
          const ready = yield* Deferred.await(existing.started).pipe(
            Effect.timeoutOption(Duration.sum(INITIALIZE_TIMEOUT, Duration.seconds(2))),
          )
          if (Option.isNone(ready)) {
            yield* shutdownEntry(existing, false)
            return yield* new LspError({
              message: `LSP server ${server.name} did not initialize`,
              server: server.name,
            })
          }
          return existing
        }
        if (existing) yield* shutdownEntry(existing, true)
        const scope = yield* Scope.fork(serversScope, "parallel")
        const outgoing = yield* Queue.bounded<Uint8Array, Cause.Done>(OUTGOING_CAPACITY)
        const started = yield* Deferred.make<void, LspError>()
        const entry: ServerEntry = {
          config: server,
          scope,
          outgoing,
          started,
          pending: new Map(),
          open: new Map(),
          diagnostics: new Map(),
          waiters: new Map(),
          framer: LspProtocol.createFramer(),
          phase: "starting",
          disposed: false,
          nextId: 1,
          stderrTail: "",
        }
        entries.set(server.name, entry)
        yield* Effect.forkIn(startServer(entry), entry.scope, { startImmediately: true })
        const ready = yield* Deferred.await(started).pipe(
          Effect.timeoutOption(Duration.sum(INITIALIZE_TIMEOUT, Duration.seconds(2))),
        )
        if (Option.isNone(ready)) {
          yield* shutdownEntry(entry, false)
          return yield* new LspError({
            message: `LSP server ${server.name} did not initialize`,
            server: server.name,
          })
        }
        return entry
      })

    const withServer = <A, E>(server: ServerConfig, use: (entry: ServerEntry) => Effect.Effect<A, E>) =>
      locks.withLock(server.name)(
        Effect.gen(function* () {
          const entry = yield* ensureLocked(server)
          return yield* use(entry)
        }),
      )

    const reconcile = (selection: ConfigLsp.Resolved) =>
      Effect.gen(function* () {
        const active = new Map(selection.servers.map((server) => [server.name, server]))
        const stale = [...entries.values()].filter((entry) => {
          const server = active.get(entry.config.name)
          return !selection.enabled || !server || !sameLaunch(entry.config, server)
        })
        yield* Effect.forEach(
          stale,
          (entry) => locks.withLock(entry.config.name)(shutdownEntry(entry, true)),
          { discard: true, concurrency: "unbounded" },
        )
      })

    const awaitPublish = (entry: ServerEntry, uri: string) =>
      Effect.gen(function* () {
        if (entry.diagnostics.has(uri)) return
        const deferred = Deferred.makeUnsafe<void>()
        const waiters = entry.waiters.get(uri) ?? new Set<Deferred.Deferred<void>>()
        waiters.add(deferred)
        entry.waiters.set(uri, waiters)
        yield* Deferred.await(deferred).pipe(
          Effect.timeoutOption(DIAGNOSTICS_WAIT),
          Effect.ensuring(
            Effect.sync(() => {
              const current = entry.waiters.get(uri)
              current?.delete(deferred)
              if (current && current.size === 0) entry.waiters.delete(uri)
            }),
          ),
        )
      })

    const syncDocument = (entry: ServerEntry, target: FileAccess.Target, content: string) =>
      Effect.gen(function* () {
        const uri = LspUri.toFileUri(target.absolute)
        const existing = entry.open.get(uri)
        if (existing && existing.content === content)
          return { changed: false, published: entry.diagnostics.has(uri) }
        const languageId = ConfigLsp.languageId(target.absolute, entry.config.extensions)
        if (existing) {
          const version = existing.version + 1
          yield* sendNotification(entry, "textDocument/didChange", {
            textDocument: { uri, version },
            contentChanges: [{ text: content }],
          })
          existing.version = version
          existing.content = content
        } else {
          yield* sendNotification(entry, "textDocument/didOpen", {
            textDocument: { uri, languageId, version: 1, text: content },
          })
          entry.open.set(uri, { uri, path: target.absolute, languageId, version: 1, content })
        }
        const had = entry.diagnostics.delete(uri)
        if (had) yield* bus.publish(LspEvent.Updated, {}).pipe(Effect.ignore)
        return { changed: true, published: false }
      })

    const readText = (target: FileAccess.Target) =>
      Effect.gen(function* () {
        const result = yield* target.environment.files.read(target.absolute).pipe(
          Effect.mapError(
            (error) =>
              new LspError({
                message: `Unable to read ${target.absolute}: ${errorMessage(error)}`,
              }),
          ),
        )
        if (result.info.size > MAX_DOCUMENT_BYTES)
          return yield* new LspError({
            message: `${target.absolute} is too large for a language server document`,
          })
        return new TextDecoder().decode(result.bytes)
      })

    const sync = (target: FileAccess.Target, content: string) =>
      Effect.gen(function* () {
        if (!inScope(target)) return
        const selection = yield* resolved()
        yield* reconcile(selection)
        if (!selection.enabled) return
        const servers = selection.servers.filter((server) => ConfigLsp.matchesServer(server, target.absolute))
        yield* Effect.forEach(
          servers,
          (server) =>
            withServer(server, (entry) => syncDocument(entry, target, content)).pipe(
              Effect.catch((error) =>
                Effect.logDebug("lsp file sync failed", {
                  server: server.name,
                  file: target.absolute,
                  error: error.message,
                }),
              ),
            ),
          { discard: true, concurrency: "unbounded" },
        )
      })

    const close = (target: FileAccess.Target) =>
      Effect.gen(function* () {
        if (!inScope(target)) return
        const selection = yield* resolved()
        yield* reconcile(selection)
        const uri = LspUri.toFileUri(target.absolute)
        yield* Effect.forEach(
          [...entries.keys()],
          (name) =>
            locks.withLock(name)(
              Effect.gen(function* () {
                const entry = entries.get(name)
                if (!entry || entry.disposed) return
                const opened = entry.open.delete(uri)
                const hadDiagnostics = entry.diagnostics.delete(uri)
                if (opened && entry.phase === "ready")
                  yield* sendNotification(entry, "textDocument/didClose", { textDocument: { uri } }).pipe(
                    Effect.catch((error) =>
                      Effect.logDebug("lsp close failed", { server: name, file: target.absolute, error: error.message }),
                    ),
                  )
                if (hadDiagnostics) yield* bus.publish(LspEvent.Updated, {}).pipe(Effect.ignore)
              }),
            ),
          { discard: true, concurrency: "unbounded" },
        )
      })

    const diagnostics = (target: FileAccess.Target) =>
      Effect.gen(function* () {
        if (!inScope(target)) return { diagnostics: [], servers: [] } satisfies DiagnosticsResult
        const selection = yield* resolved()
        yield* reconcile(selection)
        if (!selection.enabled) return { diagnostics: [], servers: [] } satisfies DiagnosticsResult
        const servers = selection.servers.filter((server) => ConfigLsp.matchesServer(server, target.absolute))
        if (servers.length === 0) return { diagnostics: [], servers: [] } satisfies DiagnosticsResult
        const content = yield* readText(target)
        const uri = LspUri.toFileUri(target.absolute)
        const outcomes = yield* Effect.forEach(
          servers,
          (server) =>
            withServer(server, (entry) =>
              Effect.gen(function* () {
                const synced = yield* syncDocument(entry, target, content)
                if (synced.changed || !synced.published) yield* awaitPublish(entry, uri)
                return { server: server.name, diagnostics: entry.diagnostics.get(uri) ?? [] }
              }),
            ).pipe(
              Effect.map((value) => ({ _tag: "success" as const, value })),
              Effect.catch((error) => Effect.succeed({ _tag: "failure" as const, error })),
            ),
          { concurrency: "unbounded" },
        )
        const successful = outcomes.flatMap((outcome) => (outcome._tag === "success" ? [outcome.value] : []))
        const failures = outcomes.flatMap((outcome) => (outcome._tag === "failure" ? [outcome.error] : []))
        if (successful.length === 0 && failures.length > 0) return yield* failures[0]!
        yield* Effect.forEach(
          failures,
          (error) => Effect.logWarning("lsp diagnostics failed", { server: error.server, error: error.message }),
          { discard: true },
        )
        return {
          diagnostics: successful.flatMap((value) => value.diagnostics),
          servers: successful.map((value) => value.server),
        } satisfies DiagnosticsResult
      })

    const readProjectFile = (target: FileAccess.Target, file: string) =>
      Effect.gen(function* () {
        const result = yield* target.environment.files.read(file).pipe(Effect.catch(() => Effect.succeed(undefined)))
        if (!result) return
        if (result.info.size > MAX_PROJECT_DOCUMENT_BYTES) return
        const content = new TextDecoder().decode(result.bytes)
        if (content.includes("\u0000")) return
        return content
      })

    const collectProjectFiles = (target: FileAccess.Target, servers: readonly ServerConfig[]) =>
      Effect.gen(function* () {
        const queue: Array<{ path: string; depth: number }> = [{ path: target.absolute, depth: 0 }]
        const paths: string[] = []
        let scanned = 0
        let truncated = false
        while (queue.length > 0) {
          const current = queue.shift()!
          if (current.depth > MAX_PROJECT_DEPTH) {
            truncated = true
            continue
          }
          const entries = yield* target.environment.files.list(current.path).pipe(
            Effect.catch((error) =>
              Effect.logDebug("lsp project scan skipped directory", {
                path: current.path,
                error: errorMessage(error),
              }).pipe(Effect.as([] as readonly Environment.DirEntry[])),
            ),
          )
          for (const entry of entries) {
            scanned++
            if (scanned > MAX_PROJECT_ENTRIES) {
              truncated = true
              break
            }
            const full = target.environment.path.join(current.path, entry.name)
            if (entry.type === "directory") {
              if (entry.name === ".git" || entry.name === "node_modules") continue
              queue.push({ path: full, depth: current.depth + 1 })
              continue
            }
            if (entry.type !== "file") continue
            if (!servers.some((server) => ConfigLsp.matchesServer(server, full))) continue
            if (paths.length >= MAX_PROJECT_FILES) {
              truncated = true
              break
            }
            paths.push(full)
          }
          if (truncated) break
        }
        return { paths, truncated }
      })

    const projectDiagnostics = (target: FileAccess.Target) =>
      Effect.gen(function* () {
        if (!inScope(target)) return { diagnostics: [], servers: [], files: 0, truncated: false } satisfies ProjectDiagnosticsResult
        const selection = yield* resolved()
        yield* reconcile(selection)
        if (!selection.enabled) return { diagnostics: [], servers: [], files: 0, truncated: false } satisfies ProjectDiagnosticsResult
        if (selection.servers.length === 0) return { diagnostics: [], servers: [], files: 0, truncated: false } satisfies ProjectDiagnosticsResult
        const collected = yield* collectProjectFiles(target, selection.servers)
        const grouped = new Map<
          string,
          { server: ServerConfig; docs: Array<{ target: FileAccess.Target; uri: string; content: string }> }
        >()
        for (const file of collected.paths) {
          const content = yield* readProjectFile(target, file)
          if (content === undefined) continue
          const relative = target.environment.path.relative(location.directory, file)
          const fileTarget: FileAccess.Target = {
            absolute: AbsolutePath.make(file),
            resource: relative === "" ? file : relative,
            environment: target.environment,
          }
          const uri = LspUri.toFileUri(fileTarget.absolute)
          for (const server of selection.servers) {
            if (!ConfigLsp.matchesServer(server, file)) continue
            const group = grouped.get(server.name) ?? { server, docs: [] }
            group.docs.push({ target: fileTarget, uri, content })
            grouped.set(server.name, group)
          }
        }
        const outcomes = yield* Effect.forEach(
          [...grouped.values()],
          (group) =>
            withServer(group.server, (entry) =>
              Effect.forEach(
                group.docs,
                (doc) => syncDocument(entry, doc.target, doc.content).pipe(Effect.as({ entry, uri: doc.uri })),
                { concurrency: "unbounded" },
              ),
            ).pipe(
              Effect.map((value) => ({ _tag: "success" as const, value })),
              Effect.catch((error) => Effect.succeed({ _tag: "failure" as const, error })),
            ),
          { concurrency: "unbounded" },
        )
        const successful = outcomes.flatMap((outcome) => (outcome._tag === "success" ? [outcome.value] : []))
        const failures = outcomes.flatMap((outcome) => (outcome._tag === "failure" ? [outcome.error] : []))
        if (successful.length === 0 && failures.length > 0) return yield* failures[0]!
        yield* Effect.forEach(
          failures,
          (error) => Effect.logWarning("lsp project diagnostics failed", { server: error.server, error: error.message }),
          { discard: true },
        )
        const waits = successful.flatMap((group) => group.map((doc) => ({ entry: doc.entry, uri: doc.uri })))
        yield* Effect.forEach(waits, (wait) => awaitPublish(wait.entry, wait.uri), { concurrency: "unbounded" })
        const diagnostics = successful.flatMap((group) =>
          group.flatMap((doc) => doc.entry.diagnostics.get(doc.uri) ?? []),
        )
        return {
          diagnostics,
          servers: [...new Set(successful.flat().map((doc) => doc.entry.config.name))],
          files: collected.paths.length,
          truncated: collected.truncated,
        } satisfies ProjectDiagnosticsResult
      })

    const requestLocations = (
      target: FileAccess.Target,
      method: string,
      position: Position,
      includeDeclaration: boolean,
    ) =>
      Effect.gen(function* () {
        if (!inScope(target))
          return yield* new LspError({ message: `File is outside the active workspace: ${target.absolute}` })
        if (!Number.isInteger(position.line) || position.line < 0 || !Number.isInteger(position.character) || position.character < 0)
          return yield* new LspError({ message: "Invalid LSP position" })
        const selection = yield* resolved()
        yield* reconcile(selection)
        if (!selection.enabled || selection.servers.length === 0)
          return yield* new LspError({ message: `No LSP server is configured for ${target.absolute}` })
        const servers = selection.servers.filter((server) => ConfigLsp.matchesServer(server, target.absolute))
        if (servers.length === 0)
          return yield* new LspError({ message: `No LSP server is configured for ${target.absolute}` })
        const content = yield* readText(target)
        const uri = LspUri.toFileUri(target.absolute)
        const params = {
          textDocument: { uri },
          position: { line: position.line, character: position.character },
          ...(method === "textDocument/references" ? { context: { includeDeclaration } } : {}),
        }
        const outcomes = yield* Effect.forEach(
          servers,
          (server) =>
            withServer(server, (entry) =>
              Effect.gen(function* () {
                yield* syncDocument(entry, target, content)
                const result = yield* request(entry, method, params)
                return parseLocations(result)
              }),
            ).pipe(
              Effect.map((value) => ({ _tag: "success" as const, value })),
              Effect.catch((error) => Effect.succeed({ _tag: "failure" as const, error })),
            ),
          { concurrency: "unbounded" },
        )
        const successful = outcomes.flatMap((outcome) => (outcome._tag === "success" ? [outcome.value] : []))
        const failures = outcomes.flatMap((outcome) => (outcome._tag === "failure" ? [outcome.error] : []))
        const unsupported = failures.filter((error) => error.code === -32601)
        const real = failures.filter((error) => error.code !== -32601)
        if (successful.length === 0 && real.length > 0) return yield* real[0]!
        yield* Effect.forEach(
          real,
          (error) => Effect.logWarning("lsp location request failed", { server: error.server, error: error.message }),
          { discard: true },
        )
        yield* Effect.forEach(
          unsupported,
          (error) =>
            Effect.logDebug("lsp location request unsupported", { server: error.server, error: error.message }),
          { discard: true },
        )
        return dedupeLocations(successful.flat())
      })

    const definition = (target: FileAccess.Target, position: Position) =>
      requestLocations(target, "textDocument/definition", position, true)

    const references = (target: FileAccess.Target, position: Position, includeDeclaration = true) =>
      requestLocations(target, "textDocument/references", position, includeDeclaration)

    const shutdownAll = Effect.forEach(
      [...entries.values()],
      (entry) => locks.withLock(entry.config.name)(shutdownEntry(entry, true)),
      { discard: true, concurrency: "unbounded" },
    ).pipe(Effect.ignore)

    yield* Scope.addFinalizer(root, shutdownAll)

    return Service.of({ diagnostics, projectDiagnostics, definition, references, sync, close })
  }),
)

export const node = makeLocationNode({
  service: Service,
  layer,
  deps: [Config.node, Location.node, Environment.node, Bus.node],
})
