import { Database } from "bun:sqlite"

export const STATUSES = ["open", "planned", "in_progress", "shipped", "declined"] as const
export type Status = (typeof STATUSES)[number]

export type RequestRow = {
  id: number
  title: string
  body: string
  author: string | null
  status: string
  pinned: number
  votes: number
  voted: number
  created_at: number
  updated_at: number
}

export type RequestDto = {
  id: number
  title: string
  body: string
  author: string | null
  status: Status
  pinned: boolean
  votes: number
  voted: boolean
  createdAt: number
  updatedAt: number
}

export type Counts = {
  open: number
  planned: number
  in_progress: number
  shipped: number
  declined: number
  all: number
}

export type AdminRow = { id: number; username: string; password_hash: string; created_at: number }

export type SessionRow = {
  id: number
  admin_id: number
  csrf_token: string
  created_at: number
  last_seen_at: number
  expires_at: number
  username: string
}

export type AuditRow = {
  id: number
  admin_username: string
  action: string
  target_type: string
  target_id: string | null
  detail: string | null
  created_at: number
}

const SCHEMA = `
CREATE TABLE IF NOT EXISTS admins (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  username TEXT NOT NULL UNIQUE,
  password_hash TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  token_hash TEXT NOT NULL UNIQUE,
  admin_id INTEGER NOT NULL REFERENCES admins(id) ON DELETE CASCADE,
  csrf_token TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  last_seen_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sessions_admin ON sessions(admin_id);

CREATE TABLE IF NOT EXISTS requests (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  body TEXT NOT NULL,
  author TEXT,
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','planned','in_progress','shipped','declined')),
  pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0,1)),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_requests_status ON requests(status);
CREATE INDEX IF NOT EXISTS idx_requests_created ON requests(created_at DESC);

CREATE TABLE IF NOT EXISTS votes (
  request_id INTEGER NOT NULL REFERENCES requests(id) ON DELETE CASCADE,
  voter TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (request_id, voter)
);
CREATE INDEX IF NOT EXISTS idx_votes_voter ON votes(voter);

CREATE TABLE IF NOT EXISTS audit_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  admin_username TEXT NOT NULL,
  action TEXT NOT NULL,
  target_type TEXT NOT NULL,
  target_id TEXT,
  detail TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_audit_created ON audit_log(created_at DESC);

CREATE TABLE IF NOT EXISTS login_attempts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  attempt_key TEXT NOT NULL,
  attempted_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_login_attempts ON login_attempts(attempt_key, attempted_at);
`

export function openDatabase(path: string): Database {
  const db = new Database(path, { create: true })
  db.exec("PRAGMA journal_mode = WAL")
  db.exec("PRAGMA foreign_keys = ON")
  db.exec("PRAGMA busy_timeout = 5000")
  db.exec(SCHEMA)
  return db
}

export function toRequestDto(row: RequestRow): RequestDto {
  return {
    id: row.id,
    title: row.title,
    body: row.body,
    author: row.author,
    status: row.status as Status,
    pinned: row.pinned !== 0,
    votes: row.votes,
    voted: row.voted !== 0,
    createdAt: row.created_at,
    updatedAt: row.updated_at,
  }
}
