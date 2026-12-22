import { randomUUID } from "node:crypto"
import type { Database, SQLQueryBindings } from "bun:sqlite"
import { resolveConfig, type AppConfig, type ConfigOverrides } from "./config"
import { openDatabase, type AdminRow } from "./db"
import {
  LoginGuard,
  SESSION_COOKIE,
  SESSION_MAX_AGE_SECONDS,
  TokenBucketLimiter,
  VOTER_COOKIE,
  VOTER_MAX_AGE_SECONDS,
  hashIp,
  parseCookies,
  randomToken,
  readVoter,
  safeEqual,
  securityHeaders,
  serializeCookie,
  signVoter,
} from "./security"
import {
  HttpError,
  applyHeaders,
  ensureMethod,
  ensureSameOrigin,
  errorResponse,
  json,
  noContent,
  readJsonObject,
} from "./http"
import {
  createRequest,
  countRequests,
  countVotes,
  getRequest,
  getRequestRow,
  listAudit,
  listRequests,
  readStats,
  writeAudit,
} from "./board"
import {
  createSession,
  hashPassword,
  pruneSessions,
  readSession,
  revokeSession,
  seedEnvAdmin,
  verifyPassword,
  type Session,
} from "./auth"
import {
  parseAdminListQuery,
  parseAuditLimit,
  parseBoardQuery,
  parseId,
  validatePatch,
  validateSubmission,
} from "./validate"
import { notFoundPage, serveStatic } from "./static"

export type IpSource = { requestIP(request: Request): { address: string } | null }

export type AppServer = {
  server: { port: number; stop: (closeActiveConnections?: boolean) => void }
  db: Database
  host: string
  port: number
  stop: () => void
}

type Runtime = {
  config: AppConfig
  db: Database
  guard: LoginGuard
  limits: {
    general: TokenBucketLimiter
    login: TokenBucketLimiter
    submissions: TokenBucketLimiter
    votes: TokenBucketLimiter
  }
  dummyHash: string
}

type Ctx = {
  runtime: Runtime
  request: Request
  url: URL
  ipHash: string
  isHttps: boolean
  expectedOrigin: string
}

function clientIp(request: Request, source: IpSource, config: AppConfig): string {
  if (config.trustProxy) {
    const forwarded = request.headers.get("x-forwarded-for")
    if (forwarded !== null) {
      const first = forwarded.split(",")[0]?.trim()
      if (first !== undefined && first !== "") return first
    }
  }
  return source.requestIP(request)?.address ?? "0.0.0.0"
}

function detectHttps(config: AppConfig, request: Request, url: URL): boolean {
  if (config.cookieSecure) return true
  if (config.trustProxy) {
    const forwarded = request.headers.get("x-forwarded-proto")
    if (forwarded !== null) {
      const proto = forwarded.split(",")[0]?.trim().toLowerCase()
      if (proto === "https") return true
      if (proto === "http") return false
    }
  }
  return url.protocol === "https:"
}

function tooMany(retryAfterSeconds: number): never {
  throw new HttpError(429, "Too many requests", "rate_limited", { "Retry-After": String(retryAfterSeconds) })
}

function sessionToken(request: Request): string | null {
  const cookies = parseCookies(request.headers.get("cookie"))
  const token = cookies.get(SESSION_COOKIE)
  return token === undefined || token === "" ? null : token
}

function requireSession(ctx: Ctx): { session: Session; token: string } {
  const token = sessionToken(ctx.request)
  if (token === null) throw new HttpError(401, "Unauthorized", "unauthorized")
  const session = readSession(ctx.runtime.db, token, Date.now())
  if (session === null) throw new HttpError(401, "Unauthorized", "unauthorized")
  return { session, token }
}

function ensureCsrf(ctx: Ctx, session: Session): void {
  ensureSameOrigin(ctx.request, ctx.expectedOrigin)
  const header = ctx.request.headers.get("x-csrf-token")
  if (header === null || !safeEqual(header, session.csrfToken)) {
    throw new HttpError(403, "Invalid CSRF token", "csrf")
  }
}

