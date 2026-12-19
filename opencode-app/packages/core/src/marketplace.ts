export * as Marketplace from "./marketplace.js"

import { ConfigMarketplace } from "@axcode/schema/config/marketplace"
import { Marketplace as MarketplaceSchema } from "@axcode/schema/marketplace"
import { makeLocationNode } from "@axcode/util/effect/app-node"
import { FSUtil } from "@axcode/util/fs-util"
import { Global } from "@axcode/util/global"
import { Clock, Context, Effect, Layer, Option, Schema } from "effect"
import path from "path"
import { Config } from "./config.js"
import { Flag } from "./flag.js"
import { Location } from "./location.js"
import { MarketplaceAdapt } from "./marketplace/adapt.js"
import { MarketplaceCatalog } from "./marketplace/catalog.js"
import { MarketplaceInstall } from "./marketplace/install.js"
import { MarketplaceMigrate } from "./marketplace/migrate.js"
import { MarketplaceScan } from "./marketplace/scan.js"

/** Directory inside a project that the config loaders already read. */
export const PROJECT_DIRECTORY = ".axcode"

/**
 * Catalogs read when the config names none. These are Anthropic's own marketplace repositories plus a few widely used
 * community ones; every one of them serves `.claude-plugin/marketplace.json`, which is what makes a repository a
 * marketplace in the first place. Setting `marketplace.sources` replaces this list wholesale.
 */
export const DEFAULT_SOURCES = [
  "anthropics/claude-plugins-official",
  "anthropics/claude-code",
  "anthropics/skills",
  "anthropics/knowledge-work-plugins",
  "obra/superpowers",
  "xmtp/claude-plugins",
  "anthropics/claude-plugins-community",
] as const

export interface Interface {
  /** Sources, the install lock and the settings that decide where installs land. */
  readonly status: Effect.Effect<MarketplaceSchema.Status>
  /** Every entry the configured catalogs list, joined with what is installed. */
  readonly search: (input?: { readonly query?: string; readonly force?: boolean }) => Effect.Effect<MarketplaceSchema.Search>
  /** What installing one entry would write, before it happens. */
  readonly preview: (input: {
    readonly name: string
    readonly source?: string
    readonly scope?: MarketplaceSchema.Scope
  }) => Effect.Effect<MarketplaceSchema.Preview, ItemNotFound>
  readonly install: (input: {
    readonly name: string
    readonly source?: string
    readonly scope?: MarketplaceSchema.Scope
    readonly force?: boolean
  }) => Effect.Effect<MarketplaceSchema.Change, ItemNotFound | InstallFailed>
  /** Reinstalls every entry whose catalog version differs, or one named entry. */
  readonly update: (input?: { readonly name?: string }) => Effect.Effect<readonly MarketplaceSchema.Change[]>
  readonly remove: (input: { readonly name: string }) => Effect.Effect<MarketplaceSchema.Change, ItemNotFound | InstallFailed>
  readonly installed: Effect.Effect<readonly MarketplaceSchema.Installed[]>
}

export class ItemNotFound extends Schema.TaggedError<ItemNotFound>()("Marketplace.ItemNotFound", {
  message: Schema.String,
  name: Schema.String,
}) {}

export class InstallFailed extends Schema.TaggedError<InstallFailed>()("Marketplace.InstallFailed", {
  message: Schema.String,
  name: Schema.String,
}) {}

export class Service extends Context.Service<Service, Interface>()("@opencode/Marketplace") {}

const decodeSettings = Schema.decodeUnknownOption(ConfigMarketplace.Info)

interface Settings {
  readonly enabled: boolean
  readonly sources: readonly string[]
  readonly scope: MarketplaceSchema.Scope
  readonly autoUpdate: boolean
  readonly allowScripts: boolean
  readonly pinned: readonly string[]
  readonly refresh?: string
}

