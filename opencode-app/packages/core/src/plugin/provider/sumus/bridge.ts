import { createServer, type IncomingMessage, type ServerResponse } from "node:http"
import { DEFAULT_MODEL, SUMUS_MODELS } from "./catalog.js"
import type { ChatMessage, ChatTool, ParsedReply, Usage } from "./relay.js"
import {
  buildDeltaPrompt,
  buildInitialPrompt,
  completionId,
  completionResponse,
  deltaMessages,
  parseReply,
  streamChunks,
  toolsFingerprint,
} from "./relay.js"
import type { SumusAccount, SumusPool } from "./pool.js"

const OPEN_BASE = "https://sumus.ai/api/open/v1"
const APP_BASE = "https://sumus.ai/api/app"
const USER_AGENT =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/157.0.0.0 Safari/537.36"
const MAX_BODY = 32 * 1024 * 1024
const MAX_ROTATIONS = 3

type ChatRequest = {
  model?: string
  messages?: ChatMessage[]
  tools?: ChatTool[]
  stream?: boolean
  user?: string
}

export type BridgeLogger = (message: string, detail?: Record<string, unknown>) => void

export function createSumusBridge(pool: SumusPool, log: BridgeLogger = () => {}) {
  const locks = new Map<string, Promise<void>>()
  const toolsState = new Map<string, string>()

  const server = createServer((request, response) => {
    handle(request, response).catch((error) => {
      log("bridge request failed", { error: error instanceof Error ? error.message : String(error) })
      if (!response.headersSent) {
        response.writeHead(500, { "content-type": "application/json" })
        response.end(JSON.stringify({ error: { message: error instanceof Error ? error.message : String(error), type: "server_error" } }))
      } else response.end()
    })
  })

  async function handle(request: IncomingMessage, response: ServerResponse) {
    const url = new URL(request.url ?? "/", "http://127.0.0.1")
    if (request.method === "GET" && url.pathname === "/v1/models") {
      return json(response, 200, {
        object: "list",
        data: SUMUS_MODELS.map((model) => ({
          id: model.id,
          object: "model",
          created: 0,
          owned_by: "sumus",
        })),
      })
    }
    if (request.method !== "POST" || url.pathname !== "/v1/chat/completions") {
      return json(response, 404, { error: { message: "Not found", type: "invalid_request_error" } })
    }
    const body = await readJson<ChatRequest>(request)
    if (!Array.isArray(body.messages) || body.messages.length === 0) {
      return json(response, 400, { error: { message: "messages is required", type: "invalid_request_error" } })
    }
    const model = typeof body.model === "string" && body.model ? body.model : DEFAULT_MODEL
    const sessionHeader = headerValue(request, "x-opencode-session-id")
    const sessionKey = sessionHeader || undefined
    const auxiliary = !sessionKey

    if (auxiliary) {
      await run({
        body,
        model,
        sessionKey: undefined,
        auxiliary: true,
        response,
      })
      return
    }

    await withLock(locks, sessionKey!, async () => {
      await run({
        body,
        model,
        sessionKey,
        auxiliary: false,
        response,
      })
    })
  }

  async function run(input: {
    body: ChatRequest
    model: string
    sessionKey?: string
    auxiliary: boolean
    response: ServerResponse
  }) {
    const messages = input.body.messages ?? []
    const tools = input.body.tools
    let lastError: unknown
    for (let attempt = 0; attempt <= MAX_ROTATIONS; attempt++) {
      const lease = await pool.acquire({
        sessionKey: input.sessionKey,
        model: input.model,
        auxiliary: input.auxiliary,
      })
      const account = lease.account
      try {
        await ensureAgent(pool, account, input.model)
        const result = await relayTurn({
          pool,
          account,
          sessionKey: input.sessionKey,
          auxiliary: input.auxiliary,
          messages,
          tools,
          model: input.model,
          existing: lease.session && !lease.reinject ? lease.session : undefined,
          toolsState,
        })
        if (input.sessionKey) {
          pool.noteThread(input.sessionKey, {
            threadId: result.threadId,
            sent: result.sent,
            model: input.model,
          })
          toolsState.set(input.sessionKey, toolsFingerprint(tools))
        }
        return respond(input.response, input.model, input.body.stream === true, result.reply, result.usage, result.id)
      } catch (error) {
        lastError = error
        if (isExhausted(error)) {
          log("account exhausted, rotating", { account: account.id, email: account.email })
          pool.markDepleted(account.id)
          if (input.sessionKey) toolsState.delete(input.sessionKey)
          continue
        }
        if (isAuthError(error)) {
          log("account unauthorized, rotating", { account: account.id, email: account.email })
          pool.markDepleted(account.id)
          if (input.sessionKey) toolsState.delete(input.sessionKey)
          continue
        }
        break
      }
    }
    const message = lastError instanceof Error ? lastError.message : String(lastError ?? "Sumus request failed")
    const status = isExhausted(lastError) ? 402 : 502
    json(input.response, status, { error: { message, type: "provider_error" } })
  }

  return server
}