function sessionCookie(token: string, isHttps: boolean): string {
  return serializeCookie(SESSION_COOKIE, token, {
    maxAge: SESSION_MAX_AGE_SECONDS,
    httpOnly: true,
    sameSite: "Strict",
    secure: isHttps,
  })
}

function voterCookie(value: string, isHttps: boolean): string {
  return serializeCookie(VOTER_COOKIE, value, {
    maxAge: VOTER_MAX_AGE_SECONDS,
    httpOnly: true,
    sameSite: "Lax",
    secure: isHttps,
  })
}

async function handleBoard(ctx: Ctx): Promise<Response> {
  const { runtime, request, url } = ctx
  const method = request.method

  if (method === "GET") {
    const query = parseBoardQuery(url)
    const voter = readVoter(runtime.config.appSecret, parseCookies(request.headers.get("cookie")).get(VOTER_COOKIE))
    const { items, total } = listRequests(runtime.db, { status: query.status, q: query.q }, {
      sort: query.sort,
      limit: query.limit,
      offset: query.offset,
      voter,
    })
    const counts = countRequests(runtime.db, { status: "all", q: query.q })
    return json({ items, total, counts }, 200, { Vary: "Cookie" })
  }

  if (method !== "POST") {
    throw new HttpError(405, "Method Not Allowed", "method_not_allowed", { Allow: "GET, POST" })
  }

  ensureSameOrigin(request, ctx.expectedOrigin)
  const limit = runtime.limits.submissions.take(ctx.ipHash, Date.now())
  if (!limit.ok) tooMany(limit.retryAfterSeconds)

  const body = await readJsonObject(request)
  const honeypot = body.website
  if (typeof honeypot === "string" && honeypot.trim() !== "") {
    throw new HttpError(400, "Rejected", "rejected")
  }
  const submission = validateSubmission(body)
  const created = createRequest(runtime.db, submission, Date.now())
  return json({ request: created }, 201)
}

async function handleVote(ctx: Ctx, rawId: string): Promise<Response> {
  const { runtime, request } = ctx
  const id = parseId(rawId)
  const method = request.method
  if (method !== "PUT" && method !== "DELETE") {
    throw new HttpError(405, "Method Not Allowed", "method_not_allowed", { Allow: "PUT, DELETE" })
  }

  ensureSameOrigin(request, ctx.expectedOrigin)
  const limit = runtime.limits.votes.take(ctx.ipHash, Date.now())
  if (!limit.ok) tooMany(limit.retryAfterSeconds)

  if (getRequestRow(runtime.db, id) === null) throw new HttpError(404, "Not found", "not_found")

  const cookies = parseCookies(request.headers.get("cookie"))
  let voter = readVoter(runtime.config.appSecret, cookies.get(VOTER_COOKIE))
  let issued: string | null = null
  if (voter === null && method === "PUT") {
    voter = randomUUID()
    issued = voterCookie(signVoter(runtime.config.appSecret, voter), ctx.isHttps)
  }

  const now = Date.now()
  const votes = runtime.db.transaction(() => {
    if (voter === null) return countVotes(runtime.db, id)
    if (method === "PUT") {
      runtime.db
        .query<never, [number, string, number]>(
          "INSERT INTO votes (request_id, voter, created_at) VALUES (?, ?, ?) ON CONFLICT(request_id, voter) DO NOTHING",
        )
        .run(id, voter, now)
    } else {
      runtime.db
        .query<never, [number, string]>("DELETE FROM votes WHERE request_id = ? AND voter = ?")
        .run(id, voter)
    }
    return countVotes(runtime.db, id)
  })()

  const headers: Record<string, string> = {}
  if (issued !== null) headers["Set-Cookie"] = issued
  return json({ id, votes, voted: method === "PUT" }, 200, headers)
}

