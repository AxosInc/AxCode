import { describe, expect, test } from "bun:test"
import { Schema } from "effect"
import { Config } from "@axcode/schema/config"
import { ConfigLsp } from "@axcode/core/lsp/config"
import { LspUri } from "@axcode/core/lsp/uri"

const doc = (lsp: unknown) =>
  Schema.decodeUnknownSync(Config.Document)({ type: "document", info: { lsp } })

describe("ConfigLsp.resolve", () => {
  test("is disabled when unset or false", () => {
    expect(ConfigLsp.resolve([])).toEqual({ enabled: false, servers: [] })
    expect(ConfigLsp.resolve([doc(false)])).toEqual({ enabled: false, servers: [] })
  })

  test("true enables every builtin sorted by name", () => {
    const resolved = ConfigLsp.resolve([doc(true)])
    expect(resolved.enabled).toBe(true)
    expect(resolved.servers.length).toBe(ConfigLsp.builtins.length)
    expect(resolved.servers.map((server) => server.name)).toEqual(
      [...ConfigLsp.builtins.map((server) => server.name)].sort((left, right) => left.localeCompare(right)),
    )
    expect(resolved.servers.every((server) => server.builtin)).toBe(true)
  })

  test("record keeps builtins, overrides fields, disables, and adds custom servers", () => {
    const resolved = ConfigLsp.resolve([
      doc({
        typescript: { command: ["tsserver-wrapper"], env: { NODE_OPTIONS: "--max-old-space-size=4096" } },
        eslint: { disabled: true },
        custom: {
          command: ["custom-lsp", "--stdio"],
          extensions: [".custom"],
          initialization: { feature: true },
        },
      }),
    ])
    const names = resolved.servers.map((server) => server.name)
    expect(names).not.toContain("eslint")
    expect(names).toContain("deno")
    expect(names).toContain("custom")
    const typescript = resolved.servers.find((server) => server.name === "typescript")
    expect(typescript?.command).toEqual(["tsserver-wrapper"])
    expect(typescript?.extensions).toEqual(
      ConfigLsp.builtins.find((server) => server.name === "typescript")?.extensions,
    )
    expect(typescript?.env).toEqual({ NODE_OPTIONS: "--max-old-space-size=4096" })
    const custom = resolved.servers.find((server) => server.name === "custom")
    expect(custom).toMatchObject({
      command: ["custom-lsp", "--stdio"],
      extensions: [".custom"],
      builtin: false,
      initialization: { feature: true },
    })
  })

  test("later records merge overrides and inherit earlier fields", () => {
    const resolved = ConfigLsp.resolve([
      doc({
        typescript: { command: ["first"], env: { A: "1" }, initialization: { one: 1 } },
        custom: { command: ["custom-lsp"], extensions: [".c1"] },
      }),
      doc({
        typescript: { command: ["second"], env: { B: "2" }, initialization: { two: 2 } },
      }),
    ])
    const typescript = resolved.servers.find((server) => server.name === "typescript")
    expect(typescript?.command).toEqual(["second"])
    expect(typescript?.env).toEqual({ A: "1", B: "2" })
    expect(typescript?.initialization).toEqual({ one: 1, two: 2 })
    expect(resolved.servers.find((server) => server.name === "custom")?.command).toEqual(["custom-lsp"])
  })

  test("boolean true after a record resets custom servers", () => {
    const resolved = ConfigLsp.resolve([
      doc({ custom: { command: ["custom-lsp"] } }),
      doc(true),
    ])
    expect(resolved.servers.map((server) => server.name)).not.toContain("custom")
    expect(resolved.servers.length).toBe(ConfigLsp.builtins.length)
  })

  test("disabled:false re-enables a previously disabled server", () => {
    const resolved = ConfigLsp.resolve([
      doc({ eslint: { disabled: true }, custom: { command: ["custom-lsp"], extensions: [".c1"] } }),
      doc({
        eslint: { disabled: false, command: ["vscode-eslint-language-server", "--stdio"] },
        custom: { disabled: false, command: ["custom-lsp"], extensions: [".c1"] },
      }),
    ])
    expect(resolved.servers.map((server) => server.name)).toContain("eslint")
    expect(resolved.servers.map((server) => server.name)).toContain("custom")
  })

  test("uses case-insensitive extension matching and dockerfile root files", () => {
    const resolved = ConfigLsp.resolve([doc(true)])
    const typescript = resolved.servers.find((server) => server.name === "typescript")!
    const dockerfile = resolved.servers.find((server) => server.name === "dockerfile")!
    expect(ConfigLsp.matchesServer(typescript, "C:\\repo\\SRC\\App.TS")).toBe(true)
    expect(ConfigLsp.matchesServer(dockerfile, "/repo/Dockerfile")).toBe(true)
    expect(ConfigLsp.matchesServer(dockerfile, "C:\\repo\\Dockerfile")).toBe(true)
    expect(ConfigLsp.matchesServer(dockerfile, "C:\\repo\\notes.txt")).toBe(false)
    expect(ConfigLsp.languageId("/repo/Dockerfile", dockerfile.extensions)).toBe("dockerfile")
    expect(ConfigLsp.languageId("/repo/app.tsx", typescript.extensions)).toBe("typescriptreact")
    expect(ConfigLsp.languageId("/repo/readme.md", typescript.extensions)).toBe("plaintext")
  })
})

describe("LspUri", () => {
  test("round-trips Windows drive paths", () => {
    const uri = LspUri.toFileUri("C:\\repo\\src\\index.ts")
    expect(uri).toBe("file:///C:/repo/src/index.ts")
    expect(LspUri.fromFileUri(uri)).toBe("C:\\repo\\src\\index.ts")
  })

  test("round-trips UNC paths", () => {
    const uri = LspUri.toFileUri("\\\\server\\share\\dir\\file.ts")
    expect(uri).toBe("file://server/share/dir/file.ts")
    expect(LspUri.fromFileUri(uri)).toBe("\\\\server\\share\\dir\\file.ts")
  })

  test("round-trips POSIX paths with spaces", () => {
    const uri = LspUri.toFileUri("/home/user/my project/a.ts")
    expect(uri).toBe("file:///home/user/my%20project/a.ts")
    expect(LspUri.fromFileUri(uri)).toBe("/home/user/my project/a.ts")
  })
})
