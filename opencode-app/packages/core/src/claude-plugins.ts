export * as ClaudePlugins from "./claude-plugins.js"

import { Effect } from "effect"
import path from "path"
import type { FSUtil } from "@axcode/util/fs-util"

export interface Installed {
  readonly name: string
  readonly source: string
  readonly scope: "user" | "project"
  readonly directory: string
  readonly version?: string
}

export interface Roots {
  readonly commands: readonly string[]
  readonly agents: readonly string[]
  readonly skills: readonly string[]
}

const record = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value)

const normalize = (value: string) => {
  const resolved = path.resolve(value).replaceAll("\\", "/").replace(/\/+$/u, "")
  return process.platform === "win32" ? resolved.toLowerCase() : resolved
}

const sameProject = (left: string | undefined, right: string) =>
  left === undefined || normalize(left) === normalize(right)

const text = (value: unknown) => (typeof value === "string" && value.trim() !== "" ? value : undefined)

export function parse(input: unknown, project: string): Installed[] {
  if (!record(input)) return []
  const raw = record(input.plugins) ? input.plugins : input
  const result: Installed[] = []
  const seen = new Set<string>()

  for (const [key, value] of Object.entries(raw)) {
    if (!record(value) && !Array.isArray(value)) continue
    const at = key.lastIndexOf("@")
    const name = at > 0 ? key.slice(0, at) : key
    const source = at > 0 ? key.slice(at + 1) : "claude"
    const entries = Array.isArray(value) ? value : [value]

    for (const entry of entries) {
      if (!record(entry)) continue
      const directory = text(entry.installPath) ?? text(entry.path)
      if (directory === undefined) continue
      const scope = entry.scope === "project" || entry.scope === "local" ? "project" : "user"
      if (scope === "project" && !sameProject(text(entry.projectPath), project)) continue
      const identity = normalize(directory)
      if (seen.has(identity)) continue
      seen.add(identity)
      result.push({
        name,
        source,
        scope,
        directory: path.resolve(directory),
        ...(text(entry.version) === undefined ? {} : { version: text(entry.version) }),
      })
    }
  }

  return result.toSorted((left, right) => left.name.localeCompare(right.name))
}

export const load = Effect.fn("ClaudePlugins.load")(function* (
  fs: FSUtil.Interface,
  home: string,
  project: string,
) {
  const file = path.join(home, ".claude", "plugins", "installed_plugins.json")
  const content = yield* fs.readFileStringSafe(file).pipe(Effect.orElseSucceed(() => undefined))
  if (content === undefined) return [] as Installed[]

  let input: unknown
  try {
    input = JSON.parse(content)
  } catch {
    return [] as Installed[]
  }

  const plugins = parse(input, project)
  const existing: Installed[] = []
  for (const plugin of plugins) {
    const present = yield* fs.isDir(plugin.directory).pipe(Effect.orElseSucceed(() => false))
    if (present) existing.push(plugin)
  }
  return existing
})

export function roots(plugin: Installed): Roots {
  return {
    commands: [plugin.directory, path.join(plugin.directory, ".claude")],
    agents: [plugin.directory, path.join(plugin.directory, ".claude")],
    skills: [path.join(plugin.directory, "skills"), path.join(plugin.directory, ".claude", "skills")],
  }
}
