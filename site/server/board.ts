import type { Database, SQLQueryBindings } from "bun:sqlite"
import {
  STATUSES,
  toRequestDto,
  type AuditRow,
  type Counts,
  type RequestDto,
  type RequestRow,
  type Status,
} from "./db"
import { escapeLike } from "./validate"

const SELECT_COLUMNS = `r.id, r.title, r.body, r.author, r.status, r.pinned, r.created_at, r.updated_at,
  (SELECT COUNT(*) FROM votes v WHERE v.request_id = r.id) AS votes,
  EXISTS(SELECT 1 FROM votes v2 WHERE v2.request_id = r.id AND v2.voter = ?) AS voted`

const SEARCH_SQL = "(r.title LIKE ? ESCAPE '\\' OR r.body LIKE ? ESCAPE '\\' OR IFNULL(r.author, '') LIKE ? ESCAPE '\\')"

function searchParams(q: string): SQLQueryBindings[] {
  const pattern = `%${escapeLike(q)}%`
  return [pattern, pattern, pattern]
}

export type BoardFilter = { status: Status | "all"; q: string | null }

function filterClause(filter: BoardFilter): { sql: string; params: SQLQueryBindings[] } {
  const clauses: string[] = []
  const params: SQLQueryBindings[] = []
  if (filter.status !== "all") {
    clauses.push("r.status = ?")
    params.push(filter.status)
  }
  if (filter.q !== null) {
    clauses.push(SEARCH_SQL)
    params.push(...searchParams(filter.q))
  }
  return { sql: clauses.length === 0 ? "" : `WHERE ${clauses.join(" AND ")}`, params }
}

export function listRequests(
  db: Database,
  filter: BoardFilter,
  options: { sort: "top" | "new"; limit: number; offset: number; voter: string | null },
): { items: RequestDto[]; total: number } {
  const { sql, params } = filterClause(filter)
  const ordering =
    options.sort === "top" ? "votes DESC, r.created_at DESC, r.id DESC" : "r.created_at DESC, r.id DESC"
  const rows = db
    .query<RequestRow, SQLQueryBindings[]>(
      `SELECT ${SELECT_COLUMNS} FROM requests r ${sql} ORDER BY r.pinned DESC, ${ordering} LIMIT ? OFFSET ?`,
    )
    .all(options.voter ?? "", ...params, options.limit, options.offset)
  const totalRow = db
    .query<{ total: number }, SQLQueryBindings[]>(`SELECT COUNT(*) AS total FROM requests r ${sql}`)
    .get(...params)
  return { items: rows.map(toRequestDto), total: totalRow?.total ?? 0 }
}

export function countRequests(db: Database, filter: BoardFilter): Counts {
  const { sql, params } = filterClause({ status: "all", q: filter.q })
  const rows = db
    .query<{ status: string; count: number }, SQLQueryBindings[]>(
      `SELECT r.status AS status, COUNT(*) AS count FROM requests r ${sql} GROUP BY r.status`,
    )
    .all(...params)
  const counts: Counts = { open: 0, planned: 0, in_progress: 0, shipped: 0, declined: 0, all: 0 }
  for (const row of rows) {
    if (STATUSES.includes(row.status as Status)) counts[row.status as Status] = row.count
    counts.all += row.count
  }
  return counts
}

export function getRequest(db: Database, id: number, voter: string | null): RequestDto | null {
  const row = db
    .query<RequestRow, SQLQueryBindings[]>(`SELECT ${SELECT_COLUMNS} FROM requests r WHERE r.id = ?`)
    .get(voter ?? "", id)
  return row === null ? null : toRequestDto(row)
}

export function getRequestRow(db: Database, id: number): RequestRow | null {
  return db
    .query<RequestRow, [number]>(
      `SELECT r.id, r.title, r.body, r.author, r.status, r.pinned, r.created_at, r.updated_at, 0 AS votes, 0 AS voted
       FROM requests r WHERE r.id = ?`,
    )
    .get(id)
}

export function createRequest(
  db: Database,
  input: { title: string; body: string; author: string | null },
  now: number,
): RequestDto {
  const result = db
    .query<never, [string, string, string | null, number, number]>(
      "INSERT INTO requests (title, body, author, status, pinned, created_at, updated_at) VALUES (?, ?, ?, 'open', 0, ?, ?)",
    )
    .run(input.title, input.body, input.author, now, now)
  const id = Number(result.lastInsertRowid)
  const created = getRequest(db, id, null)
  if (created === null) throw new Error("request insert failed")
  return created
}

export function countVotes(db: Database, requestId: number): number {
  const row = db
    .query<{ count: number }, [number]>("SELECT COUNT(*) AS count FROM votes WHERE request_id = ?")
    .get(requestId)
  return row?.count ?? 0
}

export type AuditInput = {
  adminUsername: string
  action: string
  targetType: string
  targetId: string | number | null
  detail: string | null
}

export function writeAudit(db: Database, input: AuditInput, now: number): void {
  db.query<never, [string, string, string, string | null, string | null, number]>(
    "INSERT INTO audit_log (admin_username, action, target_type, target_id, detail, created_at) VALUES (?, ?, ?, ?, ?, ?)",
  ).run(
    input.adminUsername,
    input.action,
    input.targetType,
    input.targetId === null ? null : String(input.targetId),
    input.detail,
    now,
  )
}

export function listAudit(db: Database, limit: number) {
  const rows = db
    .query<AuditRow, [number]>(
      "SELECT id, admin_username, action, target_type, target_id, detail, created_at FROM audit_log ORDER BY created_at DESC, id DESC LIMIT ?",
    )
    .all(limit)
  return rows.map((row) => ({
    id: row.id,
    adminUsername: row.admin_username,
    action: row.action,
    targetType: row.target_type,
    targetId: row.target_id,
    detail: row.detail,
    createdAt: row.created_at,
  }))
}

export type Stats = {
  requests: Counts
  votes: number
  admins: number
  lastLoginAt: number | null
}

export function readStats(db: Database): Stats {
  const counts = countRequests(db, { status: "all", q: null })
  const votes = db.query<{ count: number }, []>("SELECT COUNT(*) AS count FROM votes").get()?.count ?? 0
  const admins = db.query<{ count: number }, []>("SELECT COUNT(*) AS count FROM admins").get()?.count ?? 0
  const lastLogin =
    db
      .query<{ at: number | null }, [string]>("SELECT MAX(created_at) AS at FROM audit_log WHERE action = ?")
      .get("auth.login")?.at ?? null
  return { requests: counts, votes, admins, lastLoginAt: lastLogin }
}
