export * as GuardrailRules from "./rules.js"

import path from "node:path"

/** Files the guardrail protects by default. Matched against the path as the tool received it. */
export const SECRET_PATTERNS: readonly string[] = [
  "**/.env",
  "**/.env.*",
  "**/*.pem",
  "**/*.key",
  "**/*.p12",
  "**/*.pfx",
  "**/*.jks",
  "**/id_rsa*",
  "**/id_ed25519*",
  "**/id_ecdsa*",
  "**/.ssh/**",
  "**/.aws/**",
  "**/.gnupg/**",
  "**/credentials",
  "**/credentials.json",
  "**/service-account*.json",
  "**/.npmrc",
  "**/.pypirc",
  "**/.netrc",
  "**/.git-credentials",
]

/** Anything ending like this is a secret even when it lives somewhere unexpected. */
export const SECRET_SUFFIXES: readonly string[] = [".pem", ".key", ".p12", ".pfx", ".jks"]

/** Commands that destroy work when they run by accident or on the wrong argument. */
export const DESTRUCTIVE_PATTERNS: readonly RegExp[] = [
  /\brm\s+(?:-[a-zA-Z]*[rR][a-zA-Z]*f|-[a-zA-Z]*f[a-zA-Z]*[rR])\b/u,
  /\brm\s+-[a-zA-Z]*r[a-zA-Z]*\s+(?:\/|~|\$HOME|\*)/u,
  /\bgit\s+reset\s+--hard\b/u,
  /\bgit\s+clean\s+-[a-zA-Z]*[fd]/u,
  /\bgit\s+push\b[^\n]*(?:--force|-f)\b/u,
  /\bgit\s+checkout\s+--\s+\./u,
  /\bdrop\s+(?:table|database|schema)\b/iu,
  /\btruncate\s+table\b/iu,
  /\bmkfs(?:\.\w+)?\b/u,
  /\bdd\b[^\n]*\bof=\/dev\//u,
  /\b(?:shutdown|reboot|halt|poweroff)\b/u,
  /\bchmod\s+(?:-R\s+)?777\s+\//u,
  /\bcurl\b[^\n]*\|\s*(?:sudo\s+)?(?:ba|z|k)?sh\b/u,
  /\bwget\b[^\n]*\|\s*(?:sudo\s+)?(?:ba|z|k)?sh\b/u,
  /\b:\(\)\s*\{\s*:\|:&\s*\};:/u,
]

/** Glob matching with `*`, `**` (including `**​/` matching zero directories) and `?`. */
export const matches = (pattern: string, value: string) => {
  const normalizedPattern = pattern.replaceAll("\\", "/")
  const normalizedValue = value.replaceAll("\\", "/")
  let source = ""
  for (let index = 0; index < normalizedPattern.length; index++) {
    const character = normalizedPattern[index]!
    if (character === "*" && normalizedPattern[index + 1] === "*") {
      if (normalizedPattern[index + 2] === "/") {
        source += "(?:.*/)?"
        index += 2
      } else {
        source += ".*"
        index += 1
      }
      continue
    }
    if (character === "*") {
      source += "[^/]*"
      continue
    }
    source += character === "?" ? "[^/]" : character.replace(/[.+^${}()|[\]\\]/gu, "\\$&")
  }
  return new RegExp(`^${source}$`, "u").test(normalizedValue) || new RegExp(`^${source}/`, "u").test(normalizedValue)
}

export const isSecretPath = (value: string, options: { patterns?: readonly string[]; allow?: readonly string[] } = {}) => {
  const normalized = value.replaceAll("\\", "/")
  const allowed = options.allow ?? []
  if (allowed.some((pattern) => matches(pattern, normalized))) return false
  const basename = normalized.split("/").at(-1) ?? normalized
  if (SECRET_SUFFIXES.some((suffix) => basename.toLowerCase().endsWith(suffix))) return true
  if (basename === ".env" || basename.startsWith(".env.")) return true
  return [...SECRET_PATTERNS, ...(options.patterns ?? [])].some((pattern) => matches(pattern, normalized))
}

export const isDestructiveCommand = (command: string, options: { extra?: readonly string[]; allow?: readonly string[] } = {}) => {
  if ((options.allow ?? []).some((pattern) => new RegExp(pattern, "u").test(command))) return false
  if (DESTRUCTIVE_PATTERNS.some((pattern) => pattern.test(command))) return true
  return (options.extra ?? []).some((pattern) => new RegExp(pattern, "iu").test(command))
}

/** The file a read, write, edit, patch or glob call touches, when the call names exactly one. */
export const targetPath = (tool: string, input: unknown) => {
  if (typeof input !== "object" || input === null) return undefined
  const record = input as Record<string, unknown>
  const keys: readonly string[] =
    tool === "patch" ? ["patchText", "path", "file"] : ["filePath", "file_path", "path", "file", "target", "directory"]
  for (const key of keys) {
    const value = record[key]
    if (typeof value === "string" && value.trim() !== "") return value
  }
  return undefined
}

export const absolute = (directory: string, value: string) =>
  path.isAbsolute(value) ? value : path.join(directory, value)
