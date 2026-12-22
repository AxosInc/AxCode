import { createHash, createHmac, randomBytes, timingSafeEqual } from "node:crypto"
import type { Database } from "bun:sqlite"

export const SESSION_COOKIE = "axc_admin_session"
export const VOTER_COOKIE = "axc_voter"

export const SESSION_IDLE_MS = 30 * 60 * 1000
export const SESSION_ABSOLUTE_MS = 12 * 60 * 60 * 1000
export const SESSION_MAX_AGE_SECONDS = 43200
export const VOTER_MAX_AGE_SECONDS = 31536000

export const FAILURE_WINDOW_MS = 15 * 60 * 1000
export const MAX_FAILURES = 5
export const LOCK_MS = 15 * 60 * 1000

const UUID_V4 = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/

export function randomToken(bytes = 32): string {
  return randomBytes(bytes).toString("base64url")
}

export function sha256Hex(value: string): string {
  return createHash("sha256").update(value, "utf8").digest("hex")
}

export function hmacHex(secret: string, value: string): string {
  return createHmac("sha256", secret).update(value, "utf8").digest("hex")
}

export function hmacBase64Url(secret: string, value: string): string {
  return createHmac("sha256", secret).update(value, "utf8").digest("base64url")
}

export function safeEqual(left: string, right: string): boolean {
  const a = Buffer.from(left, "utf8")
  const b = Buffer.from(right, "utf8")
  if (a.length !== b.length) return false
  return timingSafeEqual(a, b)
}

export function hashIp(secret: string, ip: string): string {
  return hmacHex(secret, `ip:${ip}`)
}

export function signVoter(secret: string, uuid: string): string {
  return `${uuid}.${hmacBase64Url(secret, `voter:${uuid}`)}`
}

export function readVoter(secret: string, value: string | undefined): string | null {
  if (value === undefined) return null
  const separator = value.lastIndexOf(".")
  if (separator <= 0) return null
  const uuid = value.slice(0, separator)
  if (!UUID_V4.test(uuid)) return null
  const expected = hmacBase64Url(secret, `voter:${uuid}`)
  if (!safeEqual(expected, value.slice(separator + 1))) return null
  return uuid
}

export type CookieOptions = {
  maxAge?: number
  httpOnly?: boolean
  secure?: boolean
  sameSite?: "Strict" | "Lax" | "None"
  path?: string
}

export function serializeCookie(name: string, value: string, options: CookieOptions = {}): string {
  const parts = [`${name}=${value}`, `Path=${options.path ?? "/"}`]
  if (options.maxAge !== undefined) parts.push(`Max-Age=${Math.floor(options.maxAge)}`)
  if (options.httpOnly) parts.push("HttpOnly")
  if (options.secure) parts.push("Secure")
  if (options.sameSite !== undefined) parts.push(`SameSite=${options.sameSite}`)
  return parts.join("; ")
}

export function parseCookies(header: string | null): Map<string, string> {
  const jar = new Map<string, string>()
  if (header === null) return jar
  for (const chunk of header.split(";")) {
    const index = chunk.indexOf("=")
    if (index < 0) continue
    const name = chunk.slice(0, index).trim()
    if (name === "") continue
    let value = chunk.slice(index + 1).trim()
    if (value.startsWith('"') && value.endsWith('"') && value.length >= 2) value = value.slice(1, -1)
    jar.set(name, value)
  }
  return jar
}

const CSP = [
  "default-src 'self'",
  "script-src 'self'",
  "style-src 'self' https://fonts.googleapis.com",
  "font-src 'self' https://fonts.gstatic.com",
  "img-src 'self' data:",
  "connect-src 'self'",
  "frame-ancestors 'none'",
  "base-uri 'none'",
  "form-action 'self'",
  "object-src 'none'",
].join("; ")

