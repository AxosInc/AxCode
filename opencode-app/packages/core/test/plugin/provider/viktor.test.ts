import { describe, expect, test } from "bun:test"
import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import {
  buildDeltaPrompt,
  buildInitialPrompt,
  deltaMessages,
  parseReply,
  type ChatMessage,
} from "../../../src/plugin/provider/sumus/relay"
import { ViktorPool, type ProvisionedAccount } from "../../../src/plugin/provider/viktor/pool"

describe("viktor pool", () => {
  const account = (email: string): ProvisionedAccount => ({
    email,
    token: "jwt_" + email,
    userId: "user-" + email,
  })

  test("assigns a distinct account per session, rotates on depletion and reloads", async () => {
    const dir = mkdtempSync(join(tmpdir(), "viktor-pool-"))
    try {
      let created = 0
      const pool = new ViktorPool({
        path: join(dir, "pool.json"),
        provisioner: async () => account("user" + ++created + "@axtracker.cc"),
      })
      const first = await pool.acquire({ sessionKey: "ses_main", model: "smart" })
      const second = await pool.acquire({ sessionKey: "ses_child", model: "smart" })
      expect(first.account.id).not.toBe(second.account.id)
      expect(created).toBe(2)
      pool.noteThread("ses_main", { threadId: "t1", sent: 2, model: "smart" })
      const again = await pool.acquire({ sessionKey: "ses_main", model: "smart" })
      expect(again.account.id).toBe(first.account.id)
      expect(again.session?.threadId).toBe("t1")
      expect(again.reinject).toBe(false)
      pool.markDepleted(first.account.id)
      const rotated = await pool.acquire({ sessionKey: "ses_main", model: "smart" })
      expect(rotated.account.id).not.toBe(first.account.id)
      expect(rotated.reinject).toBe(true)
      expect(created).toBe(3)
      const reloaded = new ViktorPool({ path: join(dir, "pool.json") })
      expect(reloaded.accounts()).toHaveLength(3)
      expect(reloaded.accounts().find((item) => item.id === first.account.id)?.depleted).toBe(true)
      expect(reloaded.snapshot().sessions.ses_main?.accountId).toBe(rotated.account.id)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  test("auxiliary calls reuse a healthy account without provisioning", async () => {
    const dir = mkdtempSync(join(tmpdir(), "viktor-pool-"))
    try {
      let created = 0
      const pool = new ViktorPool({
        path: join(dir, "pool.json"),
        provisioner: async () => account("user" + ++created + "@axtracker.cc"),
      })
      pool.addManual(account("manual@viktor"))
      const first = await pool.acquire({ model: "cheap", auxiliary: true })
      const second = await pool.acquire({ model: "cheap", auxiliary: true })
      expect(first.account.id).toBe(second.account.id)
      expect(first.session).toBeUndefined()
      expect(created).toBe(0)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  test("warm starts one background account when none is healthy", async () => {
    const dir = mkdtempSync(join(tmpdir(), "viktor-pool-"))
    try {
      let created = 0
      const pool = new ViktorPool({
        path: join(dir, "pool.json"),
        provisioner: async () => account("user" + ++created + "@axtracker.cc"),
      })
      pool.warm()
      pool.warm()
      const lease = await pool.acquire({ model: "cheap", auxiliary: true })
      expect(lease.account.email).toBe("user1@axtracker.cc")
      expect(created).toBe(1)
      pool.warm()
      expect(created).toBe(1)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })

  test("manual account add updates in place and remove clears manual entries", () => {
    const dir = mkdtempSync(join(tmpdir(), "viktor-pool-"))
    try {
      const pool = new ViktorPool({ path: join(dir, "pool.json") })
      const added = pool.addManual(account("manual@viktor"))
      const updated = pool.addManual({ ...account("manual@viktor"), userId: "resolved" })
      expect(updated.id).toBe(added.id)
      expect(updated.userId).toBe("resolved")
      expect(pool.accounts()).toHaveLength(1)
      pool.removeManual()
      expect(pool.accounts()).toHaveLength(0)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})

describe("viktor turn relay", () => {
  test("first prompt carries tool schema, follow-up delta skips stored assistant reply", () => {
    const messages: ChatMessage[] = [
      { role: "system", content: "be helpful" },
      { role: "user", content: "read a.txt" },
    ]
    const tools = [{ function: { name: "read", description: "read a file", parameters: { type: "object" } } }]
    const initial = buildInitialPrompt({ messages, tools })
    expect(initial).toContain("raw LLM backend")
    expect(initial).toContain("read: read a file")
    expect(initial).toContain("user: read a.txt")
    const history: ChatMessage[] = [
      ...messages,
      { role: "assistant", content: "", tool_calls: [{ id: "c1", function: { name: "read", arguments: "{}" } }] },
      { role: "tool", tool_call_id: "c1", content: "ok" },
    ]
    const delta = deltaMessages(history, 2)
    expect(delta?.map((item) => item.role)).toEqual(["tool"])
    expect(deltaMessages(history, 9)).toBeUndefined()
    const deltaPrompt = buildDeltaPrompt({ messages: delta!, tools })
    expect(deltaPrompt).toContain("[tool result id=c1]")
    expect(deltaPrompt).not.toContain("be helpful")
  })

  test("parses Viktor assistant markdown fallback", () => {
    expect(parseReply("MANGO-77")).toEqual({ content: "MANGO-77", toolCalls: [] })
  })
})
