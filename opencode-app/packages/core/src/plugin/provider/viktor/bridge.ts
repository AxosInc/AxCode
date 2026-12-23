import { randomUUID } from "node:crypto"
import { createServer, type IncomingMessage, type ServerResponse } from "node:http"
import { DEFAULT_MODEL, VIKTOR_MODELS } from "./catalog.js"
import type { ViktorAccount, ViktorPool } from "./pool.js"
import {
  buildDeltaPrompt,
  buildInitialPrompt,
  completionId,
  completionResponse,
  deltaMessages,
  parseReply,
  streamChunks,
  toolsFingerprint,
  type ChatMessage,
  type ChatTool,
  type ParsedReply,
  type Usage,
} from "../sumus/relay.js"

const API_BASE = "https://api.viktor.com"
const WS_URL = "wss://ws-api.viktor.com/api/coworker/app-chat/ws?reply_threads=1&rows_batch=1&prefs_stamp=1"
const APP_ORIGIN = "https://app.viktor.com"
const USER_AGENT =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/157.0.0.0 Safari/537.36"
const MAX_BODY = 32 * 1024 * 1024
const MAX_ROTATIONS = 3
const REPLY_TIMEOUT_MS = 180_000

type ChatRequest = {
  model?: string
  messages?: ChatMessage[]
  tools?: ChatTool[]
  stream?: boolean
  user?: string
}

export type BridgeLogger = (message: string, detail?: Record<string, unknown>) => void