async function relayTurn(input: {
  pool: SumusPool
  account: SumusAccount
  sessionKey?: string
  auxiliary: boolean
  messages: ChatMessage[]
  tools?: ChatTool[]
  model: string
  existing?: { accountId: string; threadId?: string; sent: number; model?: string }
  toolsState: Map<string, string>
}) {
  const account = input.account
  let threadId = input.existing?.threadId
  let sent = input.existing?.sent ?? 0
  let initial = !threadId
  let prompt = ""

  if (!initial && input.sessionKey && input.existing) {
    const delta = deltaMessages(input.messages, sent)
    if (delta === undefined) {
      initial = true
      threadId = undefined
      sent = 0
    } else {
      const hash = toolsFingerprint(input.tools)
      const changed = input.toolsState.get(input.sessionKey) !== hash
      prompt = buildDeltaPrompt({ messages: delta, tools: input.tools, toolsChanged: changed })
    }
  }
  if (initial) {
    if (!threadId) {
      const thread = await openApi<{ thread: { id: string } }>(account, "/threads", {
        method: "POST",
        body: { agent_id: await agentIdOf(input.pool, account), title: "axcode " + (input.sessionKey?.slice(0, 12) ?? "aux") },
      })
      threadId = thread.thread.id
    }
    prompt = buildInitialPrompt({ messages: input.messages, tools: input.tools })
  }

  const raw = await sendAndCollect(account, threadId!, prompt)
  const reply = parseReply(raw.text)
  if (raw.error) throw new SumusError(raw.error, raw.status ?? 502)
  const nonSystem = input.messages.filter((message) => message.role !== "system" && message.role !== "developer").length
  return {
    threadId: threadId!,
    sent: nonSystem + 1,
    reply,
    usage: raw.usage,
    id: completionId(),
  }
}

type Collected = { text: string; usage: Usage; error?: string; status?: number }

async function sendAndCollect(account: SumusAccount, threadId: string, prompt: string): Promise<Collected> {
  const response = await fetch(OPEN_BASE + "/threads/" + encodeURIComponent(threadId) + "/messages", {
    method: "POST",
    headers: openHeaders(account),
    body: JSON.stringify({ content: prompt, stream: true }),
  })
  if (response.status === 429) {
    const retry = Number(response.headers.get("retry-after") ?? "2")
    await sleep(Math.min(Math.max(retry, 1), 10) * 1000)
  }
  if (response.status === 202) {
    const payload = (await response.json()) as { turn_id?: string }
    if (!payload?.turn_id) throw new SumusError("queued", 409)
    return collectEvents(account, threadId)
  }
  if (!response.ok) {
    const text = await response.text()
    return { text: "", usage: emptyUsage(), error: extractError(text, response.status), status: response.status }
  }
  const contentType = response.headers.get("content-type") ?? ""
  if (contentType.includes("text/event-stream") || contentType.includes("text/plain")) {
    const text = await response.text()
    return parseEvents(text)
  }
  const payload = (await response.json()) as Record<string, unknown>
  if (typeof payload.content === "string") {
    return { text: payload.content, usage: emptyUsage() } satisfies Collected
  }
  return { text: JSON.stringify(payload), usage: emptyUsage() }
}

async function collectEvents(account: SumusAccount, threadId: string): Promise<Collected> {
  const response = await fetch(
    OPEN_BASE + "/threads/" + encodeURIComponent(threadId) + "/events?since=0",
    { headers: openHeaders(account) },
  )
  if (!response.ok) {
    return { text: "", usage: emptyUsage(), error: extractError(await response.text(), response.status), status: response.status }
  }
  return parseEvents(await response.text())
}

function parseEvents(text: string) {
  const usage = emptyUsage()
  const messages: string[] = []
  let error: string | undefined
  let status = 502
  for (const line of text.split("\n")) {
    const trimmed = line.trim()
    if (!trimmed.startsWith("data:")) continue
    const data = trimmed.slice(5).trim()
    if (!data || data === "[DONE]") continue
    let event: Record<string, unknown>
    try {
      event = JSON.parse(data) as Record<string, unknown>
    } catch {
      continue
    }
    const type = typeof event.type === "string" ? event.type : ""
    if (type === "usage") {
      usage.input += numberOr(event.input, 0)
      usage.output += numberOr(event.output, 0)
      usage.cacheRead += numberOr(event.cacheRead, 0)
      usage.cacheWrite += numberOr(event.cacheWrite, 0)
    } else if (type === "message") {
      if (typeof event.content === "string" && event.content.length > 0) messages.push(event.content)
    } else if (type === "error") {
      error = typeof event.message === "string" ? event.message : JSON.stringify(event)
      status = 402
    }
  }
  return { text: messages.join("\n"), usage, error, status }
}