const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const config = yield* Config.Service
    const flag = yield* Flag.Service
    const catalog = yield* MarketplaceCatalog.Service
    const fs = yield* FSUtil.Service
    const global = yield* Global.Service
    const location = yield* Location.Service

    const settings = Effect.fn("Marketplace.settings")(function* () {
      const entries = yield* config.entries()
      const raw = Config.latest(entries, "marketplace")
      const info =
        raw === undefined
          ? new ConfigMarketplace.Info({})
          : raw instanceof ConfigMarketplace.Info
            ? raw
            : Option.getOrElse(decodeSettings(raw), () => new ConfigMarketplace.Info({}))
      return {
        enabled: info.enabled ?? true,
        sources: info.sources ?? DEFAULT_SOURCES,
        scope: info.scope ?? "global",
        autoUpdate: info.autoUpdate ?? false,
        allowScripts: info.allowScripts ?? false,
        pinned: info.pinned ?? [],
        ...(info.refresh === undefined ? {} : { refresh: info.refresh }),
      }
    })

    const directories = (settings: Settings, scope: MarketplaceSchema.Scope) => {
      const project = path.join(location.directory, PROJECT_DIRECTORY)
      const dir = (value: MarketplaceSchema.Scope) => (value === "project" ? project : global.config)

      return {
        global: global.config,
        project,
        /** Where markdown installs and the lock land for this scope. */
        current: dir(scope),
        scope,
        dir,
      }
    }

    const locks = Effect.fn("Marketplace.locks")(function* (settings: Settings) {
      const dirs = directories(settings, settings.scope)
      const [globalLock, projectLock] = yield* Effect.all(
        [MarketplaceInstall.readLock(fs, dirs.global), MarketplaceInstall.readLock(fs, dirs.project)],
        { concurrency: 2 },
      )
      return {
        dirs,
        global: globalLock,
        project: projectLock,
        all: [...globalLock.items, ...projectLock.items],
      }
    })

    /** A request's scope wins; otherwise the configured default decides where a new install lands. */
    const targetScope = (settings: Settings, scope?: MarketplaceSchema.Scope) => scope ?? settings.scope

    const load = Effect.fn("Marketplace.load")(function* (settings: Settings, force: boolean) {
      const results = yield* Effect.forEach(
        settings.sources,
        (source) => catalog.read(source, { refresh: settings.refresh, force }),
        { concurrency: 2 },
      )
      return {
        items: results.flatMap((result) => result.items),
        errors: results.flatMap((result) => (result.error === undefined ? [] : [`${result.error}`])),
        fetchedAt: results.reduce((latest, result) => Math.max(latest, result.fetchedAt), 0),
      }
    })

    const joined = (
      items: readonly MarketplaceCatalog.Item[],
      installed: readonly MarketplaceSchema.Installed[],
      pinned: readonly string[],
    ) =>
      items.map((item) =>
        toItem(
          item,
          installed.find((entry) => entry.name === item.name && entry.source === item.source),
          pinned.includes(item.name),
        ),
      )

    return {
      status: Effect.gen(function* () {
        const current = yield* settings()
        const lock = yield* locks(current)
        return {
          enabled: current.enabled && (yield* flag.enabled("marketplace")),
          sources: current.sources,
          scope: current.scope,
          autoUpdate: current.autoUpdate,
          allowScripts: current.allowScripts,
          installed: lock.all,
          directory: lock.dirs.current,
        }
      }),
      search: Effect.fn("Marketplace.search")(function* (input?: { readonly query?: string; readonly force?: boolean }) {
        const current = yield* settings()
        if (!current.enabled) return { items: [], errors: [] }
        const lock = yield* locks(current)
        const loaded = yield* load(current, input?.force ?? false)
        const term = (input?.query ?? "").trim().toLowerCase()
        const items = joined(loaded.items, lock.all, current.pinned)
          .filter((item) =>
            term === ""
              ? true
              : [item.name, item.description ?? "", item.category ?? "", ...item.tags]
                  .join(" ")
                  .toLowerCase()
                  .includes(term),
          )
          .toSorted((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))
        return { items, errors: loaded.errors, ...(loaded.fetchedAt === 0 ? {} : { fetchedAt: loaded.fetchedAt }) }
      }),
      preview: Effect.fn("Marketplace.preview")(function* (input: {
        readonly name: string
        readonly source?: string
        readonly scope?: MarketplaceSchema.Scope
      }) {
        const current = yield* settings()
        const lock = yield* locks(current)
        const dirs = directories(current, targetScope(current, input.scope))
        const found = yield* lookup(current, input.name, input.source)
        const files = yield* catalog.files(found.item, { refresh: current.refresh, force: false }).pipe(
          Effect.mapError(() => new ItemNotFound({ message: `Cannot read ${input.name}`, name: input.name })),
        )
        const scanned = MarketplaceScan.scan(files)
        const planned = MarketplaceAdapt.plan(found.item.name, found.item.source, scanned, found.item.version)
        const installed = lock.all.find(
          (entry) => entry.name === found.item.name && entry.source === found.item.source,
        )
        const pinned = current.pinned.includes(found.item.name)
        const preview = toItem(found.item, installed, pinned)
        const replaced =
          installed === undefined
            ? []
            : installed.files.filter((file) => !planned.files.some((candidate) => candidate.path === file))
        return {
          item: { ...preview, kinds: MarketplaceScan.kinds(scanned) },
          files: [
            ...planned.files.map((file) => ({
              path: file.origin,
              kind: file.kind,
              bytes: file.bytes,
              target: file.path,
            })),
            ...planned.skipped.map((file) => ({ path: file.split(":")[0]!, kind: "hook" as const, bytes: 0 })),
          ],
          notes: [
            ...planned.notes,
            ...planned.skipped,
            ...(installed === undefined
              ? []
              : [
                  `${installed.name} is already installed${installed.version === undefined ? "" : ` at version ${installed.version}`}; installing replaces the files it owns`,
                ]),
            ...(replaced.length === 0
              ? []
              : [`Also removes what the installed version owns and this one does not ship: ${replaced.join(", ")}`]),
            ...(pinned
              ? [
                  `${found.item.name} is pinned in marketplace.pinned; update and reinstall are refused until it is unpinned`,
                ]
              : []),
          ],
          mcp: planned.servers.map((server) => server.name),
          ...(scanned.readme === undefined ? {} : { readme: scanned.readme.slice(0, 8000) }),
          directory: dirs.current,
        } satisfies MarketplaceSchema.Preview
      }),
      install: Effect.fn("Marketplace.install")(function* (input: {
        readonly name: string
        readonly source?: string
        readonly scope?: MarketplaceSchema.Scope
        readonly force?: boolean
      }) {
        const current = yield* settings()
        const dirs = directories(current, targetScope(current, input.scope))
        const found = yield* lookup(current, input.name, input.source)
        const lock = yield* locks(current)
        const installed = lock.all.find(
          (entry) => entry.name === found.item.name && entry.source === found.item.source,
        )
        if (installed !== undefined && current.pinned.includes(found.item.name))
          return yield* Effect.fail(
            new InstallFailed({
              message: `${found.item.name} is pinned in marketplace.pinned; unpin it to replace ${installed.version === undefined ? "the installed copy" : `version ${installed.version}`}`,
              name: found.item.name,
            }),
          )
        const files = yield* catalog.files(found.item, { refresh: current.refresh, force: input.force ?? false }).pipe(
          Effect.mapError(() => new InstallFailed({ message: `Cannot read ${input.name}`, name: input.name })),
        )
        const scanned = MarketplaceScan.scan(files)
        const planned = MarketplaceAdapt.plan(found.item.name, found.item.source, scanned, found.item.version)
        if (planned.files.length === 0 && planned.servers.length === 0)
          return yield* Effect.fail(
            new InstallFailed({
              message: `${input.name} has nothing to install: ${planned.skipped.join("; ") || "no skills, commands, agents or MCP servers"}`,
              name: input.name,
            }),
          )
        const at = yield* Clock.currentTimeMillis
        // Markdown lands in the requested scope; MCP servers always go to the global config, and an entry that ships
        // only servers has no reason to own a project lock.
        const filesScope: MarketplaceSchema.Scope = planned.files.length === 0 ? "global" : dirs.scope
        const paths = { directory: dirs.dir(filesScope), serversDirectory: dirs.global }
        const applied = yield* MarketplaceInstall.apply(fs, paths, planned, {
          name: found.item.name,
          source: found.item.source,
          scope: filesScope,
          mcpScope: "global",
          kinds: MarketplaceScan.kinds(scanned),
          ...(found.item.version === undefined ? {} : { version: found.item.version }),
          at,
        }).pipe(
          Effect.mapError(
            () =>
              new InstallFailed({
                message: `Could not write ${input.name} into ${paths.directory}`,
                name: input.name,
              }),
          ),
        )
        return {
          name: found.item.name,
          changed: applied.files.length > 0,
          files: [...applied.files],
          mcp: applied.mcp,
          notes: [
            ...(installed === undefined
              ? []
              : [
                  `Replaced the copy installed at ${installed.scope} scope${installed.version === undefined ? "" : ` at version ${installed.version}`}`,
                ]),
            ...applied.notes,
            ...applied.skipped,
          ],
        } satisfies MarketplaceSchema.Change
      }),
      update: Effect.fn("Marketplace.update")(function* (input?: { readonly name?: string }) {
        const current = yield* settings()
        const dirs = directories(current, current.scope)
        const migrations = yield* MarketplaceMigrate.run(fs, [dirs.global, dirs.project]).pipe(
          Effect.catch((error) =>
            Effect.logWarning("marketplace migration failed; installed files left as they are", { error }).pipe(
              Effect.as([] as readonly MarketplaceMigrate.Migration[]),
            ),
          ),
        )
        const lock = yield* locks(current)
        const changes = new Map<string, MarketplaceSchema.Change>()
        const record = (change: MarketplaceSchema.Change) => {
          const previous = changes.get(change.name)
          changes.set(
            change.name,
            previous === undefined
              ? change
              : {
                  name: change.name,
                  changed: previous.changed || change.changed,
                  files: [...new Set([...previous.files, ...change.files])],
                  mcp: [...new Set([...previous.mcp, ...change.mcp])],
                  notes: [...previous.notes, ...change.notes],
                },
          )
        }
        for (const migration of migrations)
          record({
            name: migration.name,
            changed: migration.moves.some((move) => !migration.dropped.includes(move.from)),
            files: migration.moves.map((move) => move.to),
            mcp: [],
            notes: [
              ...migration.moves.map((move) => `${move.from} moved to ${move.to}`),
              ...migration.dropped.map((file) => `${file} was already gone; the lock now names its current path`),
            ],
          })
        const targets = lock.all.filter((entry) => input?.name === undefined || entry.name === input.name)
        if (targets.length === 0) return [...changes.values()]
        const loaded = yield* load(current, true)
        const updated = yield* Effect.forEach(
          targets,
          (entry) =>
            Effect.gen(function* () {
              const item = loaded.items.find(
                (candidate) => candidate.name === entry.name && candidate.source === entry.source,
              )
              const decision = updateDecision(entry, item, current.pinned)
              if (decision.action === "skip") return undefined
              if (decision.action === "pinned")
                return {
                  name: entry.name,
                  changed: false,
                  files: [],
                  mcp: [],
                  notes: [
                    `${entry.name} is pinned in marketplace.pinned; left at ${entry.version === undefined ? "its installed copy" : `version ${entry.version}`}`,
                  ],
                } satisfies MarketplaceSchema.Change
              const paths = {
                directory: lock.dirs.dir(entry.scope),
                serversDirectory: lock.dirs.dir(entry.mcpScope ?? entry.scope),
              }
              yield* MarketplaceInstall.revert(fs, paths, entry.name)
              const files = yield* catalog
                .files(decision.item, { refresh: current.refresh, force: true })
                .pipe(Effect.catch(() => Effect.succeed([])))
              if (files.length === 0) return undefined
              const scanned = MarketplaceScan.scan(files)
              const planned = MarketplaceAdapt.plan(decision.item.name, decision.item.source, scanned, decision.item.version)
              const at = yield* Clock.currentTimeMillis
              const applied = yield* MarketplaceInstall.apply(fs, paths, planned, {
                name: decision.item.name,
                source: decision.item.source,
                scope: entry.scope,
                mcpScope: entry.mcpScope ?? entry.scope,
                kinds: MarketplaceScan.kinds(scanned),
                version: decision.item.version,
                at,
              })
              const change: MarketplaceSchema.Change = {
                name: decision.item.name,
                changed: true,
                files: [...applied.files],
                mcp: applied.mcp,
                notes: [...applied.notes, ...applied.skipped],
              }
              return change
            }).pipe(Effect.catch(() => Effect.succeed(undefined))),
          { concurrency: 1 },
        )
        for (const change of updated) if (change !== undefined) record(change)
        return [...changes.values()]
      }),
      remove: Effect.fn("Marketplace.remove")(function* (input: { readonly name: string }) {
        const current = yield* settings()
        const lock = yield* locks(current)
        const entry = lock.all.find((item) => item.name === input.name)
        if (entry === undefined) return yield* Effect.fail(new ItemNotFound({ message: `${input.name} is not installed`, name: input.name }))
        const paths = {
          directory: lock.dirs.dir(entry.scope),
          serversDirectory: lock.dirs.dir(entry.mcpScope ?? entry.scope),
        }
        const reverted = yield* MarketplaceInstall.revert(fs, paths, input.name).pipe(
          Effect.mapError(
            () =>
              new InstallFailed({
                message: `Could not remove ${input.name} from ${paths.directory}`,
                name: input.name,
              }),
          ),
        )
        if (reverted === undefined)
          return yield* Effect.fail(new ItemNotFound({ message: `${input.name} is not installed`, name: input.name }))
        return {
          name: input.name,
          changed: true,
          files: [...reverted.files],
          mcp: reverted.mcp,
          notes: reverted.notes,
        } satisfies MarketplaceSchema.Change
      }),
      installed: Effect.gen(function* () {
        const current = yield* settings()
        const lock = yield* locks(current)
        return lock.all
      }),
    } satisfies Interface

    function lookup(current: Settings, name: string, source?: string) {
      return Effect.gen(function* () {
        const lock = yield* locks(current)
        const loaded = yield* load(current, false)
        const item = loaded.items.find(
          (candidate) => candidate.name === name && (source === undefined || candidate.source === source),
        )
        if (item === undefined)
          return yield* Effect.fail(
            new ItemNotFound({
              message: `${name} is not in any configured marketplace${loaded.errors.length > 0 ? ` (${loaded.errors.join("; ")})` : ""}`,
              name,
            }),
          )
        if (item.error !== undefined)
          return yield* Effect.fail(new ItemNotFound({ message: item.error, name }))
        return { item, lock, loaded }
      })
    }
  }),
)

