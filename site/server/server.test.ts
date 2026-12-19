import { afterAll, beforeAll, describe, expect, test } from "bun:test"
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { createServer, type AppServer } from "./app"
import { createAdmin } from "./auth"

const SECRET = "test-secret-0123456789abcdef0123456789abcdef"
const ADMIN_USER = "admin"
const ADMIN_PASSWORD = "correct-horse-battery"

type Harness = { app: AppServer; base: string; dir: string }

async function startHarness(): Promise<Harness> {
  const dir = mkdtempSync(join(tmpdir(), "axc-site-"))
  const staticDir = join(dir, "dist")
  mkdirSync(join(staticDir, "assets"), { recursive: true })
  writeFileSync(join(staticDir, "index.html"), "<!doctype html><html><head><title>home</title></head><body>home</body></html>")
  writeFileSync(join(staticDir, "features.html"), "<!doctype html><html><body>features</body></html>")
  writeFileSync(join(staticDir, "assets", "main-abc123.js"), "console.log('asset')")
  const app = await createServer({
    databasePath: join(dir, "data", "site.sqlite3"),
    staticDir,
    host: "127.0.0.1",
    port: 0,
    appSecret: SECRET,
    trustProxy: false,
    cookieSecure: false,
  })
  return { app, base: `http://127.0.0.1:${app.port}`, dir }
}

function readCookie(response: Response, name: string): string | null {
  for (const entry of response.headers.getSetCookie()) {
    if (entry.startsWith(`${name}=`)) return entry.slice(0, entry.indexOf(";"))
  }
  return null
}

function rawSetCookie(response: Response, name: string): string | null {
  for (const entry of response.headers.getSetCookie()) {
    if (entry.startsWith(`${name}=`)) return entry
  }
  return null
}

async function postJson(url: string, body: unknown, headers: Record<string, string> = {}): Promise<Response> {
  return fetch(url, {
    method: "POST",
    headers: { "content-type": "application/json", ...headers },
    body: JSON.stringify(body),
  })
}

function submission(title = "Dark mode for the docs site", body = "The documentation is unreadable at night, please add a dark theme toggle.") {
  return { title, body }
}

