import { describe, expect, test } from "bun:test"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { migrateLegacyData } from "./migrate-legacy"

const APP_ID = "ai.axcode.desktop"

function roots() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "axcode-desktop-migrate-"))
  return {
    root,
    appData: path.join(root, "Roaming"),
    localAppData: path.join(root, "Local"),
    cleanup: () => fs.rmSync(root, { recursive: true, force: true }),
  }
}

const write = (file: string, contents: string) => {
  fs.mkdirSync(path.dirname(file), { recursive: true })
  fs.writeFileSync(file, contents)
}

describe("migrateLegacyData", () => {
  test("copies the previous profile and the launcher install, leaving both in place", () => {
    const { root, appData, localAppData, cleanup } = roots()
    write(path.join(appData, "ai.opencode.desktop", "axcode.settings"), "settings")
    write(path.join(appData, "ai.opencode.desktop", "Local Storage", "leveldb", "000001.log"), "tabs")
    write(path.join(appData, "ai.opencode.desktop", "Cache", "entry"), "warm")
    write(path.join(localAppData, "opencode-infinite", "config.json"), "launcher")
    write(path.join(localAppData, "opencode-infinite", "themes", "one.json"), "theme")

    migrateLegacyData({ appData, localAppData, appID: APP_ID })

    expect(fs.readFileSync(path.join(appData, APP_ID, "axcode.settings"), "utf8")).toBe("settings")
    expect(fs.readFileSync(path.join(appData, APP_ID, "Local Storage", "leveldb", "000001.log"), "utf8")).toBe("tabs")
    // Chromium's caches are rebuilt on demand, so the copy skips them.
    expect(fs.existsSync(path.join(appData, APP_ID, "Cache"))).toBe(false)
    expect(fs.readFileSync(path.join(localAppData, "axcode-infinite", "config.json"), "utf8")).toBe("launcher")
    expect(fs.readFileSync(path.join(localAppData, "axcode-infinite", "themes", "one.json"), "utf8")).toBe("theme")
    // Both sources are still there for the old app to keep running from.
    expect(fs.existsSync(path.join(appData, "ai.opencode.desktop", "axcode.settings"))).toBe(true)
    expect(fs.existsSync(path.join(localAppData, "opencode-infinite", "config.json"))).toBe(true)
    cleanup()
  })

  test("keeps the fork's data when a machine holds both generations", () => {
    const { appData, cleanup } = roots()
    write(path.join(appData, "ai.jewishcode.desktop", "window-state.json"), "fork")
    write(path.join(appData, "ai.opencode.desktop", "window-state.json"), "upstream")
    write(path.join(appData, "ai.opencode.desktop", "only-upstream"), "kept")

    migrateLegacyData({ appData, appID: APP_ID })

    expect(fs.readFileSync(path.join(appData, APP_ID, "window-state.json"), "utf8")).toBe("fork")
    // The upstream tree still fills what the fork did not have.
    expect(fs.readFileSync(path.join(appData, APP_ID, "only-upstream"), "utf8")).toBe("kept")
    cleanup()
  })

  test("never overwrites what the current profile already wrote", () => {
    const { appData, cleanup } = roots()
    write(path.join(appData, APP_ID, "axcode.settings"), "current")
    write(path.join(appData, "ai.opencode.desktop", "axcode.settings"), "legacy")

    migrateLegacyData({ appData, appID: APP_ID })

    expect(fs.readFileSync(path.join(appData, APP_ID, "axcode.settings"), "utf8")).toBe("current")
    cleanup()
  })

  test("runs once, so a later launch does not walk the old tree again", () => {
    const { appData, cleanup } = roots()
    write(path.join(appData, "ai.opencode.desktop", "axcode.settings"), "settings")

    migrateLegacyData({ appData, appID: APP_ID })
    fs.rmSync(path.join(appData, APP_ID, "axcode.settings"))
    write(path.join(appData, "ai.opencode.desktop", "later-file"), "new")

    migrateLegacyData({ appData, appID: APP_ID })

    expect(fs.existsSync(path.join(appData, APP_ID, "axcode.settings"))).toBe(false)
    expect(fs.existsSync(path.join(appData, APP_ID, "later-file"))).toBe(false)
    cleanup()
  })

  test("does nothing on a machine with no previous install", () => {
    const { appData, cleanup } = roots()

    expect(() => migrateLegacyData({ appData, appID: APP_ID })).not.toThrow()

    expect(fs.existsSync(path.join(appData, APP_ID))).toBe(true)
    cleanup()
  })
})