async function ensureAgent(pool: SumusPool, account: SumusAccount, model: string) {
  if (!account.agentId) {
    const listing = await openApi<{ agents: Array<{ id: string; callsign?: string }> }>(account, "/agents")
    const agent = listing.agents.find((item) => item.callsign === "AxCode") ?? listing.agents[0]
    if (!agent) throw new SumusError("No agent on Sumus account", 502)
    account.agentId = agent.id
    pool.updateAccount(account.id, { agentId: agent.id })
  }
  if (account.cookie && account.workspaceId && account.agentId && account.model !== model) {
    const response = await fetch(APP_BASE + "/agents/" + encodeURIComponent(account.agentId), {
      method: "PATCH",
      headers: appHeaders(account),
      body: JSON.stringify({ model }),
    })
    if (response.ok) {
      account.model = model
      pool.updateAccount(account.id, { model })
    }
  }
}

async function agentIdOf(pool: SumusPool, account: SumusAccount) {
  if (!account.agentId) await ensureAgent(pool, account, account.model ?? DEFAULT_MODEL)
  return account.agentId!
}

function openHeaders(account: SumusAccount) {
  return {
    authorization: "Bearer " + account.apiKey,
    "content-type": "application/json",
    accept: "application/json",
    "user-agent": USER_AGENT,
  }
}

function appHeaders(account: SumusAccount) {
  return {
    cookie: account.cookie ?? "",
    "X-Workspace-Id": account.workspaceId ?? "",
    "content-type": "application/json",
    accept: "application/json",
    "user-agent": USER_AGENT,
  }
}

async function openApi<T>(account: SumusAccount, path: string, options: { method?: string; body?: unknown } = {}): Promise<T> {
  const response = await fetch(OPEN_BASE + path, {
    method: options.method ?? "GET",
    headers: openHeaders(account),
    body: options.body === undefined ? undefined : JSON.stringify(options.body),
  })
  const text = await response.text()
  if (!response.ok) throw new SumusError(extractError(text, response.status), response.status)
  return JSON.parse(text) as T
}

function extractError(text: string, status: number) {
  try {
    const parsed = JSON.parse(text) as { error?: { message?: string; type?: string } | string; message?: string }
    if (typeof parsed.error === "string") return parsed.error
    if (parsed.error?.message) return parsed.error.message
    if (typeof parsed.message === "string") return parsed.message
  } catch {
    // non-JSON body
  }
  return "Sumus HTTP " + status + (text ? ": " + text.slice(0, 300) : "")
}

export class SumusError extends Error {
  constructor(
    message: string,
    readonly status: number,
  ) {
    super(message)
  }
}

function isExhausted(error: unknown) {
  if (error instanceof SumusError && error.status === 402) return true
  const message = error instanceof Error ? error.message : String(error ?? "")
  return /402|payment_required|insufficient.*(credit|balance)|credits? (exhausted|depleted)|out of credits|balance/i.test(message)
}

function isAuthError(error: unknown) {
  if (error instanceof SumusError && error.status === 401) return true
  const message = error instanceof Error ? error.message : String(error ?? "")
  return /\b401\b|unauthorized|invalid.*api.?key|key.*revoked/i.test(message)
}

function emptyUsage(): Usage {
  return { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 }
}

function numberOr(value: unknown, fallback: number) {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback
}

function sleep(ms: number) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

function respond(
  response: ServerResponse,
  model: string,
  stream: boolean,
  reply: ParsedReply,
  usage: Usage,
  id: string,
) {
  if (!stream) {
    return json(response, 200, completionResponse({ id, model, reply, usage }))
  }
  response.writeHead(200, {
    "content-type": "text/event-stream; charset=utf-8",
    "cache-control": "no-cache",
    connection: "keep-alive",
  })
  for (const frame of streamChunks({ id, model, reply, usage })) response.write(frame)
  response.end()
}

function json(response: ServerResponse, status: number, payload: unknown) {
  response.writeHead(status, { "content-type": "application/json; charset=utf-8" })
  response.end(JSON.stringify(payload))
}

function headerValue(request: IncomingMessage, name: string) {
  const value = request.headers[name]
  return Array.isArray(value) ? value[0] : value
}

function readJson<T>(request: IncomingMessage): Promise<T> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = []
    let size = 0
    request.on("data", (chunk: Buffer) => {
      size += chunk.length
      if (size > MAX_BODY) {
        reject(new Error("Request body too large"))
        request.destroy()
        return
      }
      chunks.push(chunk)
    })
    request.on("end", () => {
      try {
        resolve(JSON.parse(Buffer.concat(chunks).toString("utf8")) as T)
      } catch (error) {
        reject(error)
      }
    })
    request.on("error", reject)
  })
}

async function withLock(locks: Map<string, Promise<void>>, key: string, run: () => Promise<void>) {
  const previous = locks.get(key) ?? Promise.resolve()
  let release!: () => void
  const current = new Promise<void>((resolve) => {
    release = resolve
  })
  const chained = previous.then(() => current)
  locks.set(key, chained)
  await previous
  try {
    await run()
  } finally {
    release()
    if (locks.get(key) === chained) locks.delete(key)
  }
}