describe("public board", () => {
  let harness: Harness

  beforeAll(async () => {
    harness = await startHarness()
  })

  afterAll(() => {
    harness.app.stop()
  })

  test("health", async () => {
    const response = await fetch(`${harness.base}/api/health`)
    expect(response.status).toBe(200)
    expect(await response.json()).toEqual({ ok: true })
    expect(response.headers.get("cache-control")).toBe("no-store")
  })

  test("security headers on api and static 404", async () => {
    const api = await fetch(`${harness.base}/api/health`)
    const page = await fetch(`${harness.base}/does-not-exist`)
    expect(page.status).toBe(404)
    for (const response of [api, page]) {
      expect(response.headers.get("content-security-policy")).toContain("default-src 'self'")
      expect(response.headers.get("content-security-policy")).toContain("frame-ancestors 'none'")
      expect(response.headers.get("x-content-type-options")).toBe("nosniff")
      expect(response.headers.get("x-frame-options")).toBe("DENY")
      expect(response.headers.get("referrer-policy")).toBe("strict-origin-when-cross-origin")
      expect(response.headers.get("permissions-policy")).toContain("camera=()")
      expect(response.headers.get("cross-origin-opener-policy")).toBe("same-origin")
      expect(response.headers.get("cross-origin-resource-policy")).toBe("same-origin")
      expect(response.headers.get("x-permitted-cross-domain-policies")).toBe("none")
    }
    expect(page.headers.get("content-type")).toContain("text/html")
  })

  test("serves hashed assets immutably and html uncached", async () => {
    const asset = await fetch(`${harness.base}/assets/main-abc123.js`)
    expect(asset.status).toBe(200)
    expect(asset.headers.get("cache-control")).toContain("immutable")
    expect(asset.headers.get("content-type")).toContain("javascript")
    const home = await fetch(`${harness.base}/`)
    expect(home.status).toBe(200)
    expect(home.headers.get("cache-control")).toBe("no-cache")
    expect(await home.text()).toContain("home")
  })

  test("blocks path traversal", async () => {
    const response = await fetch(`${harness.base}/assets/%2e%2e/%2e%2e/package.json`)
    expect(response.status).toBe(404)
    expect(await response.text()).not.toContain("axcode-site")
  })

  test("creates a request", async () => {
    const response = await postJson(`${harness.base}/api/requests`, submission(), { origin: harness.base })
    expect(response.status).toBe(201)
    const payload = (await response.json()) as { request: Record<string, unknown> }
    expect(payload.request.title).toBe("Dark mode for the docs site")
    expect(payload.request.status).toBe("open")
    expect(payload.request.pinned).toBe(false)
    expect(payload.request.votes).toBe(0)
    expect(payload.request.author).toBeNull()
    expect(typeof payload.request.createdAt).toBe("number")
  })

  test("rejects a short title", async () => {
    const response = await postJson(`${harness.base}/api/requests`, { title: "tiny", body: submission().body }, { origin: harness.base })
    expect(response.status).toBe(400)
    const payload = (await response.json()) as { code: string }
    expect(payload.code).toBe("invalid_input")
  })

  test("rejects a short body", async () => {
    const response = await postJson(`${harness.base}/api/requests`, { title: submission().title, body: "too short" }, { origin: harness.base })
    expect(response.status).toBe(400)
  })

  test("rejects control characters", async () => {
    const response = await postJson(
      `${harness.base}/api/requests`,
      { title: `bad \u0007 title here`, body: submission().body },
      { origin: harness.base },
    )
    expect(response.status).toBe(400)
  })

  test("rejects the honeypot", async () => {
    const response = await postJson(
      `${harness.base}/api/requests`,
      { ...submission(), website: "https://spam.example" },
      { origin: harness.base },
    )
    expect(response.status).toBe(400)
    const payload = (await response.json()) as { code: string; error: string }
    expect(payload.code).toBe("rejected")
    expect(payload.error).toBe("Rejected")
  })

  test("rate limits submissions", async () => {
    const response = await postJson(`${harness.base}/api/requests`, submission(), { origin: harness.base })
    expect(response.status).toBe(429)
    expect(Number(response.headers.get("retry-after"))).toBeGreaterThan(0)
  })

  test("votes once per voter and reports the cookie", async () => {
    const list = (await (await fetch(`${harness.base}/api/requests`)).json()) as { items: Array<{ id: number; votes: number; voted: boolean }> }
    const id = list.items[0]!.id

    const first = await fetch(`${harness.base}/api/requests/${id}/vote`, {
      method: "PUT",
      headers: { origin: harness.base },
    })
    expect(first.status).toBe(200)
    expect(await first.json()).toEqual({ id, votes: 1, voted: true })
    const cookie = readCookie(first, "axc_voter")
    expect(cookie).not.toBeNull()
    const raw = rawSetCookie(first, "axc_voter") ?? ""
    expect(raw).toContain("HttpOnly")
    expect(raw).toContain("SameSite=Lax")
    expect(raw).toContain("Path=/")
    expect(raw).toContain("Max-Age=31536000")

    const second = await fetch(`${harness.base}/api/requests/${id}/vote`, {
      method: "PUT",
      headers: { origin: harness.base, cookie: cookie ?? "" },
    })
    expect(await second.json()).toEqual({ id, votes: 1, voted: true })

    const votedList = (await (
      await fetch(`${harness.base}/api/requests`, { headers: { cookie: cookie ?? "" } })
    ).json()) as { items: Array<{ id: number; votes: number; voted: boolean }> }
    expect(votedList.items[0]!.votes).toBe(1)
    expect(votedList.items[0]!.voted).toBe(true)

    const anonymous = (await (await fetch(`${harness.base}/api/requests`)).json()) as {
      items: Array<{ voted: boolean }>
    }
    expect(anonymous.items[0]!.voted).toBe(false)
  })

  test("removes a vote", async () => {
    const list = (await (await fetch(`${harness.base}/api/requests`)).json()) as {
      items: Array<{ id: number; votes: number }>
    }
    const id = list.items[0]!.id
    const before = list.items[0]!.votes
    const vote = await fetch(`${harness.base}/api/requests/${id}/vote`, { method: "PUT", headers: { origin: harness.base } })
    expect(((await vote.json()) as { votes: number }).votes).toBe(before + 1)
    const cookie = readCookie(vote, "axc_voter") ?? ""
    const removed = await fetch(`${harness.base}/api/requests/${id}/vote`, {
      method: "DELETE",
      headers: { origin: harness.base, cookie },
    })
    expect(removed.status).toBe(200)
    expect(await removed.json()).toEqual({ id, votes: before, voted: false })
    const persisted = (await (
      await fetch(`${harness.base}/api/requests`, { headers: { cookie } })
    ).json()) as { items: Array<{ votes: number; voted: boolean }> }
    expect(persisted.items[0]!.votes).toBe(before)
    expect(persisted.items[0]!.voted).toBe(false)
  })

  test("unknown vote target is 404", async () => {
    const response = await fetch(`${harness.base}/api/requests/9999/vote`, { method: "PUT", headers: { origin: harness.base } })
    expect(response.status).toBe(404)
  })

  test("rejects cross-origin submissions", async () => {
    const response = await postJson(`${harness.base}/api/requests`, submission(), { origin: "https://evil.example" })
    expect(response.status).toBe(403)
    const payload = (await response.json()) as { code: string }
    expect(payload.code).toBe("bad_origin")
  })
})