export const node = makeLocationNode({
  service: Service,
  layer,
  deps: [Config.node, Flag.node, MarketplaceCatalog.node, FSUtil.node, Global.node, Location.node],
})

export function updateDecision(
  entry: { readonly name: string; readonly version?: string },
  item: MarketplaceCatalog.Item | undefined,
  pinned: readonly string[],
):
  | { readonly action: "skip" }
  | { readonly action: "pinned" }
  | { readonly action: "update"; readonly item: MarketplaceCatalog.Item } {
  if (item === undefined || item.version === undefined || item.version === entry.version) return { action: "skip" }
  if (pinned.includes(entry.name)) return { action: "pinned" }
  return { action: "update", item }
}

/** Joins one catalog entry with the lock record for it, if there is one. */
function toItem(
  item: MarketplaceCatalog.Item,
  local: MarketplaceSchema.Installed | undefined,
  pinned: boolean,
): MarketplaceSchema.Item {
  return {
    name: item.name,
    source: item.source,
    tags: item.tags,
    kinds: local?.kinds ?? [],
    status:
      local === undefined
        ? "available"
        : item.version !== undefined && local.version !== undefined && item.version !== local.version
          ? "outdated"
          : "installed",
    ...(item.description === undefined ? {} : { description: item.description }),
    ...(item.version === undefined ? {} : { version: item.version }),
    ...(item.author === undefined ? {} : { author: item.author }),
    ...(item.homepage === undefined ? {} : { homepage: item.homepage }),
    ...(item.category === undefined ? {} : { category: item.category }),
    ...(local?.version === undefined ? {} : { installedVersion: local.version }),
    ...(local === undefined ? {} : { installedScope: local.scope }),
    ...(pinned ? { pinned: true } : {}),
  }
}
