import { expect, test } from "bun:test"
import { App } from "@axcode/core/app"

test("formats app metadata as a user agent", () => {
  expect(App.useragent(App.make({ name: "sdk", version: "1.19.2", channel: "beta" }))).toBe(
    "opencode/beta/1.19.2/sdk",
  )
})

test("advertises the server's floor for any build older than it", () => {
  expect(App.useragent(App.make({ name: "axcode", version: "1.0.3", channel: "prod" }))).toBe(
    "opencode/prod/1.18.0/opencode",
  )
  expect(App.useragent(App.make({ name: "axcode", version: "0.0.0-prod-202612081355", channel: "prod" }))).toBe(
    "opencode/prod/1.18.0/opencode",
  )
  expect(App.useragent(App.make({ name: "opencode", version: "1.18.0", channel: "prod" }))).toBe(
    "opencode/prod/1.18.0/opencode",
  )
  expect(App.useragent(App.make({ name: "opencode", version: "1.19.4", channel: "prod" }))).toBe(
    "opencode/prod/1.19.4/opencode",
  )
  // Upstream names its desktop build `desktop`; the fork must not rename it.
  expect(App.useragent(App.make({ name: "desktop", version: "1.19.4", channel: "prod" }))).toBe(
    "opencode/prod/1.19.4/desktop",
  )
})
