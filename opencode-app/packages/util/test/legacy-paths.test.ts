import { describe, expect, test } from "bun:test"
import fs from "fs"
import os from "os"
import path from "path"
import { LegacyPaths } from "../src/legacy-paths.js"

const keys = ["data", "cache", "config", "state"] as const

/**
 * Builds one directory tree per generation under a private temp root, each holding a marker file so a
 * copy can be attributed to exactly one generation.
 */
function generations(prefix: string) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), `axcode-legacy-${prefix}-`))
  fs.mkdirSync(path.join(root, "axcode"))
  const current = Object.fromEntries(keys.map((key) => [key, path.join(root, "axcode", key)])) as Record<
    (typeof keys)[number],
    string
  >
  const legacy = LegacyPaths.legacyAppNames.map((name) => {
    const roots = Object.fromEntries(keys.map((key) => [key, path.join(root, name, key)])) as Record<
      (typeof keys)[number],
      string
    >
    for (const key of keys) {
      fs.mkdirSync(roots[key], { recursive: true })
      fs.writeFileSync(path.join(roots[key], "marker"), name)
    }
    return roots
  })
  return { root, current, legacy }
}

const marker = (directory: string) => {
  try {
    return fs.readFileSync(path.join(directory, "marker"), "utf8")
  } catch {
    return undefined
  }
}

describe("LegacyPaths.migrateRoots", () => {
  test("copies an upstream install with no fork generation present", () => {
    const { root, current, legacy } = generations("upstream")
    // Drop the intermediate fork's tree; only `opencode` is left behind.
    for (const key of keys) fs.rmSync(path.dirname(legacy[0][key]), { recursive: true, force: true })

    LegacyPaths.migrateRoots(current, legacy)

    for (const key of keys) expect(marker(current[key])).toBe("opencode")
    // The previous install is left exactly as it was.
    for (const key of keys) expect(marker(legacy[1][key])).toBe("opencode")
    fs.rmSync(root, { recursive: true, force: true })
  })

  test("copies an intermediate fork install with no upstream generation present", () => {
    const { root, current, legacy } = generations("fork")
    for (const key of keys) fs.rmSync(path.dirname(legacy[1][key]), { recursive: true, force: true })

    LegacyPaths.migrateRoots(current, legacy)

    for (const key of keys) expect(marker(current[key])).toBe("jewish-code")
    for (const key of keys) expect(marker(legacy[0][key])).toBe("jewish-code")
    fs.rmSync(root, { recursive: true, force: true })
  })

  test("keeps the newest generation when a machine holds both", () => {
    const { root, current, legacy } = generations("both")

    LegacyPaths.migrateRoots(current, legacy)

    for (const key of keys) expect(marker(current[key])).toBe("jewish-code")
    // The generation that lost the race keeps its own copy, never overwritten or removed.
    for (const key of keys) expect(marker(legacy[1][key])).toBe("opencode")
    fs.rmSync(root, { recursive: true, force: true })
  })

  test("never overwrites roots the current name already owns", () => {
    const { root, current, legacy } = generations("occupied")
    for (const key of keys) {
      fs.mkdirSync(current[key], { recursive: true })
      fs.writeFileSync(path.join(current[key], "marker"), "axcode")
    }

    LegacyPaths.migrateRoots(current, legacy)

    for (const key of keys) expect(marker(current[key])).toBe("axcode")
    for (const key of keys) expect(marker(legacy[0][key])).toBe("jewish-code")
    fs.rmSync(root, { recursive: true, force: true })
  })

  test("merges a legacy tree into a current one without dropping either side's files", () => {
    const { root, current, legacy } = generations("merge")
    fs.mkdirSync(current.data, { recursive: true })
    fs.writeFileSync(path.join(current.data, "owned"), "axcode")

    LegacyPaths.migrateRoots(current, legacy)

    expect(fs.readFileSync(path.join(current.data, "owned"), "utf8")).toBe("axcode")
    expect(marker(current.data)).toBe("jewish-code")
    expect(fs.existsSync(path.join(legacy[0].data, "marker"))).toBe(true)
    fs.rmSync(root, { recursive: true, force: true })
  })

  test("skips a previous install's regenerable caches", () => {
    const { root, current, legacy } = generations("cache")
    fs.mkdirSync(path.join(legacy[0].cache, "Cache"), { recursive: true })
    fs.writeFileSync(path.join(legacy[0].cache, "Cache", "entry"), "warm")
    fs.writeFileSync(path.join(legacy[0].cache, "kept"), "bin")

    LegacyPaths.migrateRoots(current, legacy)

    expect(fs.existsSync(path.join(current.cache, "Cache"))).toBe(false)
    expect(fs.readFileSync(path.join(current.cache, "kept"), "utf8")).toBe("bin")
    fs.rmSync(root, { recursive: true, force: true })
  })
})

