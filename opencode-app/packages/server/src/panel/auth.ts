export * as PanelAuth from "./auth.js"

import { createHmac, timingSafeEqual } from "node:crypto"

export const COOKIE = "axcode_panel"

/** The cookie value for a PIN. Rotating the PIN, or the server password, invalidates every issued cookie. */
export function token(secret: string, pin: string) {
  return createHmac("sha256", secret).update(`panel:${pin}`).digest("base64url")
}

/** Compares two strings without leaking their common prefix length through timing. */
export function constantTimeEqual(a: string, b: string) {
  const left = Buffer.from(a)
  const right = Buffer.from(b)
  if (left.length !== right.length) return false
  return timingSafeEqual(left, right)
}

export function cookieValue(header: string | null | undefined) {
  for (const entry of (header ?? "").split(";")) {
    const [name, ...rest] = entry.trim().split("=")
    if (name === COOKIE) return rest.join("=")
  }
  return undefined
}

/**
 * Failed-attempt limiter, per client address. It is in memory on purpose: the panel is one process, and a restart
 * clearing it is fine because a restart also invalidates nothing else.
 */
export function createLimiter(options: { readonly limit: number; readonly windowMillis: number; readonly now?: () => number }) {
  const now = options.now ?? (() => Date.now())
  const attempts = new Map<string, { count: number; resetAt: number }>()
  return {
    /** True when this address may try. A successful attempt does not reset the count until the window ends. */
    allow(key: string) {
      const current = attempts.get(key)
      const at = now()
      if (current === undefined || current.resetAt <= at) {
        attempts.set(key, { count: 1, resetAt: at + options.windowMillis })
        return true
      }
      if (current.count >= options.limit) return false
      current.count += 1
      return true
    },
    reset(key: string) {
      attempts.delete(key)
    },
    /** Milliseconds until the window opens again, for a `retry-after` header. */
    retryAfter(key: string) {
      const current = attempts.get(key)
      if (current === undefined) return 0
      return Math.max(0, current.resetAt - now())
    },
  }
}

export type Limiter = ReturnType<typeof createLimiter>

export interface Guard {
  /** Whether the request carries a valid panel cookie. */
  readonly authorized: (cookie: string | undefined) => boolean
  /** The `set-cookie` value for a successful login, or `undefined` when the PIN is wrong. */
  readonly login: (pin: string) => string | undefined
  readonly clear: string
}

export function createGuard(options: { readonly secret: string; readonly pin: () => string | undefined; readonly secure: boolean }) {
  const expected = () => {
    const pin = options.pin()
    return pin === undefined ? undefined : token(options.secret, pin)
  }
  const attributes = `Path=/; HttpOnly; SameSite=Lax${options.secure ? "; Secure" : ""}`
  return {
    authorized: (cookie) => {
      const value = expected()
      return value !== undefined && cookie !== undefined && constantTimeEqual(cookie, value)
    },
    login: (pin) => {
      const current = options.pin()
      if (current === undefined || !constantTimeEqual(pin, current)) return undefined
      return `${COOKIE}=${token(options.secret, current)}; ${attributes}`
    },
    clear: `${COOKIE}=; ${attributes}; Max-Age=0`,
  } satisfies Guard
}
