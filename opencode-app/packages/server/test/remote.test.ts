import { describe, expect, test } from "bun:test"
import { ConfigRemote } from "@axcode/schema/config/remote"
import { authorize } from "@axcode/server/remote/allowlist"
import { split } from "@axcode/server/remote/format"
import { help, parse } from "@axcode/server/remote/router"

const telegram = new ConfigRemote.Telegram({ type: "telegram", token: "t", allow: ["42", "-100200"] })
const discord = new ConfigRemote.Discord({ type: "discord", token: "t", allow: [] })

describe("allowlist", () => {
  test("an empty list refuses everyone, and ids are compared exactly", () => {
    expect(authorize(discord, "123")).toBe(false)
    expect(authorize(telegram, "42")).toBe(true)
    expect(authorize(telegram, 42)).toBe(true)
    // A group id and a user id are different strings even when the digits match after a prefix.
    expect(authorize(telegram, "100200")).toBe(false)
    expect(authorize(telegram, "-100200")).toBe(true)
    expect(authorize(telegram, undefined)).toBe(false)
  })
})

describe("router", () => {
  test("only prefixed text is a command, and the prefix is honoured", () => {
    expect(parse({ text: "hello", prefix: "!" })).toBeUndefined()
    expect(parse({ text: "   ", prefix: "!" })).toBeUndefined()
    expect(parse({ text: "!status", prefix: "!" })).toEqual({ type: "status" })
    expect(parse({ text: "status", prefix: "!" })).toBeUndefined()
    expect(parse({ text: "!status", prefix: "?" })).toBeUndefined()
    expect(parse({ text: "?status", prefix: "?" })).toEqual({ type: "status" })
  })

  test("maps every documented verb to an action and nothing else", () => {
    expect(parse({ text: "!sessions", prefix: "!" })).toEqual({ type: "sessions" })
    expect(parse({ text: "!jobs", prefix: "!" })).toEqual({ type: "jobs" })
    expect(parse({ text: "!usage", prefix: "!" })).toEqual({ type: "usage" })
    expect(parse({ text: "!logs", prefix: "!" })).toEqual({ type: "logs" })
    expect(parse({ text: "!diff", prefix: "!" })).toEqual({ type: "diff" })
    expect(parse({ text: "!alerts", prefix: "!" })).toEqual({ type: "alerts" })
    expect(parse({ text: "!prompt fix the failing test", prefix: "!" })).toEqual({
      type: "prompt",
      text: "fix the failing test",
    })
    expect(parse({ text: "!wake", prefix: "!" })).toEqual({ type: "wake" })
    expect(parse({ text: "!wake ses_1", prefix: "!" })).toEqual({ type: "wake", sessionID: "ses_1" })
    expect(parse({ text: "!run repo", prefix: "!" })).toEqual({ type: "run", id: "repo" })
    expect(parse({ text: "!help", prefix: "!" })).toEqual({ type: "help" })
  })

  test("a command that needs an argument without one is unknown, not a guess", () => {
    expect(parse({ text: "!prompt", prefix: "!" })).toEqual({ type: "unknown", verb: "prompt" })
    expect(parse({ text: "!run", prefix: "!" })).toEqual({ type: "unknown", verb: "run" })
    expect(parse({ text: "!rm -rf", prefix: "!" })).toEqual({ type: "unknown", verb: "rm" })
    expect(parse({ text: "!shell ls", prefix: "!" })).toEqual({ type: "unknown", verb: "shell" })
  })

  test("help lists every command the parser accepts", () => {
    const lines = help("!").split("\n")
    expect(lines[0]).toContain("!<command>")
    for (const verb of ["status", "sessions", "jobs", "usage", "logs", "diff", "alerts", "prompt", "wake", "run", "help"])
      expect(help("!")).toContain(`!${verb}`)
    expect(lines).toHaveLength(12)
  })
})

describe("format", () => {
  test("splits on lines and never exceeds the limit", () => {
    const text = Array.from({ length: 30 }, (_, index) => `line ${index} ${"x".repeat(40)}`).join("\n")
    const chunks = split(text, 200)
    expect(chunks.length).toBeGreaterThan(1)
    for (const chunk of chunks) expect(chunk.length).toBeLessThanOrEqual(200)
    expect(chunks.join("\n")).toBe(text)
  })

  test("cuts a single line longer than the limit rather than dropping it", () => {
    const chunks = split("y".repeat(500), 200)
    expect(chunks).toHaveLength(3)
    expect(chunks.join("")).toHaveLength(500)
  })
})
