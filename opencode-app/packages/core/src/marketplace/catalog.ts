export * as MarketplaceCatalog from "./catalog.js"

import { FSUtil } from "@axcode/util/fs-util"
import { Global } from "@axcode/util/global"
import { Hash } from "@axcode/util/hash"
import { makeGlobalNode } from "@axcode/util/effect/app-node"
import { httpClient } from "@axcode/util/effect/app-node-platform"
import os from "os"
import path from "path"
import { Clock, Context, Duration, Effect, Layer, Option, Schema, Schedule } from "effect"
import { HttpClient, HttpClientRequest, HttpClientResponse } from "effect/http"

/** Where a catalog lives. Local sources are read from disk, GitHub sources over the API and raw host. */
export type Location =
  | { readonly type: "local"; readonly directory: string }
  | { readonly type: "github"; readonly owner: string; readonly repo: string; readonly ref?: string }

/** One catalog entry, resolved to the place its files can be read from. */
export interface Item {
  readonly name: string
  /** The source string as configured, so an item can be reported against the marketplace that listed it. */
  readonly source: string
  /** Directory of the plugin inside the source, POSIX separated, `""` when it sits at the root. */
  readonly path: string
  readonly location: Location
  readonly description?: string
  readonly version?: string
  readonly author?: string
  readonly homepage?: string
  readonly category?: string
  readonly tags: readonly string[]
  /** Set when the entry is listed but cannot be installed, for example a remote plugin source. */
  readonly error?: string
}

/** One file of a plugin, relative to its directory, as text. */
export interface File {
  readonly path: string
  readonly content: string
  readonly bytes: number
}

export interface CatalogRead {
  readonly items: readonly Item[]
  readonly fetchedAt: number
  readonly error?: string
  readonly cached: boolean
}

/** Data files larger than this are skipped: catalog plugins are markdown and small JSON. */
export const MAX_FILE_BYTES = 512 * 1024
/** Ceiling on the files read from one plugin. */
export const MAX_FILES = 400
const REFRESH_DEFAULT = "6 hours"

const Author = Schema.Union([
  Schema.String,
  Schema.Struct({ name: Schema.String.pipe(Schema.optional), url: Schema.String.pipe(Schema.optional) }),
])

const EntrySource = Schema.Union([
  Schema.String,
  Schema.Struct({
    source: Schema.String.pipe(Schema.optional),
    repo: Schema.String.pipe(Schema.optional),
    url: Schema.String.pipe(Schema.optional),
    path: Schema.String.pipe(Schema.optional),
    ref: Schema.String.pipe(Schema.optional),
    sha: Schema.String.pipe(Schema.optional),
  }),
])

const Entry = Schema.Struct({
  name: Schema.String,
  description: Schema.String.pipe(Schema.optional),
  version: Schema.String.pipe(Schema.optional),
  author: Author.pipe(Schema.optional),
  homepage: Schema.String.pipe(Schema.optional),
  repository: Schema.String.pipe(Schema.optional),
  category: Schema.String.pipe(Schema.optional),
  tags: Schema.String.pipe(Schema.Array, Schema.optional),
  keywords: Schema.String.pipe(Schema.Array, Schema.optional),
  source: EntrySource.pipe(Schema.optional),
})
type Entry = typeof Entry.Type

const Catalog = Schema.Struct({
  name: Schema.String.pipe(Schema.optional),
  plugins: Entry.pipe(Schema.Array),
})
type Catalog = typeof Catalog.Type

const Tree = Schema.Struct({
  tree: Schema.Array(
    Schema.Struct({
      path: Schema.String,
      type: Schema.String,
      size: Schema.Number.pipe(Schema.optional),
    }),
  ),
})
type Tree = typeof Tree.Type

const decodeCatalog = Schema.decodeUnknownOption(Catalog)

