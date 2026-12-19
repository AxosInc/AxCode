import { chmodSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { randomBytes } from "node:crypto"
import { dirname, join, resolve } from "node:path"

export const SITE_ROOT = resolve(import.meta.dir, "..")

export type ConfigOverrides = {
  databasePath?: string
  staticDir?: string | null
  host?: string
  port?: number
  appSecret?: string
  trustProxy?: boolean
  cookieSecure?: boolean
  adminUser?: string | null
  adminPassword?: string | null
}

export type AppConfig = {
  databasePath: string
  dataDir: string
  staticDir: string | null
  host: string
  port: number
  appSecret: string
  trustProxy: boolean
  cookieSecure: boolean
  adminUser: string | null
  adminPassword: string | null
}

function envFlag(name: string): boolean {
  const value = process.env[name]
  if (value === undefined) return false
  const normalized = value.trim().toLowerCase()
  return normalized === "1" || normalized === "true"
}

function readOrCreateSecret(dataDir: string): string {
  const path = join(dataDir, "secret")
  if (existsSync(path)) {
    const existing = readFileSync(path, "utf8").trim()
    if (/^[0-9a-f]{64}$/.test(existing)) return existing
  }
  const secret = randomBytes(32).toString("hex")
  writeFileSync(path, secret + "\n", { mode: 0o600 })
  try {
    chmodSync(path, 0o600)
  } catch {
    /* Windows has no POSIX modes; the file is still created owner-only where the FS supports it */
  }
  return secret
}

export function resolveConfig(overrides: ConfigOverrides = {}): AppConfig {
  const databasePath = resolve(
    overrides.databasePath ?? process.env.DATABASE_PATH ?? join(SITE_ROOT, "data", "site.sqlite3"),
  )
  const dataDir = dirname(databasePath)
  mkdirSync(dataDir, { recursive: true })

  const staticDir =
    overrides.staticDir !== undefined
      ? overrides.staticDir
      : process.env.STATIC_DIR !== undefined && process.env.STATIC_DIR !== ""
        ? resolve(process.env.STATIC_DIR)
        : join(SITE_ROOT, "dist")

  const envSecret = process.env.APP_SECRET
  if (overrides.appSecret === undefined && envSecret !== undefined && envSecret.length < 32) {
    throw new Error("APP_SECRET must be at least 32 characters")
  }
  const appSecret = overrides.appSecret ?? envSecret ?? readOrCreateSecret(dataDir)
  if (appSecret.length < 32) throw new Error("APP_SECRET must be at least 32 characters")

  const port = overrides.port ?? Number.parseInt(process.env.PORT ?? "8787", 10)
  if (!Number.isInteger(port) || port < 0 || port > 65535) throw new Error("PORT must be an integer between 0 and 65535")

  const host = overrides.host ?? process.env.HOST ?? "127.0.0.1"
  const adminUser = overrides.adminUser ?? process.env.ADMIN_USER ?? null
  const adminPassword = overrides.adminPassword ?? process.env.ADMIN_PASSWORD ?? null

  return {
    databasePath,
    dataDir,
    staticDir,
    host,
    port,
    appSecret,
    trustProxy: overrides.trustProxy ?? envFlag("TRUST_PROXY"),
    cookieSecure: overrides.cookieSecure ?? envFlag("COOKIE_SECURE"),
    adminUser: adminUser === null || adminUser === "" ? null : adminUser,
    adminPassword: adminPassword === null || adminPassword === "" ? null : adminPassword,
  }
}
