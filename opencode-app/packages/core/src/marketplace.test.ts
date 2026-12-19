import { afterEach, describe, expect, test } from "bun:test"
import { mkdir, mkdtemp, readFile, rm, stat, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { FSUtil } from "@axcode/util/fs-util"
import { LayerNode } from "@axcode/util/effect/layer-node"
import { Effect } from "effect"
import { updateDecision } from "./marketplace.js"
import { MarketplaceAdapt } from "./marketplace/adapt.js"
import { MarketplaceCatalog } from "./marketplace/catalog.js"
import { MarketplaceInstall } from "./marketplace/install.js"
import { MarketplaceMigrate } from "./marketplace/migrate.js"
import { MarketplaceScan, type Scan } from "./marketplace/scan.js"

// A node layer has to be compiled before it can be provided; the raw node is a builder, not a Layer.
const fsLayer = LayerNode.compile(FSUtil.node)
const run = <A, E>(effect: Effect.Effect<A, E, FSUtil.Service>) => Effect.runPromise(effect.pipe(Effect.provide(fsLayer)))

const directories: string[] = []
const tempDir = async () => {
  const directory = await mkdtemp(path.join(tmpdir(), "axcode-marketplace-"))
  directories.push(directory)
  return directory
}

afterEach(async () => {
  await Promise.all(directories.splice(0).map((directory) => rm(directory, { recursive: true, force: true })))
})

async function seed(directory: string, files: Record<string, string>) {
  for (const [name, content] of Object.entries(files)) {
    const target = path.join(directory, name)
    await mkdir(path.dirname(target), { recursive: true })
    await writeFile(target, content)
  }
}


const file = (path: string, content: string) => ({ path, content, bytes: Buffer.byteLength(content) })

const pluginFiles = [
  file(
    ".claude-plugin/plugin.json",
    JSON.stringify({ name: "review-kit", version: "1.2.0", description: "Review helpers", keywords: ["review"] }),
  ),
  file(
    "skills/summarise/SKILL.md",
    ["---", "name: Summarise", "description: Summarise a diff", "---", "", "Read the diff and summarise it."].join("\n"),
  ),
  file("skills/summarise/scripts/run.sh", "#!/bin/sh\necho ok\n"),
  file("commands/review.md", ["---", "description: Review a change", "allowed-tools: Read, Grep", "---", "", "Review $ARGUMENTS"].join("\n")),
  file("agents/checker.md", ["---", "name: checker", "description: Checks the change", "tools: Read, Grep", "---", "", "Check the change."].join("\n")),
  file("hooks/hooks.json", JSON.stringify({ hooks: { PostToolUse: [] } })),
  file(".mcp.json", JSON.stringify({ mcpServers: { docs: { command: "npx", args: ["docs-server"] } } })),
  file("README.md", "# Review kit"),
]

describe("MarketplaceCatalog.parseSource", () => {
  test("reads the forms a catalog can be named by", () => {
    expect(MarketplaceCatalog.parseSource("acme/plugins")).toEqual({ type: "github", owner: "acme", repo: "plugins" })
    expect(MarketplaceCatalog.parseSource("https://github.com/acme/plugins.git")).toEqual({
      type: "github",
      owner: "acme",
      repo: "plugins",
    })
    expect(MarketplaceCatalog.parseSource("https://github.com/acme/plugins/tree/dev")).toEqual({
      type: "github",
      owner: "acme",
      repo: "plugins",
      ref: "dev",
    })
    expect(MarketplaceCatalog.parseSource("./fixtures/marketplace")).toEqual({
      type: "local",
      directory: path.resolve("./fixtures/marketplace"),
    })
  })

  test("refuses what it cannot read instead of guessing", () => {
    expect(MarketplaceCatalog.parseSource("")).toEqual({ error: "Empty marketplace source" })
    expect(MarketplaceCatalog.parseSource("https://gitlab.com/acme/plugins")).toEqual({
      error: "Only GitHub and local marketplace sources are supported: gitlab.com",
    })
  })
})

describe("MarketplaceCatalog.entryTarget", () => {
  const catalog = { type: "github", owner: "acme", repo: "plugins" } as const

  test("keeps a relative source inside its own catalog repository", () => {
    expect(MarketplaceCatalog.entryTarget("./plugins/review", catalog)).toEqual({
      location: catalog,
      path: "plugins/review",
    })
    expect(MarketplaceCatalog.entryTarget(undefined, catalog)).toEqual({ location: catalog, path: "" })
  })

  test("follows an entry that lives in another repository, the way the official catalog publishes them", () => {
    expect(
      MarketplaceCatalog.entryTarget(
        {
          source: "git-subdir",
          url: "https://github.com/anthropics/claude-plugins-official.git",
          path: "plugins/code-review",
          ref: "main",
        },
        catalog,
      ),
    ).toEqual({ location: { type: "github", owner: "anthropics", repo: "claude-plugins-official", ref: "main" }, path: "plugins/code-review" })

    expect(MarketplaceCatalog.entryTarget({ source: "github", repo: "xmtp/xmtp-docs-mcp" }, catalog)).toEqual({
      location: { type: "github", owner: "xmtp", repo: "xmtp-docs-mcp" },
      path: "",
    })

    expect(
      MarketplaceCatalog.entryTarget(
        { source: "url", url: "https://github.com/0xProject/0x-ai.git", sha: "0167bbb411cc972b966127d23c23de801061fa99" },
        catalog,
      ),
    ).toEqual({
      location: {
        type: "github",
        owner: "0xProject",
        repo: "0x-ai",
        ref: "0167bbb411cc972b966127d23c23de801061fa99",
      },
      path: "",
    })
  })

  test("refuses a host it cannot read and a path that escapes its repository", () => {
    expect(
      MarketplaceCatalog.entryTarget({ source: "git-subdir", url: "https://gitlab.com/acme/plugin.git" }, catalog),
    ).toEqual({ error: "Only GitHub and local marketplace sources are supported: gitlab.com" })
    expect(MarketplaceCatalog.entryTarget({ source: "url", url: "https://github.com/acme/x", path: "../x" }, catalog)).toEqual({
      error: "Remote plugin source is not supported: ../x",
    })
  })
})

describe("MarketplaceScan.scan", () => {
  test("splits a plugin into the kinds this config loads", () => {
    const scanned = MarketplaceScan.scan(pluginFiles)
    expect(scanned.meta.version).toBe("1.2.0")
    expect(scanned.skills.map((skill) => skill.id)).toEqual(["summarise"])
    expect(scanned.skills[0]!.extra.map((item) => item.path)).toEqual(["scripts/run.sh"])
    expect(scanned.commands.map((command) => command.id)).toEqual(["review"])
    expect(scanned.agents.map((agent) => agent.id)).toEqual(["checker"])
    expect(scanned.hooks).toEqual(["hooks/hooks.json"])
    expect(Object.keys(scanned.mcp ?? {})).toEqual(["docs"])
    expect(scanned.readme).toContain("Review kit")
    expect(MarketplaceScan.kinds(scanned)).toEqual(["skill", "command", "agent", "mcp", "hook"])
  })

  test("follows a manifest that points at another layout", () => {
    const scanned = MarketplaceScan.scan([
      file(
        ".claude-plugin/plugin.json",
        JSON.stringify({
          name: "flat",
          commands: ["./src/cmd", "./one-off.md"],
          agents: "./src/agents",
          skills: "./src/skills",
          mcpServers: "./src/mcp.json",
        }),
      ),
      file("src/cmd/deploy/staging.md", "Deploy to staging"),
      file("src/cmd/release.md", "Cut a release"),
      file("one-off.md", "Run once"),
      file("src/agents/checker.md", "Check it"),
      file("src/skills/summarise/SKILL.md", ["---", "description: Summarise", "---", "Summarise"].join("\n")),
      file("src/skills/release.md", ["---", "description: Release notes", "---", "Write notes"].join("\n")),
      file("src/mcp.json", JSON.stringify({ mcpServers: { docs: { command: "npx", args: ["docs"] } } })),
    ])
    expect(scanned.commands.map((command) => command.id)).toEqual(["deploy/staging", "one-off", "release"])
    expect(scanned.agents.map((agent) => agent.id)).toEqual(["checker"])
    expect(scanned.skills.map((skill) => skill.id)).toEqual(["release", "summarise"])
    expect(Object.keys(scanned.mcp ?? {})).toEqual(["docs"])
    expect(scanned.other).toEqual([])
  })
})

describe("MarketplaceAdapt.plan", () => {
  test("writes where the config loaders already look, with attribution", () => {
    const scanned = MarketplaceScan.scan(pluginFiles)
    const planned = MarketplaceAdapt.plan("review-kit", "acme/plugins", scanned, "1.2.0")
    const targets = planned.files.map((entry) => entry.path).toSorted()
    expect(targets).toEqual([
      "agents/review-kit/checker.md",
      "commands/review-kit/review.md",
      "skills/review-kit-summarise/SKILL.md",
      "skills/review-kit-summarise/scripts/run.sh",
    ])
    const skill = planned.files.find((entry) => entry.path.endsWith("SKILL.md"))!
    expect(skill.content).toContain('marketplace: "acme/plugins"')
    expect(skill.content).toContain('version: "1.2.0"')
    expect(skill.content).toContain('description: "Summarise a diff"')
    const agent = planned.files.find((entry) => entry.kind === "agent")!
    expect(agent.content).toContain('mode: "subagent"')
    // A hook runs command lines on every tool call, so it is listed and never adapted.
    expect(planned.files.some((entry) => entry.kind === "hook")).toBe(false)
    expect(planned.skipped.join(" ")).toContain("hooks/hooks.json")
    expect(planned.servers).toEqual([
      { name: "docs", config: { type: "local", command: ["npx", "docs-server"] } },
    ])
  })

  test("maps both MCP server shapes and skips what it cannot read", () => {
    expect(MarketplaceAdapt.mcpServer({ type: "http", url: "https://example.com/mcp" })).toEqual({
      type: "remote",
      url: "https://example.com/mcp",
    })
    expect(MarketplaceAdapt.mcpServer({ command: "node", args: ["server.js"], env: { TOKEN: "x" } })).toEqual({
      type: "local",
      command: ["node", "server.js"],
      environment: { TOKEN: "x" },
    })
    expect(MarketplaceAdapt.mcpServer({ type: "stdio" })).toBeUndefined()
  })
})

describe("MarketplaceInstall", () => {
  const planned = () => {
    const scanned: Scan = MarketplaceScan.scan(pluginFiles)
    return { scanned, plan: MarketplaceAdapt.plan("review-kit", "acme/plugins", scanned, "1.2.0") }
  }

  test("installs, records what it owns, and removes exactly that", async () => {
    const directory = await tempDir()
    const { scanned, plan } = planned()
    const applied = await run(
      Effect.gen(function* () {
        const fs = yield* FSUtil.Service
        return yield* MarketplaceInstall.apply(fs, { directory, serversDirectory: directory }, plan, {
          name: "review-kit",
          source: "acme/plugins",
          scope: "global",
          kinds: MarketplaceScan.kinds(scanned),
          version: "1.2.0",
          at: 1,
        })
      }),
    )
    expect(applied.files.toSorted()).toEqual([
      "agents/review-kit/checker.md",
      "commands/review-kit/review.md",
      "skills/review-kit-summarise/SKILL.md",
      "skills/review-kit-summarise/scripts/run.sh",
    ])
    expect(applied.mcp).toEqual(["docs"])

    const document = JSON.parse(await readFile(path.join(directory, "axcode.json"), "utf8"))
    expect(document.mcp.servers.docs).toEqual({ type: "local", command: ["npx", "docs-server"] })
    const lock = JSON.parse(await readFile(path.join(directory, ".marketplace.lock.json"), "utf8"))
    expect(lock.items).toHaveLength(1)
    expect(lock.items[0].name).toBe("review-kit")
    expect(await stat(path.join(directory, "commands/review-kit/review.md"))).toBeDefined()

    await run(
      Effect.gen(function* () {
        const fs = yield* FSUtil.Service
        return yield* MarketplaceInstall.revert(fs, { directory, serversDirectory: directory }, "review-kit")
      }),
    )
    await expect(stat(path.join(directory, "commands/review-kit/review.md"))).rejects.toThrow()
    const after = JSON.parse(await readFile(path.join(directory, "axcode.json"), "utf8"))
    expect(after.mcp.servers.docs).toBeUndefined()
    const emptyLock = JSON.parse(await readFile(path.join(directory, ".marketplace.lock.json"), "utf8"))
    expect(emptyLock.items).toEqual([])
  })

  test("keeps markdown in the project and its MCP servers in the global config", async () => {
    const global = await tempDir()
    const project = await tempDir()
    const { scanned, plan } = planned()
    const paths = { directory: project, serversDirectory: global }

    await run(
      Effect.gen(function* () {
        const fs = yield* FSUtil.Service
        return yield* MarketplaceInstall.apply(fs, paths, plan, {
          name: "review-kit",
          source: "acme/plugins",
          scope: "project",
          mcpScope: "global",
          kinds: MarketplaceScan.kinds(scanned),
          version: "1.2.0",
          at: 1,
        })
      }),
    )

    // The markdown belongs to the project; the server entry is global, and the project lock says so.
    expect(await readFile(path.join(project, "commands/review-kit/review.md"), "utf8")).toContain("Review")
    await expect(stat(path.join(global, "commands/review-kit/review.md"))).rejects.toThrow()
    const document = JSON.parse(await readFile(path.join(global, "axcode.json"), "utf8"))
    expect(document.mcp.servers.docs).toEqual({ type: "local", command: ["npx", "docs-server"] })
    await expect(stat(path.join(project, "axcode.json"))).rejects.toThrow()
    const lock = JSON.parse(await readFile(path.join(project, ".marketplace.lock.json"), "utf8"))
    expect(lock.items[0].scope).toBe("project")
    expect(lock.items[0].mcpScope).toBe("global")

    await run(
      Effect.gen(function* () {
        const fs = yield* FSUtil.Service
        return yield* MarketplaceInstall.revert(fs, paths, "review-kit")
      }),
    )

    await expect(stat(path.join(project, "commands/review-kit/review.md"))).rejects.toThrow()
    const after = JSON.parse(await readFile(path.join(global, "axcode.json"), "utf8"))
    expect(after.mcp.servers.docs).toBeUndefined()
  })
})

const legacyLock = (items: readonly Record<string, unknown>[]) =>
  JSON.stringify({ version: 1, items }, null, 2)

describe("MarketplaceMigrate", () => {
  test("moves flattened commands into the namespaced layout and rewrites the lock", async () => {
    const directory = await tempDir()
    const command = ["---", "description: Review a change", "---", "", "Review $ARGUMENTS"].join("\n")
    const skill = ["---", "name: Summarise", "---", "", "Summarise"].join("\n")
    const agent = ["---", "description: Checks", "---", "", "Check it."].join("\n")
    await seed(directory, {
      "commands/review-kit-review.md": command,
      "commands/review-kit-.md": "beside the point",
      "commands/other-tool.md": "another plugin's command",
      "skills/review-kit-summarise/SKILL.md": skill,
      "agents/review-kit/checker.md": agent,
      ".marketplace.lock.json": legacyLock([
        {
          name: "review-kit",
          version: "1.0.0",
          source: "acme/plugins",
          scope: "global",
          kinds: ["skill", "command", "agent"],
          files: [
            "commands/review-kit-review.md",
            "commands/review-kit-.md",
            "commands/other-tool.md",
            "skills/review-kit-summarise/SKILL.md",
            "agents/review-kit/checker.md",
          ],
          mcp: [],
          at: 1,
        },
      ]),
    })

    const migrations = await run(
      Effect.gen(function* () {
        const fs = yield* FSUtil.Service
        return yield* MarketplaceMigrate.run(fs, [directory])
      }),
    )

    expect(migrations).toEqual([
      {
        name: "review-kit",
        directory,
        moves: [{ from: "commands/review-kit-review.md", to: "commands/review-kit/review.md" }],
        dropped: [],
      },
    ])
    expect(await readFile(path.join(directory, "commands/review-kit/review.md"), "utf8")).toBe(command)
    await expect(stat(path.join(directory, "commands/review-kit-review.md"))).rejects.toThrow()
    // Only the flattened command for this plugin moved: the skill, the agent and the other files stayed put.
    expect(await readFile(path.join(directory, "skills/review-kit-summarise/SKILL.md"), "utf8")).toBe(skill)
    expect(await readFile(path.join(directory, "agents/review-kit/checker.md"), "utf8")).toBe(agent)
    expect(await readFile(path.join(directory, "commands/other-tool.md"), "utf8")).toBe("another plugin's command")
    expect(await readFile(path.join(directory, "commands/review-kit-.md"), "utf8")).toBe("beside the point")

    const lock = JSON.parse(await readFile(path.join(directory, ".marketplace.lock.json"), "utf8"))
    expect(lock.items[0].files).toEqual([
      "commands/review-kit/review.md",
      "commands/review-kit-.md",
      "commands/other-tool.md",
      "skills/review-kit-summarise/SKILL.md",
      "agents/review-kit/checker.md",
    ])

    const written = await readFile(path.join(directory, ".marketplace.lock.json"), "utf8")
    const again = await run(
      Effect.gen(function* () {
        const fs = yield* FSUtil.Service
        return yield* MarketplaceMigrate.run(fs, [directory])
      }),
    )
    expect(again).toEqual([])
    expect(await readFile(path.join(directory, ".marketplace.lock.json"), "utf8")).toBe(written)
  })

  test("matches a plugin whose own name has a hyphen by the whole name", async () => {
    const directory = await tempDir()
    await seed(directory, {
      "commands/code-review-kit-deep.md": "deep review",
      "commands/review-kit-review.md": "review",
      ".marketplace.lock.json": legacyLock([
        {
          name: "code-review-kit",
          source: "acme/plugins",
          scope: "global",
          kinds: ["command"],
          files: ["commands/code-review-kit-deep.md"],
          mcp: [],
          at: 1,
        },
        {
          name: "review-kit",
          source: "acme/plugins",
          scope: "global",
          kinds: ["command"],
          files: ["commands/review-kit-review.md"],
          mcp: [],
          at: 1,
        },
      ]),
    })

    const migrations = await run(
      Effect.gen(function* () {
        const fs = yield* FSUtil.Service
        return yield* MarketplaceMigrate.run(fs, [directory])
      }),
    )

    expect(migrations.map((migration) => migration.moves)).toEqual([
      [{ from: "commands/code-review-kit-deep.md", to: "commands/code-review-kit/deep.md" }],
      [{ from: "commands/review-kit-review.md", to: "commands/review-kit/review.md" }],
    ])
    expect(await readFile(path.join(directory, "commands/code-review-kit/deep.md"), "utf8")).toBe("deep review")
    expect(await readFile(path.join(directory, "commands/review-kit/review.md"), "utf8")).toBe("review")
  })

  test("keeps the namespaced copy when the flat one is stale, and drops a flat path whose file is gone", async () => {
    const directory = await tempDir()
    await seed(directory, {
      "commands/review-kit/review.md": "current copy",
      "commands/review-kit-review.md": "stale flat copy",
      "commands/review-kit-missing.md": "",
      ".marketplace.lock.json": legacyLock([
        {
          name: "review-kit",
          source: "acme/plugins",
          scope: "global",
          kinds: ["command"],
          files: ["commands/review-kit-review.md", "commands/review-kit-missing.md"],
          mcp: [],
          at: 1,
        },
      ]),
    })
    await rm(path.join(directory, "commands/review-kit-missing.md"))

    const migrations = await run(
      Effect.gen(function* () {
        const fs = yield* FSUtil.Service
        return yield* MarketplaceMigrate.run(fs, [directory])
      }),
    )

    expect(migrations[0]?.moves).toEqual([
      { from: "commands/review-kit-review.md", to: "commands/review-kit/review.md" },
      { from: "commands/review-kit-missing.md", to: "commands/review-kit/missing.md" },
    ])
    expect(migrations[0]?.dropped).toEqual(["commands/review-kit-missing.md"])
    // The namespaced file that was already there is the copy that survives.
    expect(await readFile(path.join(directory, "commands/review-kit/review.md"), "utf8")).toBe("current copy")
    await expect(stat(path.join(directory, "commands/review-kit/missing.md"))).rejects.toThrow()
    const lock = JSON.parse(await readFile(path.join(directory, ".marketplace.lock.json"), "utf8"))
    expect(lock.items[0].files).toEqual([
      "commands/review-kit/review.md",
      "commands/review-kit/missing.md",
    ])
  })
})

describe("MarketplaceInstall over an existing entry", () => {
  test("removes the files and servers the previous install owned and the new one does not ship", async () => {
    const directory = await tempDir()
    const { scanned, plan } = (() => {
      const scanned = MarketplaceScan.scan(pluginFiles)
      return { scanned, plan: MarketplaceAdapt.plan("review-kit", "acme/plugins", scanned, "1.2.0") }
    })()
    await seed(directory, {
      "commands/review-kit-review.md": "old flat command",
      "commands/review-kit-retired.md": "old flat command that is gone",
      "skills/review-kit-summarise/SKILL.md": "old skill",
      "axcode.json": JSON.stringify({
        mcp: {
          servers: {
            docs: { type: "local", command: ["npx", "docs-server"] },
            retired: { type: "local", command: ["npx", "retired-server"] },
          },
        },
      }),
      ".marketplace.lock.json": legacyLock([
        {
          name: "review-kit",
          version: "1.0.0",
          source: "acme/plugins",
          scope: "global",
          kinds: ["skill", "command", "mcp"],
          files: [
            "commands/review-kit-review.md",
            "commands/review-kit-retired.md",
            "skills/review-kit-summarise/SKILL.md",
          ],
          mcp: ["docs", "retired"],
          at: 1,
        },
      ]),
    })

    const applied = await run(
      Effect.gen(function* () {
        const fs = yield* FSUtil.Service
        return yield* MarketplaceInstall.apply(fs, { directory, serversDirectory: directory }, plan, {
          name: "review-kit",
          source: "acme/plugins",
          scope: "global",
          kinds: MarketplaceScan.kinds(scanned),
          version: "1.2.0",
          at: 2,
        })
      }),
    )

    await expect(stat(path.join(directory, "commands/review-kit-review.md"))).rejects.toThrow()
    await expect(stat(path.join(directory, "commands/review-kit-retired.md"))).rejects.toThrow()
    expect(await readFile(path.join(directory, "commands/review-kit/review.md"), "utf8")).toContain("Review")
    expect(applied.notes.join(" ")).toContain("Removed 2 files the previous install owned")
    // The server the new version still ships stays owned, and the one it dropped leaves the document.
    expect(applied.mcp).toEqual(["docs"])
    const document = JSON.parse(await readFile(path.join(directory, "axcode.json"), "utf8"))
    expect(document.mcp.servers.docs).toEqual({ type: "local", command: ["npx", "docs-server"] })
    expect(document.mcp.servers.retired).toBeUndefined()
    const lock = JSON.parse(await readFile(path.join(directory, ".marketplace.lock.json"), "utf8"))
    expect(lock.items[0].files.toSorted()).toEqual([
      "agents/review-kit/checker.md",
      "commands/review-kit/review.md",
      "skills/review-kit-summarise/SKILL.md",
      "skills/review-kit-summarise/scripts/run.sh",
    ])
    expect(lock.items[0].mcp).toEqual(["docs"])
  })
})

describe("updateDecision", () => {
  const listed = (version: string | undefined) => ({
    name: "review-kit",
    source: "acme/plugins",
    path: "",
    location: { type: "local" as const, directory: path.join(tmpdir(), "marketplace") },
    tags: [],
    ...(version === undefined ? {} : { version }),
  })

  test("leaves an entry alone when the catalog shows nothing new", () => {
    expect(updateDecision({ name: "review-kit", version: "1.2.0" }, undefined, []).action).toBe("skip")
    expect(updateDecision({ name: "review-kit", version: "1.2.0" }, listed(undefined), []).action).toBe("skip")
    expect(updateDecision({ name: "review-kit", version: "1.2.0" }, listed("1.2.0"), []).action).toBe("skip")
  })

  test("a pin outranks a version the catalog offers", () => {
    expect(updateDecision({ name: "review-kit", version: "1.2.0" }, listed("1.3.0"), []).action).toBe("update")
    expect(updateDecision({ name: "review-kit", version: "1.2.0" }, listed("1.3.0"), ["review-kit"]).action).toBe(
      "pinned",
    )
  })
})
