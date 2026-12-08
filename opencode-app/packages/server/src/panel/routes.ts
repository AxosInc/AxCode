export * as PanelRoutes from "./routes.js"

import type { Panel } from "@axcode/schema/panel"
import { PanelAssets } from "./assets.js"
import { createGuard, createLimiter, cookieValue, type Guard, type Limiter } from "./auth.js"
import type { Settings } from "./settings.js"

/** What the panel needs to answer requests. The upstream credentials never leave this process. */
export interface Deps {
  readonly settings: Settings
  /** Base URL of this server's own API, such as `http://127.0.0.1:4096`. */
  readonly upstream: string
  readonly authorization: string
  readonly secret: string
  /** The PIN the listener checks right now, so a rotation applies without a restart. */
  readonly pin: () => string | undefined
  readonly now?: () => number
}

interface Upstream {
  readonly get: <A>(path: string) => Promise<A>
  readonly post: <A>(path: string, body?: unknown) => Promise<A>
}

const JSON_HEADERS = { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" }

export function create(deps: Deps) {
  const guard = createGuard({ secret: deps.secret, pin: deps.pin, secure: false })
  // One window for the whole listener: a PIN has a handful of digits, and the point is to make guessing slow, not to
  // identify the guesser on a network where every address may be shared.
  const limiter = createLimiter({ limit: 8, windowMillis: 60_000, now: deps.now })
  const upstream = createUpstream(deps)
  return (request: Request) => handle(request, deps, guard, limiter, upstream)
}

async function handle(request: Request, deps: Deps, guard: Guard, limiter: Limiter, upstream: Upstream) {
  const url = new URL(request.url)
  const path = url.pathname

  if (request.method === "GET" && path === "/") return html(PanelAssets.index)
  if (request.method === "GET" && path === "/assets/panel.css")
    return new Response(PanelAssets.css, {
      headers: { "content-type": "text/css; charset=utf-8", "cache-control": "no-store" },
    })
  if (request.method === "GET" && path === "/assets/panel.js")
    return new Response(PanelAssets.js, {
      headers: { "content-type": "text/javascript; charset=utf-8", "cache-control": "no-store" },
    })
  if (request.method === "POST" && path === "/login") return login(request, guard, limiter)
  if (request.method === "POST" && path === "/logout")
    return new Response(JSON.stringify({ ok: true }), { headers: { ...JSON_HEADERS, "set-cookie": guard.clear } })

  const authorized = guard.authorized(cookieValue(request.headers.get("cookie")))
  if (!authorized) return new Response(JSON.stringify({ message: "401 Unauthorized" }), { status: 401, headers: JSON_HEADERS })

  if (request.method === "GET" && path === "/panel/state") {
    const state = await readState(deps, upstream)
    return new Response(JSON.stringify(state), { headers: JSON_HEADERS })
  }

  if (request.method === "GET" && path === "/panel/stream") return stream(deps, upstream, request, deps.now)

  if (request.method === "POST" && path === "/panel/prompt") {
    if (deps.settings.readOnly) return result(403, { ok: false, message: "The panel is read-only." })
    const body = await readJson<{ text?: unknown; sessionID?: unknown }>(request)
    const text = typeof body?.text === "string" ? body.text.trim() : ""
    if (text === "") return result(400, { ok: false, message: "A prompt needs text." })
    const sessionID =
      typeof body?.sessionID === "string" && body.sessionID !== ""
        ? body.sessionID
        : await createSession(deps, upstream, text)
    await upstream.post(`/api/session/${encodeURIComponent(sessionID)}/prompt`, { text })
    return result(200, { ok: true, message: "Sent. Open the session in the app to follow it.", sessionID })
  }

  if (request.method === "POST" && path === "/panel/action") {
    if (deps.settings.readOnly) return result(403, { ok: false, message: "The panel is read-only." })
    const action = await readJson<Panel.Action>(request)
    return perform(action, upstream)
  }

  return new Response(JSON.stringify({ message: "404 Not Found" }), { status: 404, headers: JSON_HEADERS })
}

async function login(request: Request, guard: Guard, limiter: Limiter) {
  if (!limiter.allow("panel"))
    return new Response(
      JSON.stringify({ message: `Too many attempts. Try again in ${Math.ceil(limiter.retryAfter("panel") / 1000)}s.` }),
      { status: 429, headers: { ...JSON_HEADERS, "retry-after": String(Math.ceil(limiter.retryAfter("panel") / 1000)) } },
    )
  const body = await readJson<{ pin?: unknown }>(request)
  const pin = typeof body?.pin === "string" ? body.pin : ""
  const cookie = guard.login(pin)
  if (cookie === undefined) return new Response(JSON.stringify({ message: "Wrong PIN." }), { status: 401, headers: JSON_HEADERS })
  limiter.reset("panel")
  return new Response(JSON.stringify({ ok: true }), { headers: { ...JSON_HEADERS, "set-cookie": cookie } })
}

async function perform(action: Panel.Action | undefined, upstream: Upstream): Promise<Response> {
  if (action === undefined) return result(400, { ok: false, message: "No action." })
  if (action.type === "automation.pause") {
    await upstream.post(`/api/experimental/automation/${encodeURIComponent(action.id)}/pause`)
    return result(200, { ok: true, message: "Automation paused." })
  }
  if (action.type === "automation.resume") {
    await upstream.post(`/api/experimental/automation/${encodeURIComponent(action.id)}/resume`)
    return result(200, { ok: true, message: "Automation resumed." })
  }
  if (action.type === "heartbeat.run") {
    await upstream.post("/api/heartbeat/run", { id: action.id })
    return result(200, { ok: true, message: "Target queued." })
  }
  await upstream.post("/api/heartbeat/ack", { id: action.id })
  return result(200, { ok: true, message: "Alert acknowledged." })
}

function createUpstream(deps: Deps): Upstream {
  const call = async <A>(path: string, init: RequestInit): Promise<A> => {
    const response = await fetch(deps.upstream + path, {
      ...init,
      headers: { ...init.headers, authorization: deps.authorization },
      signal: AbortSignal.timeout(15_000),
    })
    if (!response.ok) throw new Error(`${response.status} ${await response.text()}`)
    if (response.status === 204) return undefined as A
    return (await response.json()) as A
  }
  return {
    get: (path) => call(path, { method: "GET" }),
    post: (path, body) =>
      call(path, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(body ?? {}),
      }),
  }
}

