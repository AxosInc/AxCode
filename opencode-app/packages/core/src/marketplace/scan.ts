export * as MarketplaceScan from "./scan.js"

import { ConfigMarkdown } from "../config/markdown.js"
import { Option, Schema } from "effect"
import type { File } from "./catalog.js"

/** One skill directory: its SKILL.md and the files that sit beside it. */
export interface Skill {
  readonly id: string
  readonly name?: string
  readonly description?: string
  readonly body: string
  readonly extra: readonly { readonly path: string; readonly content: string }[]
}

export interface Command {
  readonly id: string
  readonly description?: string
  readonly body: string
}

export interface Agent {
  readonly id: string
  readonly description?: string
  readonly body: string
}

export interface Meta {
  readonly name?: string
  readonly version?: string
  readonly description?: string
  readonly author?: string
  readonly homepage?: string
  readonly keywords: readonly string[]
}

/** What a plugin directory holds, before anything is adapted. */
export interface Scan {
  readonly meta: Meta
  readonly skills: readonly Skill[]
  readonly commands: readonly Command[]
  readonly agents: readonly Agent[]
  readonly hooks: readonly string[]
  readonly mcp?: Readonly<Record<string, unknown>>
  readonly readme?: string
  readonly other: readonly string[]
}

const PluginMeta = Schema.Struct({
  name: Schema.String.pipe(Schema.optional),
  version: Schema.String.pipe(Schema.optional),
  description: Schema.String.pipe(Schema.optional),
  author: Schema.Union([
    Schema.String,
    Schema.Struct({ name: Schema.String.pipe(Schema.optional) }),
  ]).pipe(Schema.optional),
  homepage: Schema.String.pipe(Schema.optional),
  keywords: Schema.String.pipe(Schema.Array, Schema.optional),
})
const decodeMeta = Schema.decodeUnknownOption(PluginMeta)

const McpFile = Schema.Struct({
  mcpServers: Schema.Record(Schema.String, Schema.Unknown),
})
const decodeMcp = Schema.decodeUnknownOption(McpFile)

const field = (data: Record<string, unknown>, key: string) => {
  const value = data[key]
  if (typeof value === "string") return value
  return undefined
}

const markdown = (content: string) => {
  const parsed = ConfigMarkdown.parseOption(content)
  return parsed === undefined ? { data: {} as Record<string, unknown>, body: content } : { data: parsed.data, body: parsed.content }
}

const posix = (value: string) => value.replaceAll("\\", "/")

const idFromPath = (file: string, directory: string) =>
  posix(file)
    .replace(new RegExp(`^${directory}/`, "u"), "")
    .replace(/\.md$/u, "")

/**
 * Reads a plugin's files as a plugin: skills by directory, commands and agents by markdown path, MCP servers from
 * `.mcp.json`, hooks as paths only. Anything else is listed so a preview can say what it does not install.
 */
