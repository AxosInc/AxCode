import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"
import path from "node:path"

const STORE_FILE = "sessions.json"
const MAX_SESSIONS = 50
const ID_ALPHABET = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"

function storePath(stateDir) {
  return path.join(stateDir, STORE_FILE)
}

export function readSessions(stateDir) {
  if (!stateDir) return {}
  const file = storePath(stateDir)
  if (!existsSync(file)) return {}
  try {
    const parsed = JSON.parse(readFileSync(file, "utf8"))
    return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : {}
  } catch {
    return {}
  }
}

function persist(stateDir, store) {
  mkdirSync(stateDir, { recursive: true })
  const entries = Object.entries(store)
    .sort((a, b) => Number(b[1]?.updatedAt || 0) - Number(a[1]?.updatedAt || 0))
    .slice(0, MAX_SESSIONS)
  writeFileSync(storePath(stateDir), JSON.stringify(Object.fromEntries(entries), null, 2))
}

export function getSessionId(stateDir, key) {
  const entry = readSessions(stateDir)[key]
  if (typeof entry === "string") return entry
  return entry && typeof entry.id === "string" ? entry.id : undefined
}

export function setSessionId(stateDir, key, id) {
  if (!stateDir || !key || !id) return
  const store = readSessions(stateDir)
  store[key] = { id, updatedAt: Date.now() }
  persist(stateDir, store)
}

export function clearSessionId(stateDir, key) {
  if (!stateDir || !key) return
  const store = readSessions(stateDir)
  if (!(key in store)) return
  delete store[key]
  persist(stateDir, store)
}

// Matches the sidecar/CLI Session.ID shape: "ses_" plus 26 base62 characters.
export function newSessionId() {
  const bytes = crypto.getRandomValues(new Uint8Array(14))
  const time = Date.now().toString(16).padStart(12, "0").slice(-12)
  const tail = Array.from(bytes, (byte) => ID_ALPHABET[byte % ID_ALPHABET.length]).join("")
  return "ses_" + time + tail
}
