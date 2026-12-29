import { describe, expect, test } from "bun:test"
import { mkdtempSync, rmSync, statSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { applyDevProfile, createProfile, devProfileEnabled, devProfileRoot, isDevProfile } from "./dev-profile"

describe("dev profile", () => {
  test("stays off for a normal launch", () => {
    expect(devProfileEnabled({})).toBe(false)
    expect(devProfileEnabled({ AXCODE_DEV_PROFILE: "0" })).toBe(false)
    expect(devProfileRoot([], {}, "/home/tester")).toBeUndefined()
  })

  test("defaults to ~/.axcode-dev from flag or env", () => {
    expect(devProfileRoot(["--dev-profile"], {}, "/home/tester")).toBe(path.join("/home/tester", ".axcode-dev"))
    expect(devProfileRoot([], { AXCODE_DEV_PROFILE: "1" }, "/home/tester")).toBe(
      path.join("/home/tester", ".axcode-dev"),
    )
  })

  test("takes an explicit directory from flag or env", () => {
    expect(devProfileRoot(["--dev-profile=/tmp/ax-dev"], {}, "/home/tester")).toBe(path.resolve("/tmp/ax-dev"))
    expect(devProfileRoot([], { AXCODE_DEV_PROFILE: "true", AXCODE_DEV_PROFILE_DIR: "/tmp/ax-env" }, "/home/tester")).toBe(
      path.resolve("/tmp/ax-env"),
    )
  })

  test("creates and points every storage root into the profile", () => {
    const root = mkdtempSync(path.join(tmpdir(), "axcode-dev-profile-"))
    try {
      const profile = createProfile(path.join(root, "profile"))
      const env: NodeJS.ProcessEnv = {
        OPENCODE_DB: "/real/axcode.db",
        OPENCODE_CONFIG_DIR: "/real/config",
        OPENCODE_CONFIG: "/real/config.json",
        OPENCODE_CONFIG_CONTENT: "{}",
        OPENCODE_DESKTOP_TEST_ROOT: "/real/test",
        OPENCODE_DESKTOP_USER_DATA: "/real/userdata",
        OPENCODE_DESKTOP_REUSE_SERVICE_FILE: "/real/service.json",
        OPENCODE_DESKTOP_REUSE_SERVER: "1",
      }

      applyDevProfile(profile, env, "win32")

      expect(env.XDG_DATA_HOME).toBe(profile.data)
      expect(env.XDG_CONFIG_HOME).toBe(profile.config)
      expect(env.XDG_CACHE_HOME).toBe(profile.cache)
      expect(env.XDG_STATE_HOME).toBe(profile.state)
      expect(env.LOCALAPPDATA).toBe(profile.local)
      expect(env.OPENCODE_USER_DATA).toBe(profile.userData)
      expect(env.AXCODE_DEV_PROFILE).toBe("1")
      expect(env.AXCODE_DEV_PROFILE_DIR).toBe(profile.root)
      expect(isDevProfile(env)).toBe(true)
      for (const name of [
        "OPENCODE_DB",
        "OPENCODE_CONFIG",
        "OPENCODE_CONFIG_DIR",
        "OPENCODE_CONFIG_CONTENT",
        "OPENCODE_DESKTOP_TEST_ROOT",
        "OPENCODE_DESKTOP_USER_DATA",
        "OPENCODE_DESKTOP_REUSE_SERVICE_FILE",
        "OPENCODE_DESKTOP_REUSE_SERVER",
      ])
        expect(env[name]).toBeUndefined()

      for (const dir of [profile.root, profile.data, profile.config, profile.cache, profile.state, profile.local, profile.userData, profile.sessionData, profile.documents, profile.downloads])
        expect(statSync(dir).isDirectory()).toBe(true)
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })
})
