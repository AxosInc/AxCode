export * as HeartbeatCheck from "./check.js"

import type { Heartbeat } from "@axcode/schema/heartbeat"
import { execFile } from "node:child_process"
import { readFile, stat } from "node:fs/promises"
import { createHash } from "node:crypto"
import path from "node:path"
import { Effect } from "effect"

/** Only the tail of a log is read, so a huge file cannot turn one heartbeat run into a disk scan. */
const MAX_LOG_BYTES = 256 * 1024
const DEFAULT_LOG_LINES = 40
const DEFAULT_COMMAND_TIMEOUT = 20
const DEFAULT_SINCE = 60 * 60 * 1000
const MAX_SUMMARY = 400

export interface Evaluation {
  readonly results: readonly Heartbeat.CheckResult[]
  /** True when at least one check needs a person. */
  readonly attention: boolean
  /** One line naming what needs attention, safe to put in a Telegram message. */
  readonly summary: string
  /** Stable hash of the attention summary and details, used to suppress repeats. */
  readonly digest: string
}

const digest = (parts: readonly string[]) =>
  createHash("sha256").update(parts.join("\u0000")).digest("hex").slice(0, 16)

const clip = (text: string, limit = MAX_SUMMARY) =>
  text.length > limit ? `${text.slice(0, limit - 1)}\u2026` : text

const relative = (directory: string, target: string) => (path.isAbsolute(target) ? target : path.join(directory, target))

/** `90 seconds`, `5 minutes`, `2 hours` to milliseconds. Anything unreadable falls back to the default. */
export const durationMillis = (value: string | undefined, fallback: number) => {
  if (!value) return fallback
  const match = /^(\d+(?:\.\d+)?)\s*(ms|milliseconds?|s|seconds?|m|minutes?|h|hours?|d|days?)$/iu.exec(value.trim())
  if (!match) return fallback
  const amount = Number(match[1])
  if (!Number.isFinite(amount)) return fallback
  switch (match[2]!.toLowerCase()) {
    case "ms":
    case "millisecond":
    case "milliseconds":
      return amount
    case "s":
    case "second":
    case "seconds":
      return amount * 1000
    case "m":
    case "minute":
    case "minutes":
      return amount * 60_000
    case "h":
    case "hour":
    case "hours":
      return amount * 3_600_000
    default:
      return amount * 86_400_000
  }
}

const run = (command: string, args: readonly string[], cwd: string, timeoutSeconds: number) =>
  new Promise<{ code: number | null; stdout: string; stderr: string }>((resolve) => {
    execFile(
      command,
      [...args],
      { cwd, timeout: Math.max(1, timeoutSeconds) * 1000, windowsHide: true, maxBuffer: MAX_LOG_BYTES },
      (error, stdout, stderr) => {
        const code = error && typeof (error as { code?: unknown }).code === "number" ? (error as { code: number }).code : 0
        resolve({ code: error ? code : 0, stdout: String(stdout ?? ""), stderr: String(stderr ?? "") })
      },
    )
  })

const tail = (text: string, lines: number) => text.split(/\r?\n/u).slice(-Math.max(1, lines))

