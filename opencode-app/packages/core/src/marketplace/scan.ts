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
  commands: Schema.Unknown.pipe(Schema.optional),
  agents: Schema.Unknown.pipe(Schema.optional),
  skills: Schema.Unknown.pipe(Schema.optional),
  hooks: Schema.Unknown.pipe(Schema.optional),
  mcpServers: Schema.Unknown.pipe(Schema.optional),
})
const decodeMeta = Schema.decodeUnknownOption(PluginMeta)

/** Manifest fields that point at where a plugin's files live, instead of the default folders. */
interface Pointers {
  readonly commands: readonly string[]
  readonly agents: readonly string[]
  readonly skills: readonly string[]
  readonly hooks: readonly string[]
  readonly mcp?: Readonly<Record<string, unknown>>
  readonly mcpFile?: string
}

const noPointers: Pointers = { commands: [], agents: [], skills: [], hooks: [] }

const pointerList = (value: unknown) => {
  if (typeof value === "string") return [value]
  if (!Array.isArray(value)) return []
  return value.filter((item): item is string => typeof item === "string")
}

const pointer = (value: string) => posix(value).replace(/^\.\//u, "").replace(/\/+$/u, "")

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
  const pointers = metaFile ? readPointers(metaFile.content) : noPointers
  const skills = readSkills(files, pointers)
  const commands = documents(files, /^commands?\//u, ["command", "commands"], pointers.commands).filter(
    (item): item is Command => item !== undefined,
  )
  const agents = documents(files, /^agents?\//u, ["agent", "agents"], pointers.agents).filter(
    (item): item is Agent => item !== undefined,
  )
  const mcpSource = files.find((file) => file.path === ".mcp.json")
  const mcpFromPointer =
    pointers.mcpFile === undefined ? undefined : files.find((file) => file.path === pointers.mcpFile)
  const mcp = mergeMcp([
    mcpSource === undefined ? undefined : readMcp(mcpSource.content),
    mcpFromPointer === undefined ? undefined : readMcp(mcpFromPointer.content),
    pointers.mcp,
  ])
  const readme = files.find((file) => /^readme\.md$/iu.test(file.path))?.content
  const hookPointers = pointers.hooks.flatMap((target) =>
    files.filter((file) => file.path === target || file.path.startsWith(`${target}/`)).map((file) => file.path),
  )

  const consumed = (file: string) =>
    file === ".claude-plugin/plugin.json" ||
    file === "plugin.json" ||
    file === ".mcp.json" ||
    file === "hooks/hooks.json" ||
    /^readme\.md$/iu.test(file) ||
    /^skills\/[^/]+\//u.test(file) ||
    /^commands?\//u.test(file) ||
    /^agents?\//u.test(file) ||
    pointers.commands.some((target) => file === target || file.startsWith(`${target}/`)) ||
    pointers.agents.some((target) => file === target || file.startsWith(`${target}/`)) ||
    pointers.skills.some((target) => file === target || file.startsWith(`${target}/`)) ||
    pointers.hooks.some((target) => file === target || file.startsWith(`${target}/`)) ||
    file === pointers.mcpFile

  return {
    meta,
    skills,
    commands,
    agents,
    hooks: [
      ...new Set([
        ...files.filter((file) => /^hooks?\//u.test(file.path)).map((file) => file.path),
        ...hookPointers,
      ]),
    ],
    ...(mcp === undefined ? {} : { mcp }),
    ...(readme === undefined ? {} : { readme }),
    other: files.filter((file) => !consumed(file.path)).map((file) => file.path),
  }
}

function readSkills(files: readonly File[], pointers: Pointers): Skill[] {
  const folders = new Set<string>()
  for (const file of files) {
    const match = file.path.match(/^(.*)\/SKILL\.md$/u)
    if (!match?.[1]) continue
    if (match[1].startsWith("skills/")) folders.add(match[1])
    else if (pointers.skills.some((target) => match[1] === target || match[1].startsWith(`${target}/`)))
      folders.add(match[1])
  }
  const folded: Skill[] = [...folders].toSorted().flatMap((folder) => {
    const main = files.find((file) => file.path === `${folder}/SKILL.md`)
    if (!main) return []
    const parsed = markdown(main.content)
    return [
      {
        id: folder.slice(folder.lastIndexOf("/") + 1),
        body: parsed.body,
        extra: files
          .filter((file) => file.path.startsWith(`${folder}/`) && file.path !== `${folder}/SKILL.md`)
          .map((file) => ({ path: file.path.slice(folder.length + 1), content: file.content })),
        ...(field(parsed.data, "name") === undefined ? {} : { name: field(parsed.data, "name")! }),
        ...(field(parsed.data, "description") === undefined
          ? {}
          : { description: field(parsed.data, "description")! }),
      },
    ]
  })
  const flat: Skill[] = pointers.skills
    .flatMap((target) =>
      target.endsWith(".md")
        ? files.filter((file) => file.path === target)
        : files.filter((file) => file.path.startsWith(`${target}/`) && /^[^/]+\.md$/u.test(file.path.slice(target.length + 1))),
    )
    .filter((file) => !file.path.endsWith("/SKILL.md"))
    .flatMap((file) => {
      const parsed = markdown(file.content)
      return [
        {
          id: file.path.slice(file.path.lastIndexOf("/") + 1).replace(/\.md$/u, ""),
          body: parsed.body,
          extra: [],
          ...(field(parsed.data, "name") === undefined ? {} : { name: field(parsed.data, "name")! }),
          ...(field(parsed.data, "description") === undefined
            ? {}
            : { description: field(parsed.data, "description")! }),
        },
      ]
    })
  const seen = new Set<string>()
  return [...folded, ...flat]
    .filter((skill) => {
      if (seen.has(skill.id)) return false
      seen.add(skill.id)
      return true
    })
    .toSorted((a, b) => (a.id < b.id ? -1 : 1))
}

function documents(
  files: readonly File[],
  pattern: RegExp,
  names: readonly [string, string],
  targets: readonly string[],
) {
  const discovered = files
    .filter((file) => pattern.test(file.path) && file.path.endsWith(".md"))
    .map((file) => ({
      file,
      id: idFromPath(file.path, file.path.startsWith(`${names[0]}/`) ? names[0] : names[1]),
    }))
  const pointed = targets.flatMap((target) =>
    target.endsWith(".md")
      ? files
          .filter((file) => file.path === target)
          .map((file) => ({ file, id: target.slice(target.lastIndexOf("/") + 1).replace(/\.md$/u, "") }))
      : files
          .filter((file) => file.path.startsWith(`${target}/`) && file.path.endsWith(".md"))
          .map((file) => ({ file, id: idFromPath(file.path, target) })),
  )
  const seen = new Set<string>()
  return [...discovered, ...pointed]
    .filter((item) => {
      if (seen.has(item.id)) return false
      seen.add(item.id)
      return true
    })
    .map((item): Command | Agent | undefined => {
      if (item.id === "" || item.id.startsWith("..")) return undefined
      const parsed = markdown(item.file.content)
      return {
        id: item.id,
        body: parsed.body,
        ...(field(parsed.data, "description") === undefined
          ? {}
          : { description: field(parsed.data, "description")! }),
      }
    })
    .toSorted((a, b) => (a === undefined || b === undefined ? 0 : a.id < b.id ? -1 : 1))
}

function mergeMcp(parts: readonly (Readonly<Record<string, unknown>> | undefined)[]) {
  const merged = Object.assign({}, ...parts.filter((part) => part !== undefined))
  return Object.keys(merged).length === 0 ? undefined : merged
}

function readPointers(content: string): Pointers {
  const parse = Schema.decodeUnknownOption(Schema.fromJsonString(Schema.Unknown))
  const json = parse(content)
  if (Option.isNone(json)) return noPointers
  const value = json.value
  if (typeof value !== "object" || value === null || Array.isArray(value)) return noPointers
  const data = value as Record<string, unknown>
  const mcpServers = data.mcpServers
  return {
    commands: pointerList(data.commands).map(pointer),
    agents: pointerList(data.agents).map(pointer),
    skills: pointerList(data.skills).map(pointer),
    hooks: pointerList(data.hooks).map(pointer),
    ...(typeof mcpServers === "string"
      ? { mcpFile: pointer(mcpServers) }
      : typeof mcpServers === "object" && mcpServers !== null && !Array.isArray(mcpServers)
        ? { mcp: mcpServers as Readonly<Record<string, unknown>> }
        : {}),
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