const directoryQuery = (directory: string) => `directory=${encodeURIComponent(directory)}`

async function readState(deps: Deps, upstream: Upstream): Promise<Panel.State> {
  const directory = deps.settings.directory
  const query = directoryQuery(directory)
  const errors: string[] = []
  const at = (deps.now ?? Date.now)()

  const [sessions, automations, heartbeat] = await Promise.all([
    upstream
      .get<{
        data: { id: string; title?: string; time: { updated: number; busy?: number; idle?: number } }[]
      }>(`/api/session?${query}&limit=20`)
      .catch((error) => {
        errors.push(`sessions: ${message(error)}`)
        return undefined
      }),
    upstream
      .get<{ id: string; name: string; status: string; nextDueAt?: number; lastOutcome?: string }[]>(
        `/api/experimental/automation?${query}`,
      )
      .catch((error) => {
        errors.push(`automations: ${message(error)}`)
        return undefined
      }),
    upstream
      .get<{ alerts: { id: string; target: string; summary: string; at: number; acked?: boolean }[]; unacked: number }>(
        `/api/heartbeat?${query}`,
      )
      .catch((error) => {
        errors.push(`heartbeat: ${message(error)}`)
        return undefined
      }),
  ])

  return {
    directory,
    readOnly: deps.settings.readOnly,
    sessions: (sessions?.data ?? []).map((session) => ({
      id: session.id,
      running: session.time.busy !== undefined && (session.time.idle === undefined || session.time.busy > session.time.idle),
      ...(session.title === undefined ? {} : { title: session.title }),
      ...(session.time.updated === undefined ? {} : { updated: session.time.updated }),
    })),
    automations: (automations ?? []).map((automation) => ({
      id: automation.id,
      enabled: automation.status === "active",
      ...(automation.name === undefined ? {} : { name: automation.name }),
      ...(automation.nextDueAt === undefined ? {} : { nextRunAt: automation.nextDueAt }),
      ...(automation.lastOutcome === undefined ? {} : { lastOutcome: automation.lastOutcome }),
    })),
    alerts: (heartbeat?.alerts ?? []).map((alert) => ({
      id: alert.id,
      target: alert.target,
      summary: alert.summary,
      at: alert.at,
      acked: alert.acked ?? false,
    })),
    unacked: heartbeat?.unacked ?? 0,
    at,
    errors,
  }
}

async function createSession(deps: Deps, upstream: Upstream, title: string) {
  const created = await upstream.post<{ data: { id: string } }>("/api/session", {
    title: title.slice(0, 60),
    location: { directory: deps.settings.directory },
  })
  return created.data.id
}

/** Server-sent events, rebuilt from a state read on an interval: the panel is a phone view, not a second client. */
function stream(deps: Deps, upstream: Upstream, request: Request, now: (() => number) | undefined) {
  const encoder = new TextEncoder()
  let timer: ReturnType<typeof setInterval> | undefined
  return new Response(
    new ReadableStream({
      start(controller) {
        const push = async () => {
          const state = await readState({ ...deps, now }, upstream)
          controller.enqueue(encoder.encode(`event: state\ndata: ${JSON.stringify(state)}\n\n`))
        }
        void push()
        timer = setInterval(() => void push().catch(() => controller.close()), 5_000)
        request.signal.addEventListener("abort", () => {
          if (timer !== undefined) clearInterval(timer)
          try {
            controller.close()
          } catch {}
        })
      },
      cancel() {
        if (timer !== undefined) clearInterval(timer)
      },
    }),
    {
      headers: {
        "content-type": "text/event-stream; charset=utf-8",
        "cache-control": "no-store",
        connection: "keep-alive",
      },
    },
  )
}

function html(body: string) {
  return new Response(body, {
    headers: {
      "content-type": "text/html; charset=utf-8",
      "cache-control": "no-store",
      "x-content-type-options": "nosniff",
      // The page loads only its own two files; a PIN form should not be embeddable anywhere.
      "content-security-policy":
        "default-src 'self'; style-src 'self'; script-src 'self'; img-src 'self' data:; frame-ancestors 'none'; form-action 'self'",
      "referrer-policy": "no-referrer",
    },
  })
}

async function readJson<A>(request: Request): Promise<A | undefined> {
  try {
    return (await request.json()) as A
  } catch {
    return undefined
  }
}

function result(status: number, body: Panel.Result) {
  return new Response(JSON.stringify(body), { status, headers: JSON_HEADERS })
}

const message = (error: unknown) => (error instanceof Error ? error.message : String(error))