describe("authentication", () => {
  let harness: Harness

  beforeAll(async () => {
    harness = await startHarness()
    await createAdmin(harness.app.db, ADMIN_USER, ADMIN_PASSWORD)
  })

  afterAll(() => {
    harness.app.stop()
  })

  test("rejects bad credentials", async () => {
    const response = await postJson(`${harness.base}/api/auth/login`, { username: ADMIN_USER, password: "wrong-password-123" }, { origin: harness.base })
    expect(response.status).toBe(401)
    expect(await response.json()).toEqual({ error: "Invalid username or password", code: "invalid_credentials" })
  })

  test("logs in with a hardened cookie and exposes csrf", async () => {
    const response = await postJson(`${harness.base}/api/auth/login`, { username: ADMIN_USER, password: ADMIN_PASSWORD }, { origin: harness.base })
    expect(response.status).toBe(200)
    const payload = (await response.json()) as { admin: { username: string }; csrfToken: string }
    expect(payload.admin.username).toBe(ADMIN_USER)
    expect(payload.csrfToken.length).toBeGreaterThan(20)
    const raw = rawSetCookie(response, "axc_admin_session") ?? ""
    expect(raw).toContain("HttpOnly")
    expect(raw).toContain("SameSite=Strict")
    expect(raw).toContain("Path=/")
    expect(raw).toContain("Max-Age=43200")
    expect(raw).not.toContain("Secure")

    const cookie = readCookie(response, "axc_admin_session") ?? ""
    const session = await fetch(`${harness.base}/api/auth/session`, { headers: { cookie } })
    expect(session.status).toBe(200)
    const body = (await session.json()) as { authenticated: boolean; admin: { username: string }; csrfToken: string }
    expect(body.authenticated).toBe(true)
    expect(body.admin.username).toBe(ADMIN_USER)
    expect(body.csrfToken).toBe(payload.csrfToken)

    const anonymous = (await (await fetch(`${harness.base}/api/auth/session`)).json()) as { authenticated: boolean }
    expect(anonymous.authenticated).toBe(false)
  })
})

describe("login lockout", () => {
  let harness: Harness

  beforeAll(async () => {
    harness = await startHarness()
  })

  afterAll(() => {
    harness.app.stop()
  })

  test("locks out after five failures", async () => {
    for (let attempt = 0; attempt < 5; attempt += 1) {
      const response = await postJson(`${harness.base}/api/auth/login`, { username: "ghost", password: "nope-nope-nope" }, { origin: harness.base })
      expect(response.status).toBe(401)
    }
    const locked = await postJson(`${harness.base}/api/auth/login`, { username: "ghost", password: "nope-nope-nope" }, { origin: harness.base })
    expect(locked.status).toBe(429)
    const payload = (await locked.json()) as { code: string; retryAfterSeconds: number }
    expect(payload.code).toBe("locked")
    expect(payload.retryAfterSeconds).toBeGreaterThan(0)
  })
})

