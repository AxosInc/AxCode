export * as MarketplaceMigrate from "./migrate.js"

import type { Marketplace } from "@axcode/schema/marketplace"
import { FSUtil } from "@axcode/util/fs-util"
import { Effect } from "effect"
import path from "path"
import { commandPath } from "./adapt.js"
import { readLock, writeLock } from "./install.js"

export interface Move {
  readonly from: string
  readonly to: string
}

export interface Migration {
  readonly name: string
  readonly directory: string
  readonly moves: readonly Move[]
  readonly dropped: readonly string[]
}

const LEGACY_COMMAND = /^commands\/([^/]+)\.md$/u

export const migrate = Effect.fn("MarketplaceMigrate.migrate")(function* (fs: FSUtil.Interface, directory: string) {
  const lock = yield* readLock(fs, directory)
  const migrations: Migration[] = []
  const items: Marketplace.Installed[] = []
  for (const entry of lock.items) {
    const moves = legacyMoves(entry)
    if (moves.length === 0) {
      items.push(entry)
      continue
    }
    const dropped: string[] = []
    for (const move of moves) {
      const content = yield* fs
        .readFileStringSafe(path.join(directory, move.from))
        .pipe(Effect.orElseSucceed(() => undefined))
      if (content === undefined) {
        dropped.push(move.from)
        continue
      }
      const current = yield* fs.existsSafe(path.join(directory, move.to))
      if (!current) yield* fs.writeWithDirs(path.join(directory, move.to), content)
      yield* fs.remove(path.join(directory, move.from), { force: true }).pipe(Effect.ignore)
    }
    items.push({
      ...entry,
      files: [...new Set(entry.files.map((file) => moves.find((move) => move.from === file)?.to ?? file))],
    })
    migrations.push({ name: entry.name, directory, moves, dropped })
  }
  if (migrations.length > 0) yield* writeLock(fs, directory, { version: lock.version, items })
  return migrations
})

export const run = Effect.fn("MarketplaceMigrate.run")(function* (
  fs: FSUtil.Interface,
  directories: readonly string[],
) {
  const results = yield* Effect.forEach(
    [...new Set(directories)],
    (directory) => migrate(fs, directory),
    { concurrency: 1 },
  )
  return results.flat()
})

function legacyMoves(entry: Marketplace.Installed): Move[] {
  const prefix = `${entry.name}-`
  return entry.files.flatMap((file) => {
    const match = LEGACY_COMMAND.exec(file)
    if (match === null) return []
    const stem = match[1]!
    if (!stem.startsWith(prefix)) return []
    const id = stem.slice(prefix.length)
    if (id === "") return []
    const to = commandPath(entry.name, id)
    return to === file ? [] : [{ from: file, to }]
  })
}
