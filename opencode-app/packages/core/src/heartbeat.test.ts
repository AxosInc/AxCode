import { afterEach, describe, expect, test } from "bun:test"
import { mkdtemp, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { Effect } from "effect"
import { Heartbeat } from "./heartbeat.js"
import { HeartbeatCheck } from "./heartbeat/check.js"

const run = <A, E>(effect: Effect.Effect<A, E>) => Effect.runPromise(effect)

const directories: string[] = []
const tempDir = async () => {
  const dir = await mkdtemp(path.join(tmpdir(), "axcode-heartbeat-"))
  directories.push(dir)
  return dir
}

afterEach(async () => {
  await Promise.all(directories.splice(0).map((dir) => rm(dir, { recursive: true, force: true })))
})

describe("HeartbeatCheck.evaluate", () => {
  test("nothing configured and nothing there both stay quiet", async () => {
    const dir = await tempDir()
    const evaluation = await run(HeartbeatCheck.evaluate(dir, [{ type: "log-tail", path: "missing.log" }]))
    expect(evaluation.attention).toBe(false)
    expect(evaluation.summary).toBe("nothing needs attention")
  })

  test("a matching log line is attention, with a stable digest", async () => {
    const dir = await tempDir()
    await writeFile(path.join(dir, "app.log"), "ok\nERROR: disk full\n", "utf8")
    const check = { type: "log-tail" as const, path: "app.log", pattern: "ERROR" }
    const first = await run(HeartbeatCheck.evaluate(dir, [check]))
    const second = await run(HeartbeatCheck.evaluate(dir, [check]))
    expect(first.attention).toBe(true)
    expect(first.summary).toContain("1 matching line")
    expect(first.digest).toBe(second.digest)
  })

  test("a command check flips on its exit code", async () => {
    const dir = await tempDir()
    const attention = await run(
      HeartbeatCheck.evaluate(dir, [{ type: "command-exit", command: "node", args: ["-e", "process.exit(1)"] }]),
    )
    const quiet = await run(
      HeartbeatCheck.evaluate(dir, [{ type: "command-exit", command: "node", args: ["-e", "process.exit(0)"] }]),
    )
    expect(attention.attention).toBe(true)
    expect(quiet.attention).toBe(false)
  })

  test("file-changed looks at the mtime window", async () => {
    const dir = await tempDir()
    await writeFile(path.join(dir, "touched.txt"), "x", "utf8")
    const recent = await run(HeartbeatCheck.evaluate(dir, [{ type: "file-changed", path: "touched.txt" }]))
    const stale = await run(
      HeartbeatCheck.evaluate(dir, [{ type: "file-changed", path: "touched.txt", since: "0 seconds" }]),
    )
    expect(recent.attention).toBe(true)
    expect(stale.attention).toBe(false)
  })
})

describe("Heartbeat.quiet", () => {
  const target = (from: string, to: string) => ({ id: "repo", quiet: [{ from, to }] }) as never

  test("a window that does not span midnight", () => {
    const midday = Date.UTC(2026, 11, 7, 12, 0)
    expect(Heartbeat.quiet(target("09:00", "17:00"), midday)).toBe(true)
    expect(Heartbeat.quiet(target("13:00", "17:00"), midday)).toBe(false)
  })

  test("a window that wraps past midnight", () => {
    const late = Date.UTC(2026, 11, 7, 23, 30)
    const early = Date.UTC(2026, 11, 7, 3, 0)
    const midday = Date.UTC(2026, 11, 7, 12, 0)
    expect(Heartbeat.quiet(target("22:00", "08:00"), late)).toBe(true)
    expect(Heartbeat.quiet(target("22:00", "08:00"), early)).toBe(true)
    expect(Heartbeat.quiet(target("22:00", "08:00"), midday)).toBe(false)
  })
})
