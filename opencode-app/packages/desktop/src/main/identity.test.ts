import { expect, test } from "bun:test"
import { isCollidingDevShortcut, resolveIdentity } from "./identity"

test.each([
  {
    channel: "dev",
    packaged: true,
    appName: "AxCode Dev",
    appID: "ai.axcode.desktop.dev",
    appUserModelID: "ai.axcode.desktop.dev",
  },
  {
    channel: "beta",
    packaged: true,
    appName: "AxCode Beta",
    appID: "ai.axcode.desktop.beta",
    appUserModelID: "ai.axcode.desktop.beta",
  },
  {
    channel: "prod",
    packaged: true,
    appName: "AxCode",
    appID: "ai.axcode.desktop",
    appUserModelID: "ai.axcode.desktop",
  },
  {
    channel: "local",
    packaged: false,
    appName: "AxCode Dev",
    appID: "ai.axcode.desktop.dev",
    appUserModelID: "ai.axcode.desktop.local",
  },
  {
    channel: "dev",
    packaged: false,
    appName: "AxCode Dev",
    appID: "ai.axcode.desktop.dev",
    appUserModelID: "ai.axcode.desktop.local",
  },
] as const)(
  "identity for $channel (packaged=$packaged) isolates unpackaged AUMID from installed channels",
  ({ channel, packaged, appName, appID, appUserModelID }) => {
    expect(resolveIdentity(channel, packaged)).toEqual({ appName, appID, appUserModelID })
  },
)

const installedExe = "C:\\Users\\user\\AppData\\Local\\Programs\\ai.axcode.desktop.dev\\AxCode Dev.exe"

const devElectron = "D:\\repo\\node_modules\\electron\\dist\\electron.exe"

test.each([
  {
    name: "unpackaged Electron.lnk claiming the installed dev AUMID",
    shortcut: { appUserModelId: "ai.axcode.desktop.dev", target: devElectron },
    expected: true,
  },
  {
    name: "case-insensitive AUMID match",
    shortcut: { appUserModelId: "AI.AxCode.Desktop.Dev", target: devElectron },
    expected: true,
  },
  {
    name: "unpackaged Electron.lnk with the isolated local AUMID",
    shortcut: { appUserModelId: "ai.axcode.desktop.local", target: devElectron },
    expected: false,
  },
  {
    name: "unrelated app shortcut",
    shortcut: { appUserModelId: "com.example.other", target: devElectron },
    expected: false,
  },
  {
    name: "shortcut without an AUMID",
    shortcut: { target: devElectron },
    expected: false,
  },
  {
    name: "shortcut targeting the installed executable itself",
    shortcut: { appUserModelId: "ai.axcode.desktop.dev", target: installedExe.toLowerCase() },
    expected: false,
  },
])("isCollidingDevShortcut returns $expected for $name", ({ shortcut, expected }) => {
  expect(isCollidingDevShortcut(shortcut, "ai.axcode.desktop.dev", installedExe)).toBe(expected)
})
