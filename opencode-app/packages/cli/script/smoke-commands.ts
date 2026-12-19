#!/usr/bin/env bun

import fs from "node:fs/promises"
import os from "node:os"
import path from "node:path"

type Entry = { name: string; source?: string; plugin?: string; description?: string }

type Requirement = {
  readonly label: string
  readonly matches: (entry: Entry) => boolean
}

const binary = process.argv[2] ? path.resolve(process.argv[2]) : path.join(import.meta.dir, "../src/index.ts")
const preload = process.argv[2]
  ? undefined
  : Bun.resolveSync("@opentui/solid/preload", path.join(import.meta.dir, ".."))
const root = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), "axcode-commands-smoke-")))
const home = path.join(root, "home")
const project = path.join(root, "project")
const config = path.join(home, ".config", "axcode")

const requirements: Requirement[] = [
  { label: "builtin /init", matches: (entry) => entry.name === "init" && entry.source === "builtin" },
  { label: "builtin /review", matches: (entry) => entry.name === "review" && entry.source === "builtin" },
  { label: "builtin /plugin", matches: (entry) => entry.name === "plugin" && entry.source === "builtin" },
  { label: "claude command /smoke-claude", matches: (entry) => entry.name === "smoke-claude" && entry.source === "user" },
  {
    label: "installed marketplace command /smoke-marketplace/deploy",
    matches: (entry) => entry.name === "smoke-marketplace/deploy",
  },
  { label: "skill command /smoke-skill", matches: (entry) => entry.name === "smoke-skill" && entry.source === "skill" },
]

async function clientBuiltins(): Promise<Entry[]> {
  const source = await Bun.file(path.join(import.meta.dir, "../../app/src/composer/commands.tsx")).text()
  if (!/id:\s*"plugin\.marketplace"[\s\S]{0,300}?slash:\s*"plugin"/.test(source)) return []
  return [{ name: "plugin", source: "builtin", plugin: "client" }]
}

const env = {
  ...Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith("OPENCODE_"))),
  HOME: home,
  USERPROFILE: home,
  OPENCODE_TEST_HOME: home,
  XDG_CONFIG_HOME: path.join(home, ".config"),
  XDG_DATA_HOME: path.join(home, ".local", "share"),
  XDG_STATE_HOME: path.join(home, ".local", "state"),
  XDG_CACHE_HOME: path.join(home, ".cache"),
  OPENCODE_CONFIG_DIR: config,
  OPENCODE_CONFIG_CONTENT: "{}",
  OPENCODE_DISABLE_PROJECT_CONFIG: "1",
  OPENCODE_DB: path.join(root, "opencode.db"),
  OPENCODE_DISABLE_MODELS_FETCH: "1",
  OPENCODE_DISABLE_FILEWATCHER: "true",
}

async function prepare() {
  await fs.mkdir(project, { recursive: true })
  await fs.mkdir(path.join(home, ".claude", "commands"), { recursive: true })
  await Bun.write(
    path.join(home, ".claude", "commands", "smoke-claude.md"),
    ["---", "description: Claude compatibility command", "---", "", "Smoke test body."].join("\n"),
  )
  await fs.mkdir(path.join(config, "commands", "smoke-marketplace"), { recursive: true })
  await Bun.write(
    path.join(config, "commands", "smoke-marketplace", "deploy.md"),
    ["---", "description: Installed marketplace command", "---", "", "Deploy $ARGUMENTS."].join("\n"),
  )
  await fs.mkdir(path.join(config, "skills", "smoke-skill"), { recursive: true })
  await Bun.write(
    path.join(config, "skills", "smoke-skill", "SKILL.md"),
    ["---", "name: smoke-skill", "description: Smoke test skill", "---", "", "Skill body."].join("\n"),
  )
}

function lineReader(stream: ReadableStream<Uint8Array>) {
  const reader = stream.getReader()
  const decoder = new TextDecoder()
  const lines: string[] = []
  let buffer = ""
  let closed = false
  const drain = (prefix: string) => {
    const index = lines.findIndex((line) => line.startsWith(prefix))
    if (index === -1) return undefined
    return lines.splice(0, index + 1)[index]!.slice(prefix.length).trim()
  }
  return async (prefix: string, deadline: number) => {
    for (;;) {
      const found = drain(prefix)
      if (found !== undefined) return found
      if (closed) return undefined
      const remaining = deadline - Date.now()
      if (remaining <= 0) return undefined
      const result = await Promise.race([reader.read(), Bun.sleep(remaining).then(() => undefined)])
      if (result === undefined) return undefined
      if (result.done) {
        closed = true
        continue
      }
      buffer += decoder.decode(result.value, { stream: true })
      const parts = buffer.split(/\r?\n/)
      buffer = parts.pop() ?? ""
      lines.push(...parts)
    }
  }
}

async function collect(stream: ReadableStream<Uint8Array>) {
  const reader = stream.getReader()
  const decoder = new TextDecoder()
  let output = ""
  for (;;) {
    const result = await reader.read()
    if (result.done) break
    output += decoder.decode(result.value, { stream: true })
  }
  return output
}

function describe(entries: Entry[]) {
  return entries
    .map((entry) => `  ${entry.name} (${entry.source ?? "unknown"}${entry.plugin ? `:${entry.plugin}` : ""})`)
    .join("\n")
}

async function main() {
  await prepare()
  const createdAt = Date.now()
  const command = process.argv[2]
    ? [binary]
    : [process.execPath, "--preload", preload!, binary]
  const child = Bun.spawn([...command, "serve", "--hostname", "127.0.0.1", "--port", "0"], {
    cwd: project,
    env,
    stdin: "ignore",
    stdout: "pipe",
    stderr: "pipe",
  })
  const stderr = collect(child.stderr)
  const nextLine = lineReader(child.stdout)
  const deadline = createdAt + 120_000
  try {
    const urlLine = await nextLine("server listening on ", deadline)
    const passwordLine = urlLine === undefined ? undefined : await nextLine("server password ", deadline)
    if (!urlLine || !passwordLine) {
      const details = await Promise.race([stderr, Bun.sleep(1000).then(() => "(stderr still open)")])
      throw new Error(`CLI did not report a listening server within the deadline. stderr:\n${details}`)
    }
    const endpoint = new URL("/api/command", urlLine)
    endpoint.searchParams.set("location[directory]", project)
    const headers = { authorization: `Basic ${Buffer.from(`opencode:${passwordLine}`).toString("base64")}` }
    let entries: Entry[] = []
    while (Date.now() < deadline) {
      const response = await fetch(endpoint, { headers })
      if (!response.ok) throw new Error(`GET ${endpoint.pathname} returned ${response.status}: ${await response.text()}`)
      const body = (await response.json()) as { data?: Entry[] }
      entries = [...(body.data ?? []), ...(await clientBuiltins())]
      if (requirements.every((requirement) => entries.some(requirement.matches))) break
      await Bun.sleep(250)
    }
    const missing = requirements.filter((requirement) => !entries.some(requirement.matches))
    if (missing.length === 0) {
      console.log(`slash-command smoke passed with ${entries.length} commands from ${root}`)
      return
    }
    console.error(`slash-command smoke failed: missing ${missing.length} of ${requirements.length} expected commands`)
    console.error("missing:")
    for (const requirement of missing) console.error(`  - ${requirement.label}`)
    console.error("actual commands:")
    console.error(describe(entries))
    process.exitCode = 1
  } finally {
    child.kill("SIGKILL")
    await child.exited
    await fs.rm(root, { recursive: true, force: true })
  }
}

try {
  await main()
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error))
  process.exitCode = 1
}
