export * as MarketplaceInstall from "./install.js"

import { Marketplace } from "@axcode/schema/marketplace"
import { FSUtil } from "@axcode/util/fs-util"
import { Effect, Option, Schema } from "effect"
import path from "path"
import { Bus } from "../bus.js"
import { Command } from "../command.js"
import type { Plan, PlannedServer } from "./adapt.js"

/** The install lock. It names every file and MCP server an install wrote, so removal touches nothing else. */
export const LOCK = ".marketplace.lock.json"
/** The config document MCP servers are merged into. */
export const CONFIG = "axcode.json"

export interface Lock {
  readonly version: number
  readonly items: readonly Marketplace.Installed[]
}

const LockFile = Schema.Struct({
  version: Schema.Number,
  items: Schema.Array(Marketplace.Installed),
})
const decodeLock = Schema.decodeUnknownOption(LockFile)
const parseJson = Schema.decodeUnknownOption(Schema.fromJsonString(Schema.Unknown))

export const readLock = Effect.fn("MarketplaceInstall.readLock")(function* (
  fs: FSUtil.Interface,
  directory: string,
) {
  const text = yield* fs
    .readFileStringSafe(path.join(directory, LOCK))
    .pipe(Effect.orElseSucceed(() => undefined))
  if (text === undefined) return { version: 1, items: [] } satisfies Lock
  const json = parseJson(text)
  if (Option.isNone(json)) return { version: 1, items: [] } satisfies Lock
  const decoded = decodeLock(json.value)
  return Option.isNone(decoded) ? ({ version: 1, items: [] } satisfies Lock) : decoded.value
})

export const writeLock = (fs: FSUtil.Interface, directory: string, lock: Lock) =>
  fs.writeWithDirs(path.join(directory, LOCK), JSON.stringify(lock, null, 2))

const announce = Effect.fn("MarketplaceInstall.announce")(function* (changed: boolean) {
  if (!changed) return
  const bus = Option.getOrUndefined(yield* Effect.serviceOption(Bus.Service))
  if (bus === undefined) return
  yield* bus.publish(Command.Event.Updated, {}).pipe(Effect.asVoid)
})

/** Where one install writes: the files and the lock in one config directory, the MCP servers in another. */
export interface Directories {
  readonly directory: string
  readonly serversDirectory: string
}

/** Writes a plan, merges its MCP servers, and records what it owns in the lock. */
export const apply = Effect.fn("MarketplaceInstall.apply")(function* (
  fs: FSUtil.Interface,
  dirs: Directories,
  planned: Plan,
  entry: Omit<Marketplace.Installed, "files" | "mcp">,
) {
  const lock = yield* readLock(fs, dirs.directory)
  const previous = lock.items.find((item) => item.name === entry.name)
  const stale =
    previous === undefined ? [] : previous.files.filter((file) => !planned.files.some((item) => item.path === file))
  const staleServers =
    previous === undefined ? [] : previous.mcp.filter((name) => !planned.servers.some((server) => server.name === name))
  yield* Effect.forEach(
    planned.files,
    (file) => fs.writeWithDirs(path.join(dirs.directory, file.path), file.content),
    { concurrency: 4, discard: true },
  )
  yield* Effect.forEach(
    stale,
    (file) => fs.remove(path.join(dirs.directory, file), { force: true }).pipe(Effect.ignore),
    { concurrency: 4, discard: true },
  )
  yield* announce(planned.files.length > 0 || stale.length > 0)
  const removedServers = yield* removeServers(fs, dirs.serversDirectory, staleServers)
  const merged = yield* mergeServers(fs, dirs.serversDirectory, planned.servers)
  const kept =
    previous === undefined
      ? []
      : previous.mcp.filter(
          (name) => planned.servers.some((server) => server.name === name) && !merged.added.includes(name),
        )
  const installed: Marketplace.Installed = {
    ...entry,
    files: planned.files.map((file) => file.path),
    mcp: [...new Set([...kept, ...merged.added])],
  }
  yield* writeLock(fs, dirs.directory, {
    version: lock.version,
    items: [...lock.items.filter((item) => item.name !== entry.name), installed],
  })
  return {
    files: installed.files,
    mcp: installed.mcp,
    notes: [
      ...planned.notes,
      ...merged.notes,
      ...removedServers,
      ...(stale.length === 0
        ? []
        : [`Removed ${stale.length} file${stale.length === 1 ? "" : "s"} the previous install owned: ${stale.join(", ")}`]),
    ],
    skipped: planned.skipped,
  }
})