describe("LegacyPaths.copyConfigFiles", () => {
  test("copies both earlier generations and keeps the newer one's file", () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "axcode-legacy-config-"))
    fs.writeFileSync(path.join(directory, "opencode.json"), "upstream")
    fs.writeFileSync(path.join(directory, "jewishcode.jsonc"), "fork")

    // Both copy: they land on different extensions, so neither beats the other.
    expect(LegacyPaths.copyConfigFiles(directory)).toBe(2)

    expect(fs.readFileSync(path.join(directory, "axcode.jsonc"), "utf8")).toBe("fork")
    // `.json` and `.jsonc` are separate names, so the upstream file is not overwritten by the fork's.
    expect(fs.readFileSync(path.join(directory, "axcode.json"), "utf8")).toBe("upstream")
    // The originals stay where the previous install left them.
    expect(fs.readFileSync(path.join(directory, "opencode.json"), "utf8")).toBe("upstream")
    expect(fs.readFileSync(path.join(directory, "jewishcode.jsonc"), "utf8")).toBe("fork")
    fs.rmSync(directory, { recursive: true, force: true })
  })

  test("leaves a config file the current name already wrote", () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "axcode-legacy-config-"))
    fs.writeFileSync(path.join(directory, "axcode.json"), "current")
    fs.writeFileSync(path.join(directory, "jewishcode.json"), "fork")

    expect(LegacyPaths.copyConfigFiles(directory)).toBe(0)

    expect(fs.readFileSync(path.join(directory, "axcode.json"), "utf8")).toBe("current")
    expect(fs.readFileSync(path.join(directory, "jewishcode.json"), "utf8")).toBe("fork")
    fs.rmSync(directory, { recursive: true, force: true })
  })
})

describe("LegacyPaths.copyDatabases", () => {
  test("copies every channel database and its sidecars from both generations", () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "axcode-legacy-db-"))
    for (const name of ["opencode.db", "opencode.db-wal", "jewish-code-dev.db", "jewish-code-dev.db-shm"])
      fs.writeFileSync(path.join(directory, name), "")

    expect(LegacyPaths.copyDatabases(directory)).toBe(4)

    expect(fs.readdirSync(directory).toSorted()).toEqual(
      [
        ".legacy-databases",
        "axcode-dev.db",
        "axcode-dev.db-shm",
        "axcode.db",
        "axcode.db-wal",
        "jewish-code-dev.db",
        "jewish-code-dev.db-shm",
        "opencode.db",
        "opencode.db-wal",
      ].toSorted(),
    )
    fs.rmSync(directory, { recursive: true, force: true })
  })

  test("adopts the previous install's database over the empty one the first launch made", () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "axcode-legacy-db-"))
    fs.writeFileSync(path.join(directory, "axcode.db"), "empty")
    fs.writeFileSync(path.join(directory, "axcode.db-wal"), "empty-wal")
    fs.writeFileSync(path.join(directory, "opencode.db"), "history")
    fs.writeFileSync(path.join(directory, "opencode.db-wal"), "history-wal")

    // One move per database file, then the copy of the adopted pair.
    expect(LegacyPaths.copyDatabases(directory)).toBeGreaterThan(0)

    expect(fs.readFileSync(path.join(directory, "axcode.db"), "utf8")).toBe("history")
    expect(fs.readFileSync(path.join(directory, "axcode.db-wal"), "utf8")).toBe("history-wal")
    // The shell the new name had written is kept beside it, never deleted.
    expect(fs.readFileSync(path.join(directory, "axcode.db.pre-migration"), "utf8")).toBe("empty")
    expect(fs.readFileSync(path.join(directory, "axcode.db-wal.pre-migration"), "utf8")).toBe("empty-wal")
    // The previous install keeps its own database.
    expect(fs.readFileSync(path.join(directory, "opencode.db"), "utf8")).toBe("history")
    fs.rmSync(directory, { recursive: true, force: true })
  })

  test("adopts once, so a later launch never replaces live history", () => {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "axcode-legacy-db-"))
    fs.writeFileSync(path.join(directory, "opencode.db"), "history")

    LegacyPaths.copyDatabases(directory)
    // The adopted database is used from here on and grows.
    fs.writeFileSync(path.join(directory, "axcode.db"), "grown")
    fs.writeFileSync(path.join(directory, "opencode.db"), "stale")

    expect(LegacyPaths.copyDatabases(directory)).toBe(0)

    expect(fs.readFileSync(path.join(directory, "axcode.db"), "utf8")).toBe("grown")
    expect(fs.existsSync(path.join(directory, "axcode.db.pre-migration"))).toBe(false)
    fs.rmSync(directory, { recursive: true, force: true })
  })
})