export function createViktorBridge(pool: ViktorPool, log: BridgeLogger = () => {}) {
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
        data: VIKTOR_MODELS.map((model) => ({
          id: model.id,
          object: "model",
          created: 0,
          owned_by: "viktor",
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
      await run({ body, model, sessionKey: undefined, auxiliary: true, response })
      return
    }

    await withLock(locks, sessionKey!, async () => {
      await run({ body, model, sessionKey, auxiliary: false, response })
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
    const modelOption = VIKTOR_MODELS.find((item) => item.id === input.model)?.id ?? DEFAULT_MODEL
    let lastError: unknown
    for (let attempt = 0; attempt <= MAX_ROTATIONS; attempt++) {
      const lease = await pool.acquire({
        sessionKey: input.sessionKey,
        model: modelOption,
        auxiliary: input.auxiliary,
      })
      const account = lease.account
      try {
        const result = await relayTurn({
          pool,
          account,
          sessionKey: input.sessionKey,
          auxiliary: input.auxiliary,
          messages,
          tools,
          model: modelOption,
          existing: lease.session && !lease.reinject ? lease.session : undefined,
          toolsState,
        })
        if (input.sessionKey) {
          pool.noteThread(input.sessionKey, {
            threadId: result.threadId,
            sent: result.sent,
            model: modelOption,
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
    const message = lastError instanceof Error ? lastError.message : String(lastError ?? "Viktor request failed")
    const status = isExhausted(lastError) ? 402 : 502
    json(input.response, status, { error: { message, type: "provider_error" } })
  }

  return server
}

async function relayTurn(input: {
  pool: ViktorPool
  account: ViktorAccount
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
  const sent = input.existing?.sent ?? 0
  let initial = input.auxiliary || !threadId
  let prompt = ""

  if (!initial && input.sessionKey && input.existing) {
    const delta = deltaMessages(input.messages, sent)
    if (delta === undefined) {
      initial = true
      threadId = undefined
    } else {
      const hash = toolsFingerprint(input.tools)
      const changed = input.toolsState.get(input.sessionKey) !== hash
      prompt = buildDeltaPrompt({ messages: delta, tools: input.tools, toolsChanged: changed })
    }
  }
  if (initial) {
    if (!threadId) threadId = await createThread(account)
    prompt = buildInitialPrompt({ messages: input.messages, tools: input.tools })
  }
  const raw = await sendAndCollect(account, threadId!, prompt, input.model)
  const reply = parseReply(raw.text)
  const nonSystem = input.messages.filter((message) => message.role !== "system" && message.role !== "developer").length
  return {
    threadId: threadId!,
    sent: nonSystem + 1,
    reply,
    usage: raw.usage,
    id: completionId(),
  }
}

type Collected = { text: string; usage: Usage }

async function createThread(account: ViktorAccount) {
  const response = await apiFetch(account, "/api/coworker/app-chat/threads", {
    method: "POST",
    body: JSON.stringify({ title: "AxCode" }),
  })
  const text = await response.text()
  if (!response.ok) throw new ViktorError(extractError(text, response.status), response.status)
  const payload = JSON.parse(text) as { id?: string; thread_id?: string; thread?: { id?: string } }
  const id = payload.id ?? payload.thread_id ?? payload.thread?.id
  if (!id) throw new ViktorError("Viktor did not return a thread id", 502)
  return id
}

async function sendAndCollect(account: ViktorAccount, threadId: string, content: string, modelOption: string): Promise<Collected> {
  const socket = new WebSocket(WS_URL)
  let finalText: string | null = null
  let wsError: string | null = null
  let opened = false

  const readyPromise = new Promise<void>((resolve) => {
    const timer = setTimeout(() => resolve(), 4000)
    const done = () => {
      clearTimeout(timer)
      resolve()
    }
    socket.addEventListener("open", () => {
      opened = true
      socket.send(JSON.stringify({ a: "auth", token: account.token }))
      socket.send(JSON.stringify({ a: "watch", thread_id: threadId, cancel_peek: true }))
    })
    socket.addEventListener("message", (event) => {
      try {
        const message = JSON.parse(String(event.data)) as Record<string, unknown>
        if (message.e === "live" && message.scope === "thread") {
          done()
        } else if (message.e === "history" && message.scope === "thread") {
          done()
        } else if (message.e === "error") {
          wsError = String(message.message ?? message.detail ?? JSON.stringify(message))
        } else if (message.e === "row") {
          const row = message.row as Record<string, unknown> | undefined
          if (!row || row.thread_id !== threadId || row.kind !== "assistant") return
          const rowContent = row.content as { markdown?: string; text?: string } | undefined
          if (row.status === "final") {
            const text = rowContent?.markdown ?? rowContent?.text
            if (typeof text === "string") finalText = text
          }
        }
      } catch {
        // ignore non-JSON frames
      }
    })
    socket.addEventListener("error", () => {
      wsError = "Viktor websocket error"
      done()
    })
    socket.addEventListener("close", () => done())
  })

  try {
    await Promise.race([readyPromise, sleep(1500)])
    if (!opened) throw new ViktorError("Could not connect to Viktor websocket", 502)
    const response = await apiFetch(account, "/api/coworker/app-chat/threads/" + encodeURIComponent(threadId) + "/messages", {
      method: "POST",
      body: JSON.stringify({
        content,
        first_result_timezone: "UTC",
        model_option: modelOption,
        client_message_id: randomUUID(),
      }),
    })
    const body = await response.text()
    if (!response.ok) throw new ViktorError(extractError(body, response.status), response.status)
    const deadline = Date.now() + REPLY_TIMEOUT_MS
    while (Date.now() < deadline) {
      if (wsError) throw new ViktorError(wsError, 502)
      if (finalText !== null) break
      await sleep(250)
    }
    const output = finalText as string | null
    if (output === null) throw new ViktorError("Viktor response timed out", 504)
    return {
      text: output,
      usage: { input: Math.ceil(content.length / 4), output: Math.ceil(output.length / 4), cacheRead: 0, cacheWrite: 0 },
    }
  } finally {
    try {
      socket.close()
    } catch {
      // socket already closed
    }
  }
}

async function apiFetch(account: ViktorAccount, path: string, options: { method?: string; body?: string } = {}) {
  return fetch(API_BASE + path, {
    method: options.method ?? "GET",
    headers: {
      authorization: "Bearer " + account.token,
      "content-type": "application/json",
      accept: "application/json",
      origin: APP_ORIGIN,
      referer: APP_ORIGIN + "/",
      "user-agent": USER_AGENT,
    },
    body: options.body,
  })
}

function extractError(text: string, status: number) {
  try {
    const parsed = JSON.parse(text) as { detail?: unknown; error?: { message?: string } | string; message?: string }
    if (typeof parsed.error === "string") return parsed.error
    if (parsed.error?.message) return parsed.error.message
    if (typeof parsed.detail === "string") return parsed.detail
    if (parsed.detail && typeof parsed.detail === "object") return JSON.stringify(parsed.detail).slice(0, 300)
    if (typeof parsed.message === "string") return parsed.message
  } catch {
    // non-JSON body
  }
  return "Viktor HTTP " + status + (text ? ": " + text.slice(0, 300) : "")
}

export class ViktorError extends Error {
  constructor(
    message: string,
    readonly status: number,
  ) {
    super(message)
  }
}

function isExhausted(error: unknown) {
  if (error instanceof ViktorError && error.status === 402) return true
  const message = error instanceof Error ? error.message : String(error ?? "")
  return /402|payment_required|insufficient.*(credit|balance)|credits? (exhausted|depleted|limit)|out of credits|credit limit|balance.*zero|upgrade.*plan|plan_required/i.test(
    message,
  )
}

function isAuthError(error: unknown) {
  if (error instanceof ViktorError && error.status === 401) return true
  const message = error instanceof Error ? error.message : String(error ?? "")
  return /\b401\b|unauthorized|invalid.*(token|session)|session.*(expired|invalid)|authentication/i.test(message)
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

function sleep(ms: number) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}