/** Deletes exactly what the lock says an install wrote, then drops its entry. */
export const revert = Effect.fn("MarketplaceInstall.revert")(function* (
  fs: FSUtil.Interface,
  dirs: Directories,
  name: string,
) {
  const lock = yield* readLock(fs, dirs.directory)
  const entry = lock.items.find((item) => item.name === name)
  if (entry === undefined) return undefined
  yield* Effect.forEach(
    entry.files,
    (file) =>
      fs.remove(path.join(dirs.directory, file), { force: true }).pipe(
        Effect.catch(() => Effect.logWarning("marketplace file could not be removed", { file })),
      ),
    { concurrency: 4, discard: true },
  )
  yield* announce(entry.files.length > 0)
  const notes = yield* removeServers(fs, dirs.serversDirectory, entry.mcp)
  yield* writeLock(fs, dirs.directory, {
    version: lock.version,
    items: lock.items.filter((item) => item.name !== name),
  })
  return { files: entry.files, mcp: entry.mcp, notes }
})

const readDocument = (fs: FSUtil.Interface, directory: string) =>
  fs
    .readFileStringSafe(path.join(directory, CONFIG))
    .pipe(Effect.orElseSucceed(() => undefined))

type Document = Record<string, unknown>

function asDocument(value: unknown): Document | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined
  return value as Document
}

function serversOf(document: Document): Record<string, unknown> {
  const mcp = asDocument(document.mcp)
  if (mcp === undefined) return {}
  const servers = asDocument(mcp.servers)
  return servers === undefined ? {} : servers
}

/**
 * Adds servers under `mcp.servers`, leaving the rest of the document alone.
 *
 * A document that is not plain JSON is reported rather than rewritten: `axcode.jsonc` with comments is a
 * hand-written file, and silently flattening it would lose the comments.
 */
const mergeServers = Effect.fn("MarketplaceInstall.mergeServers")(function* (
  fs: FSUtil.Interface,
  directory: string,
  servers: readonly PlannedServer[],
) {
  if (servers.length === 0) return { added: [] as string[], notes: [] as string[] }
  const text = yield* readDocument(fs, directory)
  const json = text === undefined ? Option.some({} as unknown) : parseJson(text)
  if (Option.isNone(json))
    return {
      added: [] as string[],
      notes: [`${CONFIG} could not be read as JSON; add these servers by hand: ${servers.map((server) => server.name).join(", ")}`],
    }
  const document = asDocument(json.value)
  if (document === undefined)
    return {
      added: [] as string[],
      notes: [`${CONFIG} is not a JSON object; add these servers by hand: ${servers.map((server) => server.name).join(", ")}`],
    }
  const existing = serversOf(document)
  const mcp = asDocument(document.mcp) ?? {}
  const next = { ...existing }
  const added: string[] = []
  const notes: string[] = []
  for (const server of servers) {
    if (existing[server.name] !== undefined) {
      notes.push(`mcp server ${server.name} already exists; left as it is`)
      continue
    }
    next[server.name] = server.config
    added.push(server.name)
  }
  if (added.length === 0) return { added, notes }
  yield* fs.writeWithDirs(
    path.join(directory, CONFIG),
    JSON.stringify({ ...document, mcp: { ...mcp, servers: next } }, null, 2),
  )
  return { added, notes }
})

const removeServers = Effect.fn("MarketplaceInstall.removeServers")(function* (
  fs: FSUtil.Interface,
  directory: string,
  names: readonly string[],
) {
  if (names.length === 0) return [] as string[]
  const text = yield* readDocument(fs, directory)
  if (text === undefined) return [] as string[]
  const json = parseJson(text)
  if (Option.isNone(json)) return [`${CONFIG} could not be read as JSON; remove these servers by hand: ${names.join(", ")}`]
  const document = asDocument(json.value)
  if (document === undefined) return [] as string[]
  const mcp = asDocument(document.mcp)
  if (mcp === undefined) return [] as string[]
  const servers = serversOf(document)
  const next = Object.fromEntries(Object.entries(servers).filter(([name]) => !names.includes(name)))
  if (Object.keys(next).length === Object.keys(servers).length) return [] as string[]
  const nextMcp = { ...mcp, servers: next }
  yield* fs.writeWithDirs(path.join(directory, CONFIG), JSON.stringify({ ...document, mcp: nextMcp }, null, 2))
  return [] as string[]
})
