import { randomBytes, scrypt, timingSafeEqual } from "node:crypto"
import type { Database } from "bun:sqlite"
import type { AppConfig } from "./config"
import {
  SESSION_ABSOLUTE_MS,
  SESSION_IDLE_MS,
  randomToken,
  sha256Hex,
} from "./security"
import type { SessionRow } from "./db"

const USERNAME_PATTERN = /^[a-z0-9_.-]{3,32}$/
const PASSWORD_MIN = 12
const PASSWORD_MAX = 256
const SCRYPT_N = 16384
const SCRYPT_R = 8
const SCRYPT_P = 1
const SCRYPT_KEYLEN = 64

export class AdminError extends Error {
  constructor(
    message: string,
    readonly code: string,
  ) {
    super(message)
    this.name = "AdminError"
  }
}

export type Admin = { id: number; username: string }

export function validateUsername(username: string): string {
  const normalized = username.trim().toLowerCase()
  if (!USERNAME_PATTERN.test(normalized)) {
    throw new AdminError("Username must be 3-32 characters of a-z, 0-9, _, . or -", "invalid_username")
  }
  return normalized
}

export function validatePassword(password: string): string {
  if (password.length < PASSWORD_MIN) {
    throw new AdminError(`Password must be at least ${PASSWORD_MIN} characters`, "invalid_password")
  }
  if (password.length > PASSWORD_MAX) {
    throw new AdminError(`Password must be at most ${PASSWORD_MAX} characters`, "invalid_password")
  }
  return password
}

function scryptHash(password: string): Promise<string> {
  const salt = randomBytes(16)
  return new Promise((resolve, reject) => {
    scrypt(password, salt, SCRYPT_KEYLEN, { N: SCRYPT_N, r: SCRYPT_R, p: SCRYPT_P }, (error, key) => {
      if (error) reject(error)
      else resolve(`scrypt$${salt.toString("hex")}$${key.toString("hex")}$${SCRYPT_N}$${SCRYPT_R}$${SCRYPT_P}`)
    })
  })
}

function scryptVerify(password: string, stored: string): Promise<boolean> {
  const parts = stored.split("$")
  if (parts.length !== 6 || parts[0] !== "scrypt") return Promise.resolve(false)
  const salt = Buffer.from(parts[1], "hex")
  const expected = Buffer.from(parts[2], "hex")
  const N = Number.parseInt(parts[3], 10)
  const r = Number.parseInt(parts[4], 10)
  const p = Number.parseInt(parts[5], 10)
  if (!Number.isInteger(N) || !Number.isInteger(r) || !Number.isInteger(p)) return Promise.resolve(false)
  return new Promise((resolve, reject) => {
    scrypt(password, salt, expected.length, { N, r, p }, (error, key) => {
      if (error) reject(error)
      else resolve(key.length === expected.length && timingSafeEqual(key, expected))
    })
  })
}

export async function hashPassword(password: string): Promise<string> {
  try {
    return await Bun.password.hash(password, { algorithm: "argon2id", memoryCost: 65536, timeCost: 3 })
  } catch {
    return scryptHash(password)
  }
}

export async function verifyPassword(password: string, stored: string): Promise<boolean> {
  if (stored.startsWith("scrypt$")) return scryptVerify(password, stored)
  try {
    return await Bun.password.verify(password, stored)
  } catch {
    return false
  }
}

export async function createAdmin(db: Database, username: string, password: string): Promise<Admin> {
  const normalized = validateUsername(username)
  validatePassword(password)
  const existing = db.query<{ id: number }, [string]>("SELECT id FROM admins WHERE username = ?").get(normalized)
  if (existing !== null) throw new AdminError("That admin already exists", "duplicate_username")
  const hash = await hashPassword(password)
  const now = Date.now()
  try {
    const result = db
      .query<never, [string, string, number]>("INSERT INTO admins (username, password_hash, created_at) VALUES (?, ?, ?)")
      .run(normalized, hash, now)
    const id = Number(result.lastInsertRowid)
    db.query<never, [string, string, string, string, string, number]>(
      "INSERT INTO audit_log (admin_username, action, target_type, target_id, detail, created_at) VALUES (?, ?, ?, ?, ?, ?)",
    ).run(normalized, "admin.create", "admin", String(id), null, now)
    return { id, username: normalized }
  } catch (error) {
    if (error instanceof Error && error.message.includes("UNIQUE")) {
      throw new AdminError("That admin already exists", "duplicate_username")
    }
    throw error
  }
}

export function listAdmins(db: Database): Admin[] {
  return db.query<Admin, []>("SELECT id, username FROM admins ORDER BY username ASC").all()
}

export function countAdmins(db: Database): number {
  const row = db.query<{ count: number }, []>("SELECT COUNT(*) AS count FROM admins").get()
  return row?.count ?? 0
}

export async function seedEnvAdmin(db: Database, config: AppConfig): Promise<void> {
  if (config.adminUser === null || config.adminPassword === null) return
  if (countAdmins(db) > 0) return
  try {
    await createAdmin(db, config.adminUser, config.adminPassword)
  } catch (error) {
    console.error("[admin] bootstrap admin was not created:", error instanceof Error ? error.message : error)
  }
}

export type Session = { id: number; adminId: number; username: string; csrfToken: string; expiresAt: number }

export function createSession(db: Database, adminId: number, now: number): { token: string; csrfToken: string; expiresAt: number } {
  const token = randomToken(32)
  const csrfToken = randomToken(32)
  const expiresAt = now + SESSION_IDLE_MS
  db.query<never, [string, number, string, number, number, number]>(
    "INSERT INTO sessions (token_hash, admin_id, csrf_token, created_at, last_seen_at, expires_at) VALUES (?, ?, ?, ?, ?, ?)",
  ).run(sha256Hex(token), adminId, csrfToken, now, now, expiresAt)
  return { token, csrfToken, expiresAt }
}

export function readSession(db: Database, token: string, now: number): Session | null {
  const hash = sha256Hex(token)
  const row = db
    .query<SessionRow, [string]>(
      `SELECT s.id, s.admin_id, s.csrf_token, s.created_at, s.last_seen_at, s.expires_at, a.username
       FROM sessions s JOIN admins a ON a.id = s.admin_id WHERE s.token_hash = ?`,
    )
    .get(hash)
  if (row === null) return null
  const absoluteExpiry = row.created_at + SESSION_ABSOLUTE_MS
  if (now >= row.expires_at || now >= absoluteExpiry) {
    db.query<never, [number]>("DELETE FROM sessions WHERE id = ?").run(row.id)
    return null
  }
  const expiresAt = Math.min(now + SESSION_IDLE_MS, absoluteExpiry)
  db.query<never, [number, number, number]>("UPDATE sessions SET last_seen_at = ?, expires_at = ? WHERE id = ?").run(
    now,
    expiresAt,
    row.id,
  )
  return { id: row.id, adminId: row.admin_id, username: row.username, csrfToken: row.csrf_token, expiresAt }
}

export function revokeSession(db: Database, token: string): void {
  db.query<never, [string]>("DELETE FROM sessions WHERE token_hash = ?").run(sha256Hex(token))
}

export function pruneSessions(db: Database, now: number): void {
  db.query<never, [number]>("DELETE FROM sessions WHERE expires_at <= ?").run(now)
}
