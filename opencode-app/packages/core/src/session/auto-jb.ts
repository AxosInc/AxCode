export * as SessionAutoJb from "./auto-jb.js"

import { FSUtil } from "@axcode/util/fs-util"
import { Effect, Option, Schema } from "effect"
import path from "node:path"
import { Config } from "../config.js"
import { Instructions } from "../instructions/index.js"

const key = Instructions.Key.make("core/auto-jb")

/** The file a model carries, plus the text read from it, so a hash covers an edit without re-reading config. */
const Value = Schema.Struct({
  file: Schema.String,
  content: Schema.String,
})

const render = (value: typeof Value.Type) => `Instructions from: ${value.file}\n${value.content}`

/** The two fields a model is identified by. Branded IDs are strings, so a session's model satisfies this directly. */
export interface ModelRef {
  readonly providerID: string
  readonly id: string
}

/** The config key a model is matched by: the same `providerID/modelID` pair the model picker writes. */
export const modelKey = (ref: ModelRef) => `${ref.providerID}/${ref.id}`

/**
 * Folders a project can drop a jailbreak file into. Any file inside them with an accepted extension is a candidate;
 * the folder layout decides which model it belongs to.
 */
const folders = [".axcode/jailbreak", ".opencode/jailbreak"]

/** Files accepted at a project root, dropped in beside AGENTS.md. */
const rootNames = ["JB.md", "JAILBREAK.md", "AUTO_JB.md"]

const defaultExtensions = ["md"]

/**
 * Text pinned for a `session`-scoped file, keyed by session and file. Pinning is what makes the scope mean something:
 * the instructions module re-reads every step, so without this an edit would land mid-conversation.
 */
const pinned = new Map<string, string>()

/** Bounded so a long-running server cannot accumulate one entry per conversation forever. */
const pin = (id: string, content: string) => {
  if (pinned.size >= 256) {
    const oldest = pinned.keys().next()
    if (!oldest.done) pinned.delete(oldest.value)
  }
  pinned.set(id, content)
  return content
}

/** What a step needs to find this model's file: which model, which conversation, and which project. */
export interface Target {
  readonly ref: ModelRef
  readonly sessionID: string
  /** The project root the session works in. Empty means no project, which leaves only configured files. */
  readonly directory: string
}

export interface Deps {
  /** Absent when config is not part of the running graph, which leaves every model without a file. */
  readonly config: Option.Option<Config.Interface>
  readonly fs: FSUtil.Interface
}

/**
 * The file configured for one model, read on every step so an edit lands the way an edit to AGENTS.md does.
 *
 * A file that cannot be read is `removed`, not `unavailable`: a missing or deleted file is an absence the model should
 * be told about, and a transient read failure that answered `unavailable` would block an otherwise healthy session
 * from starting. Switching the model away, or turning the switch off, removes what was already loaded.
 */
export const make = (target: Target, deps: Deps) =>
  Instructions.make<typeof Value.Type>({
    key,
    codec: Schema.toCodecJson(Value),
    read: Effect.gen(function* () {
      const source = yield* resolve(target, deps)
      if (!source) return Instructions.removed
      const id = `${target.sessionID}\u0000${source.file}`
      const held = source.scope === "session" ? pinned.get(id) : undefined
      if (held !== undefined) return { file: source.file, content: held }
      const content = yield* deps.fs.readFileStringSafe(source.file).pipe(Effect.orElseSucceed(() => undefined))
      if (content === undefined) return Instructions.removed
      return { file: source.file, content: source.scope === "session" ? pin(id, content) : content }
    }),
    render: {
      initial: render,
      changed: (previous, current) => (previous.content === current.content ? undefined : render(current)),
      removed: (previous) => `The instructions from ${previous.file} no longer apply.`,
    },
  })

/**
 * Config is re-read per step so a save in Settings reaches the next request without a restart.
 *
 * An entry that names this project wins over one that does not, and an entry wins over a file found in the project, so
 * an explicit choice in Settings always beats a file that happens to sit in the working tree.
 */
const resolve = (target: Target, deps: Deps) =>
  Effect.gen(function* () {
    if (Option.isNone(deps.config)) return undefined
    const entries = yield* deps.config.value.entries()
    const settings = Config.latest(entries, "auto_jb")
    if (!settings?.enabled) return undefined
    const model = modelKey(target.ref)
    const configured = settings.entries
      ?.filter((entry) => entry.model === model && inside(entry.directory, target.directory))
      .at(-1)
    if (configured) return { file: configured.file, scope: configured.scope ?? "request" }
    const accepted = (settings.extensions ?? defaultExtensions).map(extension).filter((value) => value.length > 0)
    const found = yield* discover(target, accepted.length === 0 ? defaultExtensions : accepted, deps)
    if (!found) return undefined
    return { file: found, scope: settings.scope ?? "request" }
  })

/** An entry without a directory applies everywhere; one with a directory only inside that project. */
const inside = (directory: string | undefined, project: string) => {
  if (!directory) return true
  if (!project) return false
  const normal = (value: string) => {
    const absolute = path.resolve(value)
    return process.platform === "win32" ? absolute.toLowerCase() : absolute
  }
  return normal(directory) === normal(project)
}

/** Extensions arrive from a settings field, so both `md` and `.md` mean the same thing. */
const extension = (value: string) => value.trim().replace(/^\.+/, "").toLowerCase()

/**
 * A file dropped into this project, ranked most specific first: this model's own folder, then the project-wide file,
 * then a file dropped at the project root beside AGENTS.md. Rank decides the winner, so a model folder beats a stray
 * project-wide file instead of depending on read order.
 */
const discover = (target: Target, extensions: ReadonlyArray<string>, deps: Deps) =>
  Effect.gen(function* () {
    if (!target.directory) return undefined
    const accepted = new Set(extensions)
    const candidates: Array<{ rank: number; file: string }> = []
    for (const folder of folders) {
      const root = path.join(target.directory, folder)
      const found = yield* deps.fs
        .scan("**/*", { cwd: root })
        .pipe(Effect.orElseSucceed(() => [] as string[]))
      candidates.push(
        ...found.flatMap((relative) => {
          const file = path.join(root, relative)
          if (!accepted.has(extension(path.extname(file)))) return []
          const rank = rankOf(file, target)
          return rank === undefined ? [] : [{ rank, file }]
        }),
      )
    }
    for (const file of rootNames) {
      if (accepted.has(extension(path.extname(file)))) candidates.push({ rank: 2, file: path.join(target.directory, file) })
    }
    // The glob answers names, not kinds: a directory called `notes.md` would otherwise win the rank.
    const files = yield* Effect.filter(candidates, (candidate) => deps.fs.isFile(candidate.file), {
      concurrency: "unbounded",
    })
    return files.sort(ranked)[0]?.file
  })

/**
 * Rank of a discovered file against this model, or `undefined` when it belongs to another model.
 *
 * `provider__model` and `provider/model` are both accepted because a folder name cannot always carry a slash, and a
 * bare model id is the short way to write a folder whose model is unique inside the project.
 */
const rankOf = (file: string, target: Target): number | undefined => {
  const segments = file.split(/[\\/]/)
  const folder = segments.at(-2)
  const parent = segments.at(-3)
  if (folder === `${target.ref.providerID}__${target.ref.id}` || folder === target.ref.id) return 0
  if (parent === target.ref.providerID && folder === target.ref.id) return 0
  if (folder === "jailbreak") return 1
  return undefined
}

const ranked = (left: { rank: number; file: string }, right: { rank: number; file: string }) =>
  left.rank - right.rank || left.file.localeCompare(right.file)
