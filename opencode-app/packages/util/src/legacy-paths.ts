export * as LegacyPaths from "./legacy-paths.js"

import fs from "fs"
import path from "path"

/**
 * The directory and file names this app shipped under before the current name, newest first.
 *
 * `jewish-code` is the intermediate fork and `opencode` the upstream name it forked. Both migrate to
 * `axcode`, so an install from either generation lands on the current name. The order matters when a
 * machine holds both: the first entry to find a target absent fills it, so the newer generation's data
 * wins and nothing is taken away from the older one.
 */
export const legacyAppNames = ["jewish-code", "opencode"] as const

/** Config file stems, one per legacy generation, newest first, so the newer generation's file wins. */
export const legacyConfigStems = ["jewishcode", "opencode"] as const
export const currentConfigStems = ["axcode"] as const
export const configExtensions = [".json", ".jsonc"] as const

/**
 * Directory names a previous install only caches: Chromium's profile caches and crash dumps are
 * rebuilt on demand, and copying them turns a first launch into hundreds of megabytes of I/O.
 */
const regenerable = new Set([
  "Cache",
  "Code Cache",
  "Crashpad",
  "DawnGraphiteCache",
  "DawnWebGPUCache",
  "GPUCache",
  "GPUPersistentCache",
  "GrShaderCache",
  "ShaderCache",
  "blob_storage",
])

/**
 * Copies `from` to `to` without ever overwriting or removing anything. Returns how many files it copied.
 *
 * A migration leaves the previous install exactly as it was, so a user can keep running it, roll back,
 * or compare. Files the current name already owns win, which is what makes the newest generation win
 * when two legacy trees are copied in order. Never throws: a locked file, a read-only source or a full
 * disk leaves that entry behind, and every caller keeps a fallback reader for the old name.
 */
export function copyIfAbsent(from: string, to: string, skip: ReadonlySet<string> = regenerable) {
  if (from === to) return 0
  try {
    const stat = fs.statSync(from)
    if (stat.isDirectory()) return copyDirectory(from, to, skip)
    if (fs.existsSync(to)) return 0
    fs.mkdirSync(path.dirname(to), { recursive: true })
    fs.copyFileSync(from, to)
    return 1
  } catch {
    return 0
  }
}

function copyDirectory(from: string, to: string, skip: ReadonlySet<string>) {
  let copied = 0
  try {
    fs.mkdirSync(to, { recursive: true })
    for (const entry of fs.readdirSync(from, { withFileTypes: true })) {
      if (skip.has(entry.name)) continue
      copied += copyIfAbsent(path.join(from, entry.name), path.join(to, entry.name), skip)
    }
  } catch {
    return copied
  }
  return copied
}

/** Copies every legacy config file inside a directory to its current name. */
export function copyConfigFiles(directory: string) {
  let copied = 0
  for (const stem of legacyConfigStems)
    for (const extension of configExtensions)
      if (
        copyIfAbsent(
          path.join(directory, stem + extension),
          path.join(directory, currentConfigStems[0] + extension),
          new Set(),
        )
      )
        copied++
  return copied
}

// `axcode.db`, `axcode-dev.db`, and their `-wal` / `-shm` siblings.
const databaseName = /^axcode(-[A-Za-z0-9._-]+)?\.db(-(?:wal|shm))?$/
const legacyDatabaseName = /^(?:opencode|jewish-code)(-[A-Za-z0-9._-]+)?\.db(-(?:wal|shm))?$/
const databaseSidecar = /-(?:wal|shm)$/

/** Marks that the previous install's databases were already adopted into this one. */
const databaseMarker = ".legacy-databases"

/**
 * Adopts every SQLite database that still carries an old name, leaving the original in place.
 *
 * A database cannot be merged by copying a file over a live one, and the first launch of the renamed
 * app creates an empty one under the new name before this ever runs. So the first migration takes the
 * old database whole and keeps the current one beside it as `<name>.pre-migration`; every later run
 * only fills in a database that is missing entirely. The engine and the launchers each pick a
 * channel-specific database name, so the copy is driven by the file names actually present instead of
 * by a list this module would have to keep in step with `packages/cli/src/database-path.ts`.
 */
export function copyDatabases(directory: string) {
  let entries: string[]
  try {
    entries = fs.readdirSync(directory)
  } catch {
    return 0
  }
  const marker = path.join(directory, databaseMarker)
  const adopt = !fs.existsSync(marker)
  let copied = 0
  for (const entry of entries) {
    if (databaseSidecar.test(entry)) continue
    const match = legacyDatabaseName.exec(entry)
    if (!match) continue
    const target = entry.replace(legacyDatabaseName, (_, channel, suffix) => `axcode${channel ?? ""}.db${suffix ?? ""}`)
    if (!databaseName.test(target)) continue
    const from = path.join(directory, entry)
    const to = path.join(directory, target)
    if (adopt && fs.existsSync(to)) copied += adoptDatabase(from, to)
    copied += copyIfAbsent(from, to, new Set())
    for (const suffix of ["-wal", "-shm"])
      copied += copyIfAbsent(from + suffix, to + suffix, new Set())
  }
  if (adopt)
    try {
      fs.writeFileSync(marker, "")
    } catch {}
  return copied
}

/** Moves the current database aside so the previous install's copy can take its place. */
function adoptDatabase(from: string, to: string) {
  const backup = `${to}.pre-migration`
  if (fs.existsSync(backup)) return 0
  try {
    fs.renameSync(to, backup)
    // Sidecars take the suffix before the marker, so `axcode.db-wal` becomes `axcode.db-wal.pre-migration`.
    for (const suffix of ["-wal", "-shm"])
      if (fs.existsSync(to + suffix)) fs.renameSync(to + suffix, `${to}${suffix}.pre-migration`)
    return 1
  } catch {
    return 0
  }
}

/**
 * Copies the global roots from every legacy app name into the current one, in place.
 *
 * Only the directories this module is handed are touched. Callers pass their own resolved roots, so
 * an `XDG_*_HOME` override or a test root migrates exactly the same way as a default install. Names
 * are applied newest generation first, so a machine that holds both keeps the fork's data: the
 * upstream tree only fills the gaps the fork's copy left.
 */
export function migrateRoots(
  current: Record<"data" | "cache" | "config" | "state", string>,
  legacy: readonly Record<string, string>[],
) {
  for (const previous of legacy)
    for (const key of ["data", "cache", "config", "state"] as const) copyIfAbsent(previous[key], current[key])
  copyConfigFiles(current.config)
  copyDatabases(current.data)
}