async function handleSession(ctx: Ctx): Promise<Response> {
  ensureMethod(ctx.request, ["GET"])
  const token = sessionToken(ctx.request)
  const session = token === null ? null : readSession(ctx.runtime.db, token, Date.now())
  if (session === null) return json({ authenticated: false }, 200, { Vary: "Cookie" })
  return json(
    { authenticated: true, admin: { username: session.username }, csrfToken: session.csrfToken },
    200,
    { Vary: "Cookie" },
  )
}

async function handleLogin(ctx: Ctx): Promise<Response> {
  const { runtime, request } = ctx
  ensureMethod(request, ["POST"])
  ensureSameOrigin(request, ctx.expectedOrigin)

  const now = Date.now()
  const limit = runtime.limits.login.take(ctx.ipHash, now)
  if (!limit.ok) tooMany(limit.retryAfterSeconds)

  const body = await readJsonObject(request)
  const username = typeof body.username === "string" ? body.username.trim().toLowerCase() : ""
  const password = typeof body.password === "string" ? body.password : ""

  const key = runtime.guard.keyFor(ctx.ipHash, username)
  const locked = runtime.guard.isLocked(key, now)
  if (locked.locked) {
    return json(
      { error: "Too many attempts. Try again later.", code: "locked", retryAfterSeconds: locked.retryAfterSeconds },
      429,
      { "Retry-After": String(locked.retryAfterSeconds) },
    )
  }

  const admin = runtime.db
    .query<AdminRow, [string]>("SELECT id, username, password_hash, created_at FROM admins WHERE username = ?")
    .get(username)
  const storedHash = admin?.password_hash ?? runtime.dummyHash
  const passwordOk = await verifyPassword(password, storedHash)

  if (admin === null || !passwordOk || password === "") {
    runtime.guard.recordFailure(key, now)
    return errorResponse(401, "Invalid username or password", "invalid_credentials")
  }

  runtime.guard.clear(key)
  const session = createSession(runtime.db, admin.id, now)
  writeAudit(
    runtime.db,
    { adminUsername: admin.username, action: "auth.login", targetType: "admin", targetId: admin.id, detail: null },
    now,
  )
  return json({ admin: { username: admin.username }, csrfToken: session.csrfToken }, 200, {
    "Set-Cookie": sessionCookie(session.token, ctx.isHttps),
  })
}

async function handleLogout(ctx: Ctx): Promise<Response> {
  const { runtime, request } = ctx
  ensureMethod(request, ["POST"])
  const { session, token } = requireSession(ctx)
  ensureCsrf(ctx, session)
  const now = Date.now()
  revokeSession(runtime.db, token)
  writeAudit(
    runtime.db,
    { adminUsername: session.username, action: "auth.logout", targetType: "admin", targetId: session.adminId, detail: null },
    now,
  )
  return noContent({
    "Set-Cookie": serializeCookie(SESSION_COOKIE, "", {
      maxAge: 0,
      httpOnly: true,
      sameSite: "Strict",
      secure: ctx.isHttps,
    }),
  })
}

async function handleAdminRequests(ctx: Ctx): Promise<Response> {
  const { runtime, request, url } = ctx
  requireSession(ctx)
  ensureMethod(request, ["GET"])
  const query = parseAdminListQuery(url)
  // SQLite treats a negative LIMIT as unbounded; the admin board has no page size.
  const { items, total } = listRequests(runtime.db, query, { sort: "new", limit: -1, offset: 0, voter: null })
  const counts = countRequests(runtime.db, { status: "all", q: query.q })
  return json({ items, total, counts }, 200, { Vary: "Cookie" })
}