const PERMISSIONS_POLICY = [
  "accelerometer=()",
  "camera=()",
  "geolocation=()",
  "gyroscope=()",
  "magnetometer=()",
  "microphone=()",
  "payment=()",
  "usb=()",
].join(", ")

export function securityHeaders(https: boolean): Record<string, string> {
  const headers: Record<string, string> = {
    "Content-Security-Policy": CSP,
    "X-Content-Type-Options": "nosniff",
    "X-Frame-Options": "DENY",
    "Referrer-Policy": "strict-origin-when-cross-origin",
    "Permissions-Policy": PERMISSIONS_POLICY,
    "Cross-Origin-Opener-Policy": "same-origin",
    "Cross-Origin-Resource-Policy": "same-origin",
    "X-Permitted-Cross-Domain-Policies": "none",
  }
  if (https) headers["Strict-Transport-Security"] = "max-age=31536000; includeSubDomains"
  return headers
}

type Bucket = { tokens: number; updatedAt: number }

export type LimitResult = { ok: true } | { ok: false; retryAfterSeconds: number }

export class TokenBucketLimiter {
  private readonly buckets = new Map<string, Bucket>()

  constructor(
    private readonly capacity: number,
    private readonly windowMs: number,
  ) {}

  take(key: string, now: number): LimitResult {
    const rate = this.capacity / this.windowMs
    let bucket = this.buckets.get(key)
    if (bucket === undefined) {
      bucket = { tokens: this.capacity, updatedAt: now }
      this.buckets.set(key, bucket)
    } else {
      const elapsed = Math.max(0, now - bucket.updatedAt)
      bucket.tokens = Math.min(this.capacity, bucket.tokens + elapsed * rate)
      bucket.updatedAt = now
    }
    if (bucket.tokens >= 1) {
      bucket.tokens -= 1
      return { ok: true }
    }
    const missing = 1 - bucket.tokens
    return { ok: false, retryAfterSeconds: Math.max(1, Math.ceil(missing / rate / 1000)) }
  }

  prune(now: number): void {
    for (const [key, bucket] of this.buckets) {
      if (bucket.tokens >= this.capacity && now - bucket.updatedAt > this.windowMs) this.buckets.delete(key)
    }
  }

  reset(): void {
    this.buckets.clear()
  }
}

export class LoginGuard {
  constructor(
    private readonly db: Database,
    private readonly secret: string,
  ) {}

  keyFor(ipHash: string, username: string): string {
    return hmacHex(this.secret, `login:${ipHash}:${username.trim().toLowerCase()}`)
  }

  isLocked(key: string, now: number): { locked: boolean; retryAfterSeconds: number } {
    const since = now - FAILURE_WINDOW_MS
    const row = this.db
      .query<{ count: number; newest: number | null }, [string, number]>(
        "SELECT COUNT(*) AS count, MAX(attempted_at) AS newest FROM login_attempts WHERE attempt_key = ? AND attempted_at >= ?",
      )
      .get(key, since)
    if (row === null || row.count < MAX_FAILURES || row.newest === null) {
      return { locked: false, retryAfterSeconds: 0 }
    }
    const unlockAt = row.newest + LOCK_MS
    if (unlockAt <= now) return { locked: false, retryAfterSeconds: 0 }
    return { locked: true, retryAfterSeconds: Math.max(1, Math.ceil((unlockAt - now) / 1000)) }
  }

  recordFailure(key: string, now: number): void {
    this.db
      .query<never, [string, number]>("INSERT INTO login_attempts (attempt_key, attempted_at) VALUES (?, ?)")
      .run(key, now)
  }

  clear(key: string): void {
    this.db.query<never, [string]>("DELETE FROM login_attempts WHERE attempt_key = ?").run(key)
  }

  prune(now: number): void {
    this.db
      .query<never, [number]>("DELETE FROM login_attempts WHERE attempted_at < ?")
      .run(now - FAILURE_WINDOW_MS - LOCK_MS)
  }
}
