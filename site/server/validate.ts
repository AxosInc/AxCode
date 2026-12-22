import { HttpError } from "./http"
import { STATUSES, type Status } from "./db"

const CONTROL_ALL = /[\u0000-\u001f\u007f]/
const CONTROL_MULTILINE = /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/

const TITLE_MIN = 6
const TITLE_MAX = 120
const BODY_MIN = 20
const BODY_MAX = 4000
const AUTHOR_MAX = 60

function invalid(message: string): never {
  throw new HttpError(400, message, "invalid_input")
}

function requireString(value: unknown, field: string): string {
  if (typeof value !== "string") invalid(`${field} must be a string`)
  return value
}

export type Submission = { title: string; body: string; author: string | null }

export function validateSubmission(input: Record<string, unknown>): Submission {
  const rawTitle = requireString(input.title ?? "", "title").trim()
  if (CONTROL_ALL.test(rawTitle)) invalid("title contains control characters")
  if (rawTitle.length < TITLE_MIN) invalid(`title must be at least ${TITLE_MIN} characters`)
  if (rawTitle.length > TITLE_MAX) invalid(`title must be at most ${TITLE_MAX} characters`)

  const rawBody = requireString(input.body ?? "", "body").trim()
  if (CONTROL_MULTILINE.test(rawBody)) invalid("body contains control characters")
  if (rawBody.length < BODY_MIN) invalid(`body must be at least ${BODY_MIN} characters`)
  if (rawBody.length > BODY_MAX) invalid(`body must be at most ${BODY_MAX} characters`)

  let author: string | null = null
  if (input.author !== undefined && input.author !== null) {
    const rawAuthor = requireString(input.author, "author").trim()
    if (CONTROL_ALL.test(rawAuthor)) invalid("author contains control characters")
    if (rawAuthor.length > AUTHOR_MAX) invalid(`author must be at most ${AUTHOR_MAX} characters`)
    author = rawAuthor === "" ? null : rawAuthor
  }

  return { title: rawTitle, body: rawBody, author }
}

export type RequestPatch = {
  status?: Status
  pinned?: boolean
  title?: string
  body?: string
  author?: string | null
}

export function validatePatch(input: Record<string, unknown>): RequestPatch {
  const patch: RequestPatch = {}
  if (input.status !== undefined) {
    if (typeof input.status !== "string" || !STATUSES.includes(input.status as Status)) {
      invalid(`status must be one of ${STATUSES.join(", ")}`)
    }
    patch.status = input.status as Status
  }
  if (input.pinned !== undefined) {
    if (typeof input.pinned !== "boolean") invalid("pinned must be a boolean")
    patch.pinned = input.pinned
  }
  if (input.title !== undefined) {
    const title = requireString(input.title, "title").trim()
    if (CONTROL_ALL.test(title)) invalid("title contains control characters")
    if (title.length < TITLE_MIN) invalid(`title must be at least ${TITLE_MIN} characters`)
    if (title.length > TITLE_MAX) invalid(`title must be at most ${TITLE_MAX} characters`)
    patch.title = title
  }
  if (input.body !== undefined) {
    const body = requireString(input.body, "body").trim()
    if (CONTROL_MULTILINE.test(body)) invalid("body contains control characters")
    if (body.length < BODY_MIN) invalid(`body must be at least ${BODY_MIN} characters`)
    if (body.length > BODY_MAX) invalid(`body must be at most ${BODY_MAX} characters`)
    patch.body = body
  }
  if (input.author !== undefined) {
    if (input.author === null) {
      patch.author = null
    } else {
      const author = requireString(input.author, "author").trim()
      if (CONTROL_ALL.test(author)) invalid("author contains control characters")
      if (author.length > AUTHOR_MAX) invalid(`author must be at most ${AUTHOR_MAX} characters`)
      patch.author = author === "" ? null : author
    }
  }
  return patch
}

export function escapeLike(value: string): string {
  return value.replace(/[\\%_]/g, (character) => `\\${character}`)
}

function invalidParam(name: string): never {
  throw new HttpError(400, `Invalid query parameter: ${name}`, "invalid_params")
}

export type BoardQuery = {
  status: Status | "all"
  sort: "top" | "new"
  q: string | null
  limit: number
  offset: number
}

export function parseBoardQuery(url: URL): BoardQuery {
  const params = url.searchParams
  const statusParam = params.get("status") ?? "all"
  if (statusParam !== "all" && !STATUSES.includes(statusParam as Status)) invalidParam("status")
  const sortParam = params.get("sort") ?? "top"
  if (sortParam !== "top" && sortParam !== "new") invalidParam("sort")

  let q: string | null = null
  const rawQ = params.get("q")
  if (rawQ !== null) {
    const trimmed = rawQ.trim()
    if (CONTROL_ALL.test(trimmed)) invalidParam("q")
    if (trimmed.length > 120) invalidParam("q")
    q = trimmed === "" ? null : trimmed
  }

  const limit = parseBoundedInt(params.get("limit"), "limit", 1, 100, 50)
  const offset = parseBoundedInt(params.get("offset"), "offset", 0, Number.MAX_SAFE_INTEGER, 0)

  return { status: statusParam as Status | "all", sort: sortParam, q, limit, offset }
}

function parseBoundedInt(raw: string | null, name: string, min: number, max: number, fallback: number): number {
  if (raw === null) return fallback
  if (!/^\d+$/.test(raw)) invalidParam(name)
  const value = Number.parseInt(raw, 10)
  if (!Number.isFinite(value) || value < min || value > max) invalidParam(name)
  return value
}

export type AdminListQuery = { status: Status | "all"; q: string | null }

export function parseAdminListQuery(url: URL): AdminListQuery {
  const params = url.searchParams
  const statusParam = params.get("status") ?? "all"
  if (statusParam !== "all" && !STATUSES.includes(statusParam as Status)) invalidParam("status")
  let q: string | null = null
  const rawQ = params.get("q")
  if (rawQ !== null) {
    const trimmed = rawQ.trim()
    if (CONTROL_ALL.test(trimmed)) invalidParam("q")
    if (trimmed.length > 120) invalidParam("q")
    q = trimmed === "" ? null : trimmed
  }
  return { status: statusParam as Status | "all", q }
}

export function parseAuditLimit(url: URL): number {
  const raw = url.searchParams.get("limit")
  if (raw === null) return 100
  if (!/^\d+$/.test(raw)) invalidParam("limit")
  const value = Number.parseInt(raw, 10)
  if (!Number.isFinite(value) || value < 1 || value > 200) invalidParam("limit")
  return value
}

export function parseId(raw: string): number {
  if (!/^\d+$/.test(raw)) throw new HttpError(404, "Not found", "not_found")
  const value = Number.parseInt(raw, 10)
  if (!Number.isSafeInteger(value) || value <= 0) throw new HttpError(404, "Not found", "not_found")
  return value
}