async function handleAdminRequestItem(ctx: Ctx, rawId: string): Promise<Response> {
  const { runtime, request } = ctx
  const { session } = requireSession(ctx)
  const method = request.method
  if (method !== "PATCH" && method !== "DELETE") {
    throw new HttpError(405, "Method Not Allowed", "method_not_allowed", { Allow: "PATCH, DELETE" })
  }
  ensureCsrf(ctx, session)

  const id = parseId(rawId)
  const row = getRequestRow(runtime.db, id)
  if (row === null) throw new HttpError(404, "Not found", "not_found")
  const now = Date.now()

  if (method === "DELETE") {
    runtime.db.transaction(() => {
      runtime.db.query<never, [number]>("DELETE FROM requests WHERE id = ?").run(id)
      writeAudit(
        runtime.db,
        {
          adminUsername: session.username,
          action: "request.delete",
          targetType: "request",
          targetId: id,
          detail: row.title,
        },
        now,
      )
    })()
    return noContent()
  }

  const body = await readJsonObject(request)
  const patch = validatePatch(body)
  const sets: string[] = []
  const params: SQLQueryBindings[] = []
  const audits: { action: string; detail: string }[] = []

  if (patch.status !== undefined) {
    sets.push("status = ?")
    params.push(patch.status)
    audits.push({ action: "request.status", detail: `${row.status} -> ${patch.status}` })
  }
  if (patch.pinned !== undefined) {
    sets.push("pinned = ?")
    params.push(patch.pinned ? 1 : 0)
    audits.push({ action: "request.pin", detail: `${row.pinned !== 0} -> ${patch.pinned}` })
  }
  const contentFields: string[] = []
  if (patch.title !== undefined) {
    sets.push("title = ?")
    params.push(patch.title)
    contentFields.push("title")
  }
  if (patch.body !== undefined) {
    sets.push("body = ?")
    params.push(patch.body)
    contentFields.push("body")
  }
  if (patch.author !== undefined) {
    sets.push("author = ?")
    params.push(patch.author)
    contentFields.push("author")
  }
  if (contentFields.length > 0) {
    audits.push({ action: "request.update", detail: contentFields.join(", ") })
  }

  if (sets.length > 0) {
    sets.push("updated_at = ?")
    params.push(now)
    runtime.db.transaction(() => {
      runtime.db
        .query<never, SQLQueryBindings[]>(`UPDATE requests SET ${sets.join(", ")} WHERE id = ?`)
        .run(...params, id)
      for (const audit of audits) {
        writeAudit(
          runtime.db,
          {
            adminUsername: session.username,
            action: audit.action,
            targetType: "request",
            targetId: id,
            detail: audit.detail,
          },
          now,
        )
      }
    })()
  }

  const updated = getRequest(runtime.db, id, null)
  if (updated === null) throw new HttpError(404, "Not found", "not_found")
  return json({ request: updated })
}

async function handleAdminAudit(ctx: Ctx): Promise<Response> {
  ensureMethod(ctx.request, ["GET"])
  requireSession(ctx)
  const limit = parseAuditLimit(ctx.url)
  return json({ items: listAudit(ctx.runtime.db, limit) })
}

async function handleAdminStats(ctx: Ctx): Promise<Response> {
  ensureMethod(ctx.request, ["GET"])
  requireSession(ctx)
  return json(readStats(ctx.runtime.db))
}

