import { describe, expect, test } from "bun:test"
import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import {
  buildDeltaPrompt,
  buildInitialPrompt,
  deltaMessages,
  normalizeUsage,
  parseReply,
  streamChunks,
  type ChatMessage,
} from "../../../src/plugin/provider/sumus/relay"
import { SumusPool, type ProvisionedAccount } from "../../../src/plugin/provider/sumus/pool"

describe("sumus relay", () => {
  test("parses plain and fenced envelopes", () => {
    expect(parseReply('{"content":"hello","tool_calls":[]}')).toEqual({ content: "hello", toolCalls: [] })
    const fenced = parseReply('```json\n{"content":"","tool_calls":[{"name":"read","arguments":{"path":"a.txt"}}]}\n```')
    expect(fenced.content).toBe("")
    expect(fenced.toolCalls).toHaveLength(1)
    expect(fenced.toolCalls[0]!.name).toBe("read")
    expect(JSON.parse(fenced.toolCalls[0]!.arguments)).toEqual({ path: "a.txt" })
  })

  test("falls back to raw text when the reply is not an envelope", () => {
    expect(parseReply("plain answer")).toEqual({ content: "plain answer", toolCalls: [] })
  })

  test("incremental delta skips the stored assistant reply", () => {
    const messages: ChatMessage[] = [
      { role: "system", content: "sys" },
      { role: "user", content: "u1" },
      { role: "assistant", content: "", tool_calls: [{ id: "c1", function: { name: "read", arguments: "{}" } }] },
      { role: "tool", tool_call_id: "c1", content: "result" },
    ]
    const delta = deltaMessages(messages, 2)
    expect(delta?.map((item) => item.role)).toEqual(["tool"])
    expect(deltaMessages(messages, 9)).toBeUndefined()
  })

  test("first prompt carries rules, system, tools and transcript; delta carries only new entries", () => {
    const messages: ChatMessage[] = [
      { role: "system", content: "be helpful" },
      { role: "user", content: "read a.txt" },
    ]
    const tools = [{ function: { name: "read", description: "read a file", parameters: { type: "object" } } }]
    const initial = buildInitialPrompt({ messages, tools })
    expect(initial).toContain("raw LLM backend")
    expect(initial).toContain("be helpful")
    expect(initial).toContain("read: read a file")
    expect(initial).toContain("user: read a.txt")
    const delta = buildDeltaPrompt({ messages: [{ role: "tool", tool_call_id: "c1", content: "ok" }], tools })
    expect(delta).toContain("[tool result id=c1]")
    expect(delta).not.toContain("be helpful")
  })

  test("stream chunks emit tool calls and terminal usage", () => {
    const frames = streamChunks({
      id: "id",
      model: "sumus/model",
      reply: parseReply('{"content":"","tool_calls":[{"name":"read","arguments":{"path":"a.txt"}}]}'),
      usage: { input: 10, output: 5, cacheRead: 100, cacheWrite: 20 },
    })
    const payloads = frames.filter((frame) => !frame.includes("[DONE]")).map((frame) => JSON.parse(frame.slice(6)) as any)
    expect(payloads.some((item) => item.choices?.[0]?.delta?.tool_calls?.[0]?.function?.name === "read")).toBe(true)
    expect(payloads.some((item) => item.choices?.[0]?.finish_reason === "tool_calls")).toBe(true)
    expect(frames.at(-1)).toContain("[DONE]")
    expect(normalizeUsage({ input: 10, output: 5, cacheRead: 100, cacheWrite: 20 })).toEqual({
      prompt_tokens: 130,
      completion_tokens: 5,
      total_tokens: 135,
      prompt_tokens_details: { cached_tokens: 100, cache_write_tokens: 20 },
    })
  })
})

describe("sumus pool", () => {
  const account = (email: string): ProvisionedAccount => ({
    email,
    apiKey: "sk_" + email,
    workspaceId: "ws-" + email,
    agentId: "agent-" + email,
    cookie: "cookie=" + email,
    model: "anthropic/claude-opus-5.6",
  })

  test("assigns a distinct account per session and rotates when depleted", async () => {
    const dir = mkdtempSync(join(tmpdir(), "sumus-pool-"))
    try {
      let created = 0
      const pool = new SumusPool({
        path: join(dir, "pool.json"),
        provisioner: async () => account("user" + ++created + "@axdiscord.com"),
      })
      const first = await pool.acquire({ sessionKey: "ses_main", model: "anthropic/claude-opus-5.6" })
      const second = await pool.acquire({ sessionKey: "ses_child", model: "anthropic/claude-opus-5.6" })
      expect(first.account.id).not.toBe(second.account.id)
      expect(created).toBe(2)
      const again = await pool.acquire({ sessionKey: "ses_main", model: "anthropic/claude-opus-5.6" })
      expect(again.account.id).toBe(first.account.id)
      expect(again.reinject).toBe(false)
      pool.markDepleted(first.account.id)
      const rotated = await pool.acquire({ sessionKey: "ses_main", model: "anthropic/claude-opus-5.6" })
      expect(rotated.account.id).not.toBe(first.account.id)
      expect(rotated.reinject).toBe(true)
      expect(created).toBe(3)
      const reloaded = new SumusPool({ path: join(dir, "pool.json") })
      expect(reloaded.accounts()).toHaveLength(3)
      expect(reloaded.accounts().find((item) => item.id === first.account.id)?.depleted).toBe(true)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  test("auxiliary calls reuse healthy accounts without provisioning", async () => {
    const dir = mkdtempSync(join(tmpdir(), "sumus-pool-"))
    try {
      let created = 0
      const pool = new SumusPool({
        path: join(dir, "pool.json"),
        provisioner: async () => account("user" + ++created + "@axdiscord.com"),
      })
      pool.addManual(account("manual@sumus"))
      const first = await pool.acquire({ model: "anthropic/claude-opus-5.6", auxiliary: true })
      const second = await pool.acquire({ model: "anthropic/claude-opus-5.6", auxiliary: true })
      expect(first.account.id).toBe(second.account.id)
      expect(created).toBe(0)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})