export function scan(files: readonly File[]): Scan {
  const metaFile =
    files.find((file) => file.path === ".claude-plugin/plugin.json") ?? files.find((file) => file.path === "plugin.json")
  const meta = metaFile ? readMeta(metaFile.content) : { keywords: [] as readonly string[] }
  const skillRoots = new Set<string>()
  for (const file of files) {
    const match = file.path.match(/^skills\/([^/]+)\/SKILL\.md$/u)
    if (match?.[1]) skillRoots.add(match[1])
  }
  const skills: Skill[] = []
  for (const id of [...skillRoots].toSorted()) {
    const main = files.find((file) => file.path === `skills/${id}/SKILL.md`)
    if (!main) continue
    const parsed = markdown(main.content)
    const extra = files
      .filter((file) => file.path.startsWith(`skills/${id}/`) && file.path !== `skills/${id}/SKILL.md`)
      .map((file) => ({
        path: file.path.slice(`skills/${id}/`.length),
        content: file.content,
      }))
    skills.push({
      id,
      body: parsed.body,
      extra,
      ...(field(parsed.data, "name") === undefined ? {} : { name: field(parsed.data, "name")! }),
      ...(field(parsed.data, "description") === undefined
        ? {}
        : { description: field(parsed.data, "description")! }),
    })
  }

  const doc = (file: File, directory: string): (Command | Agent) | undefined => {
    const parsed = markdown(file.content)
    const id = idFromPath(file.path, directory)
    if (id === "" || id.startsWith("..")) return undefined
    return {
      id,
      body: parsed.body,
      ...(field(parsed.data, "description") === undefined
        ? {}
        : { description: field(parsed.data, "description")! }),
    }
  }

  const commands = files
    .filter((file) => /^commands?\//u.test(file.path) && file.path.endsWith(".md"))
    .map((file) => doc(file, file.path.startsWith("command/") ? "command" : "commands"))
    .filter((item): item is Command => item !== undefined)
    .toSorted((a, b) => (a.id < b.id ? -1 : 1))

  const agents = files
    .filter((file) => /^agents?\//u.test(file.path) && file.path.endsWith(".md"))
    .map((file) => doc(file, file.path.startsWith("agent/") ? "agent" : "agents"))
    .filter((item): item is Agent => item !== undefined)
    .toSorted((a, b) => (a.id < b.id ? -1 : 1))

  const mcpFile = files.find((file) => file.path === ".mcp.json")
  const mcp = mcpFile === undefined ? undefined : readMcp(mcpFile.content)
  const readme = files.find((file) => /^readme\.md$/iu.test(file.path))?.content

  const consumed = (file: string) =>
    file === ".claude-plugin/plugin.json" ||
    file === "plugin.json" ||
    file === ".mcp.json" ||
    file === "hooks/hooks.json" ||
    /^readme\.md$/iu.test(file) ||
    /^skills\/[^/]+\//u.test(file) ||
    /^commands?\//u.test(file) ||
    /^agents?\//u.test(file)

  return {
    meta,
    skills,
    commands,
    agents,
    hooks: files.filter((file) => /^hooks?\//u.test(file.path)).map((file) => file.path),
    ...(mcp === undefined ? {} : { mcp }),
    ...(readme === undefined ? {} : { readme }),
    other: files.filter((file) => !consumed(file.path)).map((file) => file.path),
  }
}

function readMeta(content: string): Meta {
  const parse = Schema.decodeUnknownOption(Schema.fromJsonString(Schema.Unknown))
  const json = parse(content)
  if (Option.isNone(json)) return { keywords: [] }
  const decoded = decodeMeta(json.value)
  if (Option.isNone(decoded)) return { keywords: [] }
  const meta = decoded.value
  return {
    keywords: meta.keywords ?? [],
    ...(meta.name === undefined ? {} : { name: meta.name }),
    ...(meta.version === undefined ? {} : { version: meta.version }),
    ...(meta.description === undefined ? {} : { description: meta.description }),
    ...(meta.author === undefined
      ? {}
      : { author: typeof meta.author === "string" ? meta.author : meta.author.name }),
    ...(meta.homepage === undefined ? {} : { homepage: meta.homepage }),
  }
}

function readMcp(content: string): Readonly<Record<string, unknown>> | undefined {
  const parse = Schema.decodeUnknownOption(Schema.fromJsonString(Schema.Unknown))
  const json = parse(content)
  if (Option.isNone(json)) return undefined
  const decoded = decodeMcp(json.value)
  return Option.isNone(decoded) ? undefined : decoded.value.mcpServers
}

/** The kinds a scan would install, in a stable order. */
export function kinds(scanned: Scan) {
  return [
    ...(scanned.skills.length > 0 ? (["skill"] as const) : []),
    ...(scanned.commands.length > 0 ? (["command"] as const) : []),
    ...(scanned.agents.length > 0 ? (["agent"] as const) : []),
    ...(scanned.mcp && Object.keys(scanned.mcp).length > 0 ? (["mcp"] as const) : []),
    ...(scanned.hooks.length > 0 ? (["hook"] as const) : []),
  ]
}