async function route(ctx: Ctx): Promise<Response> {
  const { runtime, url, request } = ctx
  const { pathname } = url

  if (!pathname.startsWith("/api/")) {
    if (runtime.config.staticDir === null) return notFoundPage(ctx.isHttps)
    return serveStatic(request, runtime.config.staticDir, ctx.isHttps)
  }

  const general = runtime.limits.general.take(ctx.ipHash, Date.now())
  if (!general.ok) tooMany(general.retryAfterSeconds)

  const parts = pathname.split("/").filter((part) => part !== "")

  if (parts.length === 2 && parts[1] === "health") {
    ensureMethod(request, ["GET"])
    return json({ ok: true })
  }

  if (parts.length === 2 && parts[1] === "requests") {
    return handleBoard(ctx)
  }

  if (parts.length === 4 && parts[1] === "requests" && parts[3] === "vote") {
    return handleVote(ctx, parts[2])
  }

  if (parts.length === 3 && parts[1] === "auth" && parts[2] === "session") {
    return handleSession(ctx)
  }

  if (parts.length === 3 && parts[1] === "auth" && parts[2] === "login") {
    return handleLogin(ctx)
  }

  if (parts.length === 3 && parts[1] === "auth" && parts[2] === "logout") {
    return handleLogout(ctx)
  }

  if (parts.length === 3 && parts[1] === "admin" && parts[2] === "requests") {
    return handleAdminRequests(ctx)
  }

  if (parts.length === 4 && parts[1] === "admin" && parts[2] === "requests") {
    return handleAdminRequestItem(ctx, parts[3])
  }

  if (parts.length === 3 && parts[1] === "admin" && parts[2] === "audit") {
    return handleAdminAudit(ctx)
  }

  if (parts.length === 3 && parts[1] === "admin" && parts[2] === "stats") {
    return handleAdminStats(ctx)
  }

  throw new HttpError(404, "Not found", "not_found")
}

async function handle(runtime: Runtime, request: Request, source: IpSource): Promise<Response> {
  const url = new URL(request.url)
  const isHttps = detectHttps(runtime.config, request, url)
  const ip = clientIp(request, source, runtime.config)
  const host = request.headers.get("host") ?? url.host
  const ctx: Ctx = {
    runtime,
    request,
    url,
    ipHash: hashIp(runtime.config.appSecret, ip),
    isHttps,
    expectedOrigin: `${isHttps ? "https" : "http"}://${host}`,
  }
  const headers = securityHeaders(isHttps)

  try {
    return applyHeaders(await route(ctx), headers)
  } catch (error) {
    if (error instanceof HttpError) {
      const response = errorResponse(error.status, error.message, error.code, error.headers)
      if (!url.pathname.startsWith("/api/") && error.status === 404) {
        return applyHeaders(notFoundPage(isHttps), headers)
      }
      return applyHeaders(response, headers)
    }
    console.error("[server] unhandled error", error)
    return applyHeaders(errorResponse(500, "Internal Server Error", "internal_error"), headers)
  }
}

export async function createServer(options: ConfigOverrides = {}): Promise<AppServer> {
  const config = resolveConfig(options)
  const db = openDatabase(config.databasePath)
  const guard = new LoginGuard(db, config.appSecret)
  const limits = {
    general: new TokenBucketLimiter(120, 60_000),
    login: new TokenBucketLimiter(10, 15 * 60_000),
    submissions: new TokenBucketLimiter(5, 60 * 60_000),
    votes: new TokenBucketLimiter(60, 60_000),
  }
  const dummyHash = await hashPassword(randomToken(24))
  await seedEnvAdmin(db, config)

  const runtime: Runtime = { config, db, guard, limits, dummyHash }

  const server = Bun.serve({
    hostname: config.host,
    port: config.port,
    development: false,
    maxRequestBodySize: 64 * 1024,
    fetch: (request, source) => handle(runtime, request, source),
    error: (error) => {
      console.error("[server] request failed", error)
      return applyHeaders(errorResponse(500, "Internal Server Error", "internal_error"), securityHeaders(config.cookieSecure))
    },
  })

  const timer = setInterval(() => {
    const now = Date.now()
    guard.prune(now)
    limits.general.prune(now)
    limits.login.prune(now)
    limits.submissions.prune(now)
    limits.votes.prune(now)
    pruneSessions(db, now)
  }, 60_000)
  timer.unref?.()

  const stop = (): void => {
    clearInterval(timer)
    server.stop(true)
    try {
      db.close()
    } catch {
      /* already closed */
    }
  }

  return { server, db, host: config.host, port: server.port, stop }
}