export const evaluateCheck = Effect.fnUntraced(function* (directory: string, check: Heartbeat.Check) {
  switch (check.type) {
    case "file-changed": {
      const target = relative(directory, check.path)
      const info = yield* Effect.promise(() => stat(target).catch(() => undefined))
      if (!info) {
        return {
          type: check.type,
          attention: false,
          summary: `${check.path} does not exist`,
        } satisfies Heartbeat.CheckResult
      }
      const window = durationMillis(check.since, DEFAULT_SINCE)
      const age = Date.now() - info.mtimeMs
      return {
        type: check.type,
        attention: age <= window,
        summary: age <= window ? `${check.path} changed ${describeAge(age)} ago` : `${check.path} is unchanged`,
        detail: target,
      } satisfies Heartbeat.CheckResult
    }
    case "git-status": {
      const cwd = check.directory ? relative(directory, check.directory) : directory
      const result = yield* Effect.promise(() => run("git", ["status", "--porcelain"], cwd, DEFAULT_COMMAND_TIMEOUT))
      if (result.code !== 0) {
        return {
          type: check.type,
          attention: false,
          summary: "git status is unavailable here",
          detail: clip(result.stderr.trim()),
        } satisfies Heartbeat.CheckResult
      }
      const changed = result.stdout.split(/\r?\n/u).filter((line) => line.trim() !== "")
      const attention = check.cleanOnly === false ? changed.length === 0 : changed.length > 0
      return {
        type: check.type,
        attention,
        summary: attention
          ? `${changed.length} change${changed.length === 1 ? "" : "s"} in ${cwd}`
          : `working tree is clean in ${cwd}`,
        detail: changed.length > 0 ? clip(changed.slice(0, 20).join("\n")) : undefined,
      } satisfies Heartbeat.CheckResult
    }
    case "log-tail": {
      const target = relative(directory, check.path)
      const text = yield* Effect.promise(async () => {
        const body = await readFile(target, "utf8").catch(() => undefined)
        return body === undefined ? undefined : body.slice(-MAX_LOG_BYTES)
      })
      if (text === undefined) {
        return {
          type: check.type,
          attention: false,
          summary: `${check.path} has no readable log yet`,
        } satisfies Heartbeat.CheckResult
      }
      const lines = tail(text, check.lines ?? DEFAULT_LOG_LINES)
      if (!check.pattern) {
        return {
          type: check.type,
          attention: false,
          summary: `${check.path} tailed ${lines.length} line${lines.length === 1 ? "" : "s"}`,
          detail: clip(lines.join("\n")),
        } satisfies Heartbeat.CheckResult
      }
      const matcher = new RegExp(check.pattern, "iu")
      const matches = lines.filter((line) => matcher.test(line))
      return {
        type: check.type,
        attention: matches.length > 0,
        summary:
          matches.length > 0
            ? `${matches.length} matching line${matches.length === 1 ? "" : "s"} in ${check.path}`
            : `no matching line in ${check.path}`,
        detail: matches.length > 0 ? clip(matches.slice(-10).join("\n")) : undefined,
      } satisfies Heartbeat.CheckResult
    }
    case "command-exit": {
      const result = yield* Effect.promise(() =>
        run(check.command, check.args ?? [], directory, check.timeout ?? DEFAULT_COMMAND_TIMEOUT),
      )
      const expected = check.expect
      const attention = expected === undefined ? result.code !== 0 : result.code === expected
      return {
        type: check.type,
        attention,
        summary: attention
          ? `${check.command} exited ${result.code ?? "without a code"}`
          : `${check.command} is quiet`,
        detail: clip([result.stdout, result.stderr].filter(Boolean).join("\n").trim()),
      } satisfies Heartbeat.CheckResult
    }
    default:
      return { type: "unknown", attention: false, summary: "unknown check" } satisfies Heartbeat.CheckResult
  }
})

/** Runs every check for one target and folds them into one decision. */
export const evaluate = Effect.fnUntraced(function* (directory: string, checks: readonly Heartbeat.Check[] | undefined) {
  if (!checks || checks.length === 0)
    return { results: [], attention: false, summary: "no checks configured", digest: digest(["none"]) } satisfies Evaluation
  const results: Heartbeat.CheckResult[] = []
  for (const check of checks) results.push(yield* evaluateCheck(directory, check))
  const attention = results.some((result) => result.attention)
  const summary = attention
    ? clip(results.filter((result) => result.attention).map((result) => result.summary).join("; "))
    : "nothing needs attention"
  return {
    results,
    attention,
    summary,
    digest: digest([
      ...results.filter((result) => result.attention).map((result) => `${result.type}:${result.summary}`),
    ]),
  } satisfies Evaluation
})

export const describeAge = (ms: number) => {
  if (ms < 60_000) return `${Math.max(1, Math.round(ms / 1000))}s`
  if (ms < 3_600_000) return `${Math.round(ms / 60_000)}m`
  if (ms < 86_400_000) return `${Math.round(ms / 3_600_000)}h`
  return `${Math.round(ms / 86_400_000)}d`
}
