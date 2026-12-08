import { describe, expect, test } from "bun:test"
import { PanelAuth } from "@axcode/server/panel/auth"
import { PanelSettings } from "@axcode/server/panel/settings"

const base = {
  enabled: true,
  host: "127.0.0.1",
  port: 4097,
  readOnly: false,
  directory: "C:/project",
}

describe("settings", () => {
  test("defaults to loopback on its own port and refuses a wildcard bind without a PIN", () => {
    const settings = PanelSettings.fromConfig(undefined, "C:/home")
    expect(settings).toMatchObject({ enabled: false, host: "127.0.0.1", port: 4097, directory: "C:/home" })
    expect(PanelSettings.refusal({ ...base, host: "0.0.0.0" })).toContain("needs a PIN")
    expect(PanelSettings.refusal({ ...base, host: "0.0.0.0", pin: "1234" })).toBeUndefined()
    // Loopback needs no PIN: only this machine can reach it.
    expect(PanelSettings.refusal(base)).toBeUndefined()
  })

  test("a blank PIN is no PIN, and a short one is refused", () => {
    expect(PanelSettings.fromConfig({ pin: "  " }, "C:/home").pin).toBeUndefined()
    expect(PanelSettings.refusal({ ...base, host: "0.0.0.0", pin: "" })).toContain("needs a PIN")
    expect(PanelSettings.refusal({ ...base, pin: "123" })).toContain("too short")
    expect(PanelSettings.refusal({ ...base, enabled: false })).toContain("panel is off")
    expect(PanelSettings.refusal({ ...base, port: 70_000 })).toContain("between 1 and 65535")
  })

  test("builds an address a device can type, with IPv6 brackets", () => {
    expect(PanelSettings.url(base)).toBe("http://127.0.0.1:4097")
    expect(PanelSettings.url({ ...base, host: "::" })).toBe("http://[::]:4097")
  })
})

describe("auth", () => {
  test("a cookie is valid only for the PIN that issued it", () => {
    let pin = "1234"
    const guard = PanelAuth.createGuard({ secret: "server-password", pin: () => pin, secure: false })
    const cookie = guard.login("1234")!.split(";")[0]!.split("=")[1]!
    expect(guard.authorized(cookie)).toBe(true)
    expect(guard.authorized(undefined)).toBe(false)
    expect(guard.authorized(`${cookie}x`)).toBe(false)
    expect(guard.login("0000")).toBeUndefined()

    // Rotation invalidates every issued cookie without a new guard, which is what the live PIN is for.
    pin = "9999"
    expect(guard.authorized(cookie)).toBe(false)
    expect(guard.authorized(guard.login("9999")!.split(";")[0]!.split("=")[1]!)).toBe(true)
  })

  test("no PIN means no cookie, so a loopback listener is not accidentally open", () => {
    const guard = PanelAuth.createGuard({ secret: "secret", pin: () => undefined, secure: false })
    expect(guard.login("")).toBeUndefined()
    expect(guard.authorized("")).toBe(false)
  })

  test("the limiter blocks a ninth attempt inside the window and opens a new one after it", () => {
    let now = 1_000
    const limiter = PanelAuth.createLimiter({ limit: 8, windowMillis: 60_000, now: () => now })
    const attempts = Array.from({ length: 9 }, () => limiter.allow("panel"))
    expect(attempts.filter(Boolean)).toHaveLength(8)
    expect(limiter.retryAfter("panel")).toBe(60_000)

    now += 60_000
    expect(limiter.allow("panel")).toBe(true)
    limiter.reset("panel")
    expect(limiter.retryAfter("panel")).toBe(0)
  })

  test("reads its cookie out of a header that holds others", () => {
    expect(PanelAuth.cookieValue("a=1; axcode_panel=abc; b=2")).toBe("abc")
    expect(PanelAuth.cookieValue("a=1")).toBeUndefined()
    expect(PanelAuth.cookieValue(undefined)).toBeUndefined()
  })
})