/** `owner/repo`, optionally with `#ref`. A leading dot, tilde or drive letter is a path instead. */
const GITHUB_SHORTHAND = /^([A-Za-z0-9][A-Za-z0-9_.-]*)\/([A-Za-z0-9_.-]+?)(?:#(.+))?$/u

/**
 * Reads a source string as a location.
 *
 * `owner/repo`, `owner/repo#ref`, `https://github.com/owner/repo(/tree/<ref>)?` and a local directory
 * holding `marketplace.json` are the forms accepted; anything else is reported as unreadable rather
 * than guessed at.
 */
export function parseSource(value: string): Location | { readonly error: string } {
  const trimmed = value.trim()
  if (trimmed === "") return { error: "Empty marketplace source" }
  // `owner/repo` is not a URL and would otherwise resolve as a relative directory, so the GitHub shorthand is
  // checked first. A leading dot, tilde or separator always means a path.
  const shorthand = GITHUB_SHORTHAND.exec(trimmed)
  if (shorthand)
    return {
      type: "github",
      owner: shorthand[1]!,
      repo: shorthand[2]!.replace(/\.git$/u, ""),
      ...(shorthand[3] === undefined ? {} : { ref: shorthand[3] }),
    }
  if (!URL.canParse(trimmed)) {
    const directory = trimmed.startsWith("~/") ? path.join(os.homedir(), trimmed.slice(2)) : trimmed
    return { type: "local", directory: path.resolve(directory) }
  }
  const url = new URL(trimmed)
  if (url.protocol !== "https:" && url.protocol !== "http:")
    return { error: `Unsupported marketplace source scheme: ${url.protocol}` }
  if (url.hostname !== "github.com" && url.hostname !== "www.github.com")
    return { error: `Only GitHub and local marketplace sources are supported: ${url.hostname}` }
  const segments = url.pathname.replace(/\.git$/u, "").split("/").filter(Boolean)
  const owner = segments[0]
  const repo = segments[1]
  if (!owner || !repo) return { error: `Not a GitHub repository: ${trimmed}` }
  if (segments[2] === "tree" && segments[3])
    return {
      type: "github",
      owner,
      repo,
      ref: decodeURIComponent(segments[3]),
    }
  return { type: "github", owner, repo }
}

/** Normalises a declared plugin source into a directory inside the catalog's own repository. */
function relativePath(value: string): { path: string } | { error: string } {
  if (!value.startsWith("./") && !value.startsWith("../") && value !== ".")
    return { error: `Remote plugin source is not supported: ${value}` }
  const normalized = path.posix.normalize(value.replaceAll("\\", "/")).replace(/\/$/u, "")
  return { path: normalized === "." ? "" : normalized }
}

/** A GitHub location for a remote plugin source, keeping the catalog's ref unless the entry names one. */
function remoteGitHub(value: string, ref?: string): Location | { error: string } {
  const parsed = parseSource(value)
  if ("error" in parsed) return parsed
  if (parsed.type !== "github") return { error: `Remote plugin source is not supported: ${value}` }
  if (ref === undefined || parsed.ref !== undefined) return parsed
  return { ...parsed, ref }
}

/**
 * Resolves where one catalog entry's files live.
 *
 * A relative source stays inside the catalog repository. The marketplace format also lets an entry point at another
 * repository — `git-subdir` with `url`/`path`/`ref`, or `url`/`github` with a `repo` — which is how most of the
 * official catalog is published, so those resolve to that repository and keep a relative `path` inside it. A host
 * other than GitHub, or a `path` that escapes its repository, is reported rather than guessed at.
 */
export function entryTarget(
  source: Entry["source"],
  location: Location,
): { readonly location: Location; readonly path: string } | { readonly error: string } {
  if (source === undefined) return { location, path: "" }
  if (typeof source === "string") {
    const resolved = relativePath(source)
    return "error" in resolved ? resolved : { location, path: resolved.path }
  }
  const declared = source.source ?? "local"
  const inner = source.path === undefined ? "" : source.path.replaceAll("\\", "/").replace(/\/$/u, "")
  if (inner !== "" && (inner.startsWith("/") || inner.split("/").includes("..")))
    return { error: `Remote plugin source is not supported: ${inner}` }
  if (declared === "local") {
    const value = source.path ?? source.url ?? source.repo
    if (value === undefined) return { location, path: "" }
    const resolved = relativePath(value)
    return "error" in resolved ? resolved : { location, path: resolved.path }
  }
  const ref = source.ref ?? source.sha
  if (declared === "git-subdir" || declared === "url") {
    if (source.url === undefined) return { error: `Remote plugin source has no repository: ${declared}` }
    const target = remoteGitHub(source.url, ref)
    return "error" in target ? target : { location: target, path: inner }
  }
  if (declared === "github") {
    const value = source.repo ?? source.url
    if (value === undefined) return { error: "Remote plugin source has no repository: github" }
    const target = remoteGitHub(value, ref)
    return "error" in target ? target : { location: target, path: inner }
  }
  return { error: `Remote plugin source is not supported: ${declared}` }
}


function describe(item: Entry, source: string, location: Location, itemPath: string, error?: string): Item {
  return {
    name: item.name,
    source,
    path: itemPath,
    location,
    tags: [...(item.tags ?? []), ...(item.keywords ?? [])],
    ...(item.description === undefined ? {} : { description: item.description }),
    ...(item.version === undefined ? {} : { version: item.version }),
    ...(item.author === undefined
      ? {}
      : { author: typeof item.author === "string" ? item.author : item.author.name }),
    ...(item.homepage === undefined ? {} : { homepage: item.homepage }),
    ...(item.category === undefined ? {} : { category: item.category }),
    ...(error === undefined ? {} : { error }),
  }
}

interface CacheFile {
  readonly source: string
  readonly fetchedAt: number
  readonly items: readonly Item[]
}

export interface Interface {
  /** Reads one configured source, reusing a cached copy inside the refresh window. */
  readonly read: (source: string, options?: { refresh?: string; force?: boolean }) => Effect.Effect<CatalogRead>
  /** Reads every file of an item, caching the text so previews and installs do not refetch. */
  readonly files: (item: Item, options?: { refresh?: string; force?: boolean }) => Effect.Effect<readonly File[], string>
}

export class Service extends Context.Service<Service, Interface>()("@opencode/MarketplaceCatalog") {}

export const refreshMillis = (value: string | undefined) => {
  const input = value ?? REFRESH_DEFAULT
  // `Duration.Input` strings are `${number} ${unit}`; the regex proves the shape before the conversion.
  return DURATION.test(input) ? Duration.toMillis(input as Duration.Input) : Duration.toMillis(Duration.hours(6))
}

const DURATION = /^\d+(?:\.\d+)?\s+(?:nanos?|micros?|millis?|seconds?|minutes?|hours?|days?|weeks?)$/u

const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const fs = yield* FSUtil.Service
    const global = yield* Global.Service
    const http = (yield* HttpClient.HttpClient).pipe(
      HttpClient.retryTransient({
        retryOn: "errors-and-responses",
        times: 1,
        schedule: Schedule.exponential(200).pipe(Schedule.jittered),
      }),
      HttpClient.filterStatusOk,
    )
    const root = path.join(global.cache, "marketplace")

    const cachePath = (key: string, name: string) => path.join(root, Hash.fast(key), name)

    const getText = (url: string) =>
      HttpClientRequest.get(url).pipe(
        http.execute,
        Effect.flatMap((response) => response.text),
        Effect.mapError((error) => `GET ${url} failed: ${error.message}`),
      )

    const catalogUrls = (location: Location) =>
      location.type === "local"
        ? [path.join(location.directory, ".claude-plugin/marketplace.json"), path.join(location.directory, "marketplace.json")]
        : [
            `https://raw.githubusercontent.com/${location.owner}/${location.repo}/${location.ref ?? "HEAD"}/.claude-plugin/marketplace.json`,
            `https://raw.githubusercontent.com/${location.owner}/${location.repo}/${location.ref ?? "HEAD"}/marketplace.json`,
          ]

    const readCatalogText = Effect.fn("MarketplaceCatalog.readCatalogText")(function* (location: Location) {
      const [first, second] = catalogUrls(location)
      const read = (target: string): Effect.Effect<{ readonly text: string; readonly target: string }, string> =>
        location.type === "local"
          ? fs
              .readFileStringSafe(target)
              .pipe(
                Effect.mapError((error) => error.message),
                Effect.flatMap((text) =>
                  text === undefined ? Effect.fail(`missing ${target}`) : Effect.succeed({ text, target }),
                ),
              )
          : getText(target).pipe(Effect.map((text) => ({ text, target })))
      const primary = yield* read(first!).pipe(Effect.catch(() => Effect.succeed(undefined)))
      if (primary !== undefined) return primary
      const fallback = yield* read(second!).pipe(Effect.catch(() => Effect.succeed(undefined)))
      if (fallback !== undefined) return fallback
      return yield* Effect.fail(`No marketplace.json found in ${describeSource(location)}`)
    })

    const readSource = Effect.fn("MarketplaceCatalog.readSource")(function* (
      source: string,
      options: { refresh?: string; force?: boolean } = {},
    ) {
      const location = parseSource(source)
      if ("error" in location) return { items: [], fetchedAt: 0, error: location.error, cached: false } satisfies CatalogRead
      const cache = cachePath(source, "catalog.json")
      const cached = yield* fs.existsSafe(cache).pipe(
        Effect.flatMap((exists) => (exists ? fs.readFileStringSafe(cache) : Effect.undefined)),
        Effect.orElseSucceed(() => undefined),
      )
      const stored = cached ? decodeCatalogFile(cached) : undefined
      const now = yield* Clock.currentTimeMillis
      if (
        !options.force &&
        location.type !== "local" &&
        stored !== undefined &&
        now - stored.fetchedAt < refreshMillis(options.refresh)
      )
        return { items: stored.items, fetchedAt: stored.fetchedAt, cached: true } satisfies CatalogRead

      const loaded = yield* readCatalogText(location).pipe(
        Effect.map((body): { readonly items: readonly Item[] } | { readonly error: string } => {
          const parsed = decodeCatalogBody(body.text)
          if (parsed === undefined) return { error: `Unreadable catalog: ${body.target}` }
          return { items: parsed.map((entry) => toItem(entry, source, location)) }
        }),
        Effect.catch((error) => Effect.succeed({ error } as const)),
      )
      if ("error" in loaded)
        return { items: [], fetchedAt: 0, error: loaded.error, cached: false } satisfies CatalogRead
      if (location.type === "github")
        yield* fs
          .writeWithDirs(cache, JSON.stringify({ source, fetchedAt: now, items: loaded.items }))
          .pipe(Effect.ignore)
      return { items: loaded.items, fetchedAt: now, cached: false } satisfies CatalogRead
    })

    const listGithub = Effect.fn("MarketplaceCatalog.listGithub")(function* (
      location: Extract<Location, { type: "github" }>,
      directory: string,
    ) {
      const ref = location.ref ?? "HEAD"
      const tree = yield* HttpClientRequest.get(
        `https://api.github.com/repos/${location.owner}/${location.repo}/git/trees/${ref}?recursive=1`,
      ).pipe(
        HttpClientRequest.acceptJson,
        http.execute,
        Effect.flatMap(HttpClientResponse.schemaBodyJson(Tree)),
        Effect.mapError((error) => `Listing ${describeSource(location)} failed: ${error.message}`),
      )
      const prefix = directory === "" ? "" : `${directory.replace(/\/$/u, "")}/`
      return tree.tree
        .filter((entry) => entry.type === "blob" && entry.path.startsWith(prefix))
        .filter((entry) => (entry.size ?? 0) <= MAX_FILE_BYTES)
        .map((entry) => entry.path.slice(prefix.length))
        .filter((file) => file !== "" && !file.startsWith("..") && !file.includes("\\"))
        .toSorted()
        .slice(0, MAX_FILES)
    })

    const listLocal = Effect.fn("MarketplaceCatalog.listLocal")(function* (directory: string) {
      const files = yield* fs
        .scan("**/*", { cwd: directory, absolute: false, dot: true })
        .pipe(Effect.orElseSucceed(() => [] as string[]))
      const prefix = directory.replaceAll("\\", "/").replace(/\/$/u, "")
      return files
        .map((file) => file.replaceAll("\\", "/"))
        .map((file) => (file.startsWith(prefix) ? file.slice(prefix.length).replace(/^\//u, "") : file))
        .filter((file) => !file.startsWith("..") && !file.includes("node_modules/") && !file.includes(".git/"))
        .toSorted()
        .slice(0, MAX_FILES)
    })

    const readFiles = Effect.fn("MarketplaceCatalog.readFiles")(function* (
      item: Item,
      options: { refresh?: string; force?: boolean } = {},
    ) {
      const cache = path.join(cachePath(item.source, "files"), slug(item.name), "files.json")
      const stored = yield* fs.existsSafe(cache).pipe(
        Effect.flatMap((exists) => (exists ? fs.readJson(cache) : Effect.undefined)),
        Effect.orElseSucceed(() => undefined),
      )
      const record = decodeFiles(stored)
      const now = yield* Clock.currentTimeMillis
      if (!options.force && item.location.type !== "local" && record && now - record.fetchedAt < (record.ttl ?? 0))
        return record.files

      const paths =
        item.location.type === "local"
          ? yield* listLocal(path.join(item.location.directory, item.path))
          : yield* listGithub(item.location, item.path)
      const files: File[] = []
      for (const file of paths) {
        const content =
          item.location.type === "local"
            ? yield* fs
                .readFileStringSafe(path.join(item.location.directory, item.path, file))
                .pipe(Effect.orElseSucceed(() => undefined))
            : yield* getText(
                `https://raw.githubusercontent.com/${item.location.owner}/${item.location.repo}/${item.location.ref ?? "HEAD"}/${joinPath(item.path, file)}`,
              ).pipe(Effect.catch(() => Effect.succeed(undefined)))
        if (content === undefined) continue
        files.push({ path: file, content, bytes: Buffer.byteLength(content) })
      }
      if (files.length === 0) return yield* Effect.fail(`No readable files in ${item.source}#${item.name}`)
      if (item.location.type === "github")
        yield* fs
          .writeWithDirs(
            cache,
            JSON.stringify({
              fetchedAt: now,
              ttl: refreshMillis(options.refresh),
              files,
            }),
          )
          .pipe(Effect.ignore)
      return files as readonly File[]
    })

    return Service.of({
      read: (source, options) =>
        readSource(source, options).pipe(
          Effect.catchCause((cause) =>
            Effect.succeed({
              items: [],
              fetchedAt: 0,
              error: String(cause),
              cached: false,
            } satisfies CatalogRead),
          ),
        ),
      files: (item, options) =>
        readFiles(item, options).pipe(Effect.catch((error) => Effect.fail(error))),
    })
  }),
)

export const node = makeGlobalNode({ service: Service, layer, deps: [httpClient, FSUtil.node, Global.node] })

const slug = (value: string) => value.replace(/[^a-zA-Z0-9._-]+/gu, "-").slice(0, 64) || "plugin"

const joinPath = (directory: string, file: string) => (directory === "" ? file : `${directory}/${file}`)

const describeSource = (location: Location) =>
  location.type === "local" ? location.directory : `${location.owner}/${location.repo}`

function toItem(entry: Entry, source: string, location: Location): Item {
  const resolved = entryTarget(entry.source, location)
  if ("error" in resolved) return describe(entry, source, location, "", resolved.error)
  return describe(entry, source, resolved.location, resolved.path)
}

function decodeCatalogBody(text: string): readonly Entry[] | undefined {
  const parse = Schema.decodeUnknownOption(Schema.fromJsonString(Schema.Unknown))
  const json = parse(text)
  if (Option.isNone(json)) return undefined
  const catalog = decodeCatalog(json.value)
  return Option.isNone(catalog) ? undefined : catalog.value.plugins
}

function decodeCatalogFile(text: string): CacheFile | undefined {
  const json = Schema.decodeUnknownOption(Schema.fromJsonString(Schema.Unknown))(text)
  if (Option.isNone(json)) return undefined
  const record = json.value
  if (typeof record !== "object" || record === null) return undefined
  const candidate = record as { source?: unknown; fetchedAt?: unknown; items?: unknown }
  if (typeof candidate.fetchedAt !== "number" || !Array.isArray(candidate.items)) return undefined
  return {
    source: typeof candidate.source === "string" ? candidate.source : "",
    fetchedAt: candidate.fetchedAt,
    items: candidate.items as readonly Item[],
  }
}

function decodeFiles(value: unknown): { fetchedAt: number; ttl?: number; files: readonly File[] } | undefined {
  if (typeof value !== "object" || value === null) return undefined
  const record = value as { fetchedAt?: unknown; ttl?: unknown; files?: unknown }
  if (typeof record.fetchedAt !== "number" || !Array.isArray(record.files)) return undefined
  return {
    fetchedAt: record.fetchedAt,
    ...(typeof record.ttl === "number" ? { ttl: record.ttl } : {}),
    files: record.files as readonly File[],
  }
}
