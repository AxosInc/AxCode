export * as MarketplaceAdapt from "./adapt.js"

import type { Marketplace } from "@axcode/schema/marketplace"
import type { Meta, Scan } from "./scan.js"

/** A file the installer will write, with the path it lands on inside the config directory. */
export interface PlannedFile {
  readonly path: string
  readonly kind: Marketplace.Kind
  readonly content: string
  /** The file inside the plugin this came from, for the preview. */
  readonly origin: string
  readonly bytes: number
}

/** An MCP server the installer will merge into the config document. */
export interface PlannedServer {
  readonly name: string
  readonly config: unknown
}

export interface Plan {
  readonly files: readonly PlannedFile[]
  readonly servers: readonly PlannedServer[]
  readonly notes: readonly string[]
  /** Files the plugin ships that are not installed, and why. */
  readonly skipped: readonly string[]
}

const yaml = (value: string) => JSON.stringify(value)

const bytesOf = (content: string) => Buffer.byteLength(content)

const segments = (value: string) =>
  value
    .split("/")
    .map((segment) => segment.replace(/[^A-Za-z0-9._-]/gu, "-"))
    .filter((segment) => segment !== "" && segment !== "." && segment !== "..")

const namespaced = (kind: "agents" | "commands", plugin: string, id: string) =>
  `${kind}/${[...segments(plugin), ...segments(id)].join("/")}.md`

export const commandPath = (plugin: string, id: string) => namespaced("commands", plugin, id)

export const agentPath = (plugin: string, id: string) => namespaced("agents", plugin, id)

/**
 * Turns a scanned Claude Code plugin into the files this config loads.
 *
 * Names are prefixed with the plugin name so two marketplaces cannot collide, and every skill carries the
 * catalogue and version it came from in its frontmatter metadata. Hooks are never adapted: they run command lines on
 * every tool call, and adapting one would turn an install into code execution.
 */
export function plan(plugin: string, source: string, scanned: Scan, version?: string): Plan {
  const files: PlannedFile[] = []
  const notes: string[] = []
  const skipped: string[] = []

  const skillName = (id: string) => `${plugin}-${id}`

  for (const skill of scanned.skills) {
    const target = `skills/${skillName(skill.id)}`
    const frontmatter = [
      "---",
      `name: ${yaml(skill.name ?? skill.id)}`,
      ...(skill.description === undefined ? [] : [`description: ${yaml(skill.description)}`]),
      "metadata:",
      `  marketplace: ${yaml(source)}`,
      `  plugin: ${yaml(plugin)}`,
      ...(version === undefined ? [] : [`  version: ${yaml(version)}`]),
      "---",
      "",
    ].join("\n")
    const content = `${frontmatter}${skill.body}`
    files.push({
      path: `${target}/SKILL.md`,
      kind: "skill",
      content,
      origin: `skills/${skill.id}/SKILL.md`,
      bytes: bytesOf(content),
    })
    for (const extra of skill.extra) {
      files.push({
        path: `${target}/${extra.path}`,
        kind: "skill",
        content: extra.content,
        origin: `skills/${skill.id}/${extra.path}`,
        bytes: bytesOf(extra.content),
      })
    }
  }

  for (const command of scanned.commands) {
    const content = [
      "---",
      ...(command.description === undefined ? [] : [`description: ${yaml(command.description)}`]),
      "metadata:",
      `  marketplace: ${yaml(source)}`,
      `  plugin: ${yaml(plugin)}`,
      ...(version === undefined ? [] : [`  version: ${yaml(version)}`]),
      "---",
      "",
      command.body,
    ].join("\n")
    files.push({
      path: commandPath(plugin, command.id),
      kind: "command",
      content,
      origin: `commands/${command.id}.md`,
      bytes: bytesOf(content),
    })
  }

  for (const agent of scanned.agents) {
    const content = [
      "---",
      ...(agent.description === undefined ? [] : [`description: ${yaml(agent.description)}`]),
      'mode: "subagent"',
      "metadata:",
      `  marketplace: ${yaml(source)}`,
      `  plugin: ${yaml(plugin)}`,
      ...(version === undefined ? [] : [`  version: ${yaml(version)}`]),
      "---",
      "",
      agent.body,
    ].join("\n")
    files.push({
      path: agentPath(plugin, agent.id),
      kind: "agent",
      content,
      origin: `agents/${agent.id}.md`,
      bytes: bytesOf(content),
    })
  }

  if (scanned.hooks.length > 0)
    skipped.push(...scanned.hooks.map((file) => `${file}: hooks run command lines on every tool call`))

  const servers: PlannedServer[] = Object.entries(scanned.mcp ?? {}).flatMap(([name, config]) => {
    const mapped = mcpServer(config)
    if (mapped === undefined) {
      skipped.push(`.mcp.json:${name}: unrecognised server shape`)
      return []
    }
    return [{ name, config: mapped }]
  })

  if (servers.length > 0)
    notes.push(`Adds ${servers.map((server) => server.name).join(", ")} to mcp.servers in axcode.json`)

  return { files, servers, notes, skipped }
}

/** Claude Code's `{command, args, env}` and `{type:"http", url}` shapes, read as this config's MCP servers. */
export function mcpServer(value: unknown): unknown {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined
  const record = value as Record<string, unknown>
  const command = record.command
  const url = record.url
  if (typeof url === "string" && url !== "") {
    const headers = record.headers
    return {
      type: "remote",
      url,
      ...(typeof headers === "object" && headers !== null && !Array.isArray(headers) ? { headers } : {}),
      ...(record.disabled === true ? { disabled: true } : {}),
    }
  }
  if (typeof command !== "string" || command === "") return undefined
  const args = Array.isArray(record.args) ? record.args.filter((item): item is string => typeof item === "string") : []
  const environment =
    typeof record.env === "object" && record.env !== null && !Array.isArray(record.env)
      ? record.env
      : undefined
  return {
    type: "local",
    command: [command, ...args],
    ...(environment === undefined ? {} : { environment }),
    ...(typeof record.cwd === "string" ? { cwd: record.cwd } : {}),
    ...(record.disabled === true ? { disabled: true } : {}),
  }
}

/** The plugin metadata, joined with what the catalog declared, for the preview header. */
export function describe(scanned: Scan, declared: Meta | undefined) {
  return {
    description: declared?.description ?? scanned.meta.description,
    version: declared?.version ?? scanned.meta.version,
    author: declared?.author ?? scanned.meta.author,
    homepage: declared?.homepage ?? scanned.meta.homepage,
    keywords: [...new Set([...scanned.meta.keywords, ...(declared?.keywords ?? [])])],
  }
}