describe("admin panel", () => {
  let harness: Harness
  let cookie = ""
  let csrf = ""
  let requestId = 0

  beforeAll(async () => {
    harness = await startHarness()
    await createAdmin(harness.app.db, ADMIN_USER, ADMIN_PASSWORD)
    const created = await postJson(`${harness.base}/api/requests`, submission(), { origin: harness.base })
    const payload = (await created.json()) as { request: { id: number } }
    requestId = payload.request.id
    const login = await postJson(`${harness.base}/api/auth/login`, { username: ADMIN_USER, password: ADMIN_PASSWORD }, { origin: harness.base })
    cookie = readCookie(login, "axc_admin_session") ?? ""
    const body = (await login.json()) as { csrfToken: string }
    csrf = body.csrfToken
  })

  afterAll(() => {
    harness.app.stop()
  })

  test("requires authentication", async () => {
    const requests = await fetch(`${harness.base}/api/admin/requests`)
    const stats = await fetch(`${harness.base}/api/admin/stats`)
    const audit = await fetch(`${harness.base}/api/admin/audit`)
    const patch = await fetch(`${harness.base}/api/admin/requests/${requestId}`, {
      method: "PATCH",
      headers: { "content-type": "application/json", origin: harness.base },
      body: JSON.stringify({ status: "planned" }),
    })
    const remove = await fetch(`${harness.base}/api/admin/requests/${requestId}`, { method: "DELETE", headers: { origin: harness.base } })
    for (const response of [requests, stats, audit, patch, remove]) {
      expect(response.status).toBe(401)
      expect(await response.json()).toEqual({ error: "Unauthorized", code: "unauthorized" })
    }
  })

  test("requires a matching csrf token", async () => {
    const missing = await fetch(`${harness.base}/api/admin/requests/${requestId}`, {
      method: "PATCH",
      headers: { "content-type": "application/json", origin: harness.base, cookie },
      body: JSON.stringify({ status: "planned" }),
    })
    expect(missing.status).toBe(403)
    expect(((await missing.json()) as { code: string }).code).toBe("csrf")

    const wrong = await fetch(`${harness.base}/api/admin/requests/${requestId}`, {
      method: "PATCH",
      headers: { "content-type": "application/json", origin: harness.base, cookie, "x-csrf-token": "not-the-token" },
      body: JSON.stringify({ status: "planned" }),
    })
    expect(wrong.status).toBe(403)
    expect(((await wrong.json()) as { code: string }).code).toBe("csrf")
  })

  test("rejects a cross-origin admin mutation", async () => {
    const response = await fetch(`${harness.base}/api/admin/requests/${requestId}`, {
      method: "PATCH",
      headers: { "content-type": "application/json", origin: "https://evil.example", cookie, "x-csrf-token": csrf },
      body: JSON.stringify({ status: "planned" }),
    })
    expect(response.status).toBe(403)
    expect(((await response.json()) as { code: string }).code).toBe("bad_origin")
  })

  test("changes status and pins", async () => {
    const status = await fetch(`${harness.base}/api/admin/requests/${requestId}`, {
      method: "PATCH",
      headers: { "content-type": "application/json", origin: harness.base, cookie, "x-csrf-token": csrf },
      body: JSON.stringify({ status: "planned" }),
    })
    expect(status.status).toBe(200)
    const statusPayload = (await status.json()) as { request: { status: string; pinned: boolean } }
    expect(statusPayload.request.status).toBe("planned")

    const pinned = await fetch(`${harness.base}/api/admin/requests/${requestId}`, {
      method: "PATCH",
      headers: { "content-type": "application/json", origin: harness.base, cookie, "x-csrf-token": csrf },
      body: JSON.stringify({ pinned: true, title: "Dark mode for the docs site please" }),
    })
    expect(pinned.status).toBe(200)
    const pinnedPayload = (await pinned.json()) as { request: { pinned: boolean; title: string; status: string } }
    expect(pinnedPayload.request.pinned).toBe(true)
    expect(pinnedPayload.request.title).toBe("Dark mode for the docs site please")
    expect(pinnedPayload.request.status).toBe("planned")
  })

  test("rejects invalid patch values", async () => {
    const response = await fetch(`${harness.base}/api/admin/requests/${requestId}`, {
      method: "PATCH",
      headers: { "content-type": "application/json", origin: harness.base, cookie, "x-csrf-token": csrf },
      body: JSON.stringify({ status: "archived" }),
    })
    expect(response.status).toBe(400)
  })

  test("lists every status and reports counts", async () => {
    const response = await fetch(`${harness.base}/api/admin/requests`, { headers: { cookie } })
    expect(response.status).toBe(200)
    const payload = (await response.json()) as {
      items: Array<{ id: number; status: string }>
      total: number
      counts: { planned: number; all: number }
    }
    expect(payload.total).toBe(1)
    expect(payload.items[0]!.status).toBe("planned")
    expect(payload.counts.planned).toBe(1)
    expect(payload.counts.all).toBe(1)
  })

  test("records audit entries", async () => {
    const response = await fetch(`${harness.base}/api/admin/audit?limit=50`, { headers: { cookie } })
    expect(response.status).toBe(200)
    const payload = (await response.json()) as {
      items: Array<{ action: string; adminUsername: string; targetType: string; detail: string | null }>
    }
    const actions = payload.items.map((entry) => entry.action)
    expect(actions).toContain("auth.login")
    expect(actions).toContain("request.status")
    expect(actions).toContain("request.pin")
    expect(actions).toContain("request.update")
    for (const entry of payload.items) {
      expect(entry.adminUsername).toBe(ADMIN_USER)
      expect(entry.detail === null || typeof entry.detail === "string").toBe(true)
    }
  })

  test("reports stats", async () => {
    const response = await fetch(`${harness.base}/api/admin/stats`, { headers: { cookie } })
    expect(response.status).toBe(200)
    const payload = (await response.json()) as {
      requests: { all: number; planned: number }
      votes: number
      admins: number
      lastLoginAt: number | null
    }
    expect(payload.requests.all).toBe(1)
    expect(payload.requests.planned).toBe(1)
    expect(payload.votes).toBe(0)
    expect(payload.admins).toBe(1)
    expect(typeof payload.lastLoginAt).toBe("number")
  })

  test("deletes a request", async () => {
    const response = await fetch(`${harness.base}/api/admin/requests/${requestId}`, {
      method: "DELETE",
      headers: { origin: harness.base, cookie, "x-csrf-token": csrf },
    })
    expect(response.status).toBe(204)
    const list = (await (await fetch(`${harness.base}/api/admin/requests`, { headers: { cookie } })).json()) as { total: number }
    expect(list.total).toBe(0)
    const audit = (await (await fetch(`${harness.base}/api/admin/audit`, { headers: { cookie } })).json()) as {
      items: Array<{ action: string }>
    }
    expect(audit.items.map((entry) => entry.action)).toContain("request.delete")
  })

  test("logout revokes the session", async () => {
    const response = await fetch(`${harness.base}/api/auth/logout`, {
      method: "POST",
      headers: { origin: harness.base, cookie, "x-csrf-token": csrf },
    })
    expect(response.status).toBe(204)
    const session = (await (await fetch(`${harness.base}/api/auth/session`, { headers: { cookie } })).json()) as {
      authenticated: boolean
    }
    expect(session.authenticated).toBe(false)
    const admin = await fetch(`${harness.base}/api/admin/requests`, { headers: { cookie } })
    expect(admin.status).toBe(401)
  })
})
describe("protocol errors", () => {
  let harness: Harness

  beforeAll(async () => {
    harness = await startHarness()
  })

  afterAll(() => {
    harness.app.stop()
  })

  test("rejects non-json bodies", async () => {
    const wrongType = await fetch(`${harness.base}/api/requests`, {
      method: "POST",
      headers: { "content-type": "text/plain", origin: harness.base },
      body: "title=x",
    })
    expect(wrongType.status).toBe(415)
    const payload = (await wrongType.json()) as { code: string }
    expect(payload.code).toBe("unsupported_media_type")
  })

  test("rejects malformed json", async () => {
    const response = await fetch(`${harness.base}/api/requests`, {
      method: "POST",
      headers: { "content-type": "application/json", origin: harness.base },
      body: "{not json",
    })
    expect(response.status).toBe(400)
    expect(((await response.json()) as { code: string }).code).toBe("invalid_json")
  })

  test("rejects oversized bodies", async () => {
    const response = await fetch(`${harness.base}/api/requests`, {
      method: "POST",
      headers: { "content-type": "application/json", origin: harness.base },
      body: JSON.stringify({ title: submission().title, body: "x".repeat(70 * 1024) }),
    })
    expect(response.status).toBe(413)
  })

  test("answers wrong methods and unknown routes", async () => {
    const wrongMethod = await fetch(`${harness.base}/api/health`, { method: "PATCH" })
    expect(wrongMethod.status).toBe(405)
    expect(wrongMethod.headers.get("allow")).toContain("GET")
    const unknown = await fetch(`${harness.base}/api/nope`)
    expect(unknown.status).toBe(404)
    expect(((await unknown.json()) as { code: string }).code).toBe("not_found")
  })
})
