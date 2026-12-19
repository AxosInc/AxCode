export class HttpError extends Error {
  constructor(
    readonly status: number,
    message: string,
    readonly code: string,
    readonly headers: Record<string, string> = {},
  ) {
    super(message)
    this.name = "HttpError"
  }
}

export const MAX_BODY_BYTES = 64 * 1024

export function json(body: unknown, status = 200, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
      ...headers,
    },
  })
}

export function noContent(headers: Record<string, string> = {}): Response {
  return new Response(null, { status: 204, headers: { "Cache-Control": "no-store", ...headers } })
}

export function errorResponse(status: number, message: string, code: string, headers: Record<string, string> = {}): Response {
  return json({ error: message, code }, status, headers)
}

export function ensureMethod(request: Request, allowed: readonly string[]): void {
  if (allowed.includes(request.method)) return
  throw new HttpError(405, "Method Not Allowed", "method_not_allowed", { Allow: allowed.join(", ") })
}

export function ensureJsonContentType(request: Request): void {
  const header = request.headers.get("content-type")
  if (header === null) throw new HttpError(415, "Unsupported Media Type", "unsupported_media_type")
  const media = header.split(";")[0]?.trim().toLowerCase()
  if (media !== "application/json") throw new HttpError(415, "Unsupported Media Type", "unsupported_media_type")
}

export async function readJsonObject(request: Request): Promise<Record<string, unknown>> {
  ensureJsonContentType(request)
  const declared = request.headers.get("content-length")
  if (declared !== null) {
    const size = Number.parseInt(declared, 10)
    if (Number.isFinite(size) && size > MAX_BODY_BYTES) {
      throw new HttpError(413, "Payload Too Large", "payload_too_large")
    }
  }
  const buffer = await request.arrayBuffer()
  if (buffer.byteLength > MAX_BODY_BYTES) throw new HttpError(413, "Payload Too Large", "payload_too_large")
  const text = new TextDecoder("utf-8", { fatal: false }).decode(buffer)
  if (text.trim() === "") throw new HttpError(400, "Invalid JSON body", "invalid_json")
  let parsed: unknown
  try {
    parsed = JSON.parse(text)
  } catch {
    throw new HttpError(400, "Invalid JSON body", "invalid_json")
  }
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    throw new HttpError(400, "Invalid JSON body", "invalid_json")
  }
  return parsed as Record<string, unknown>
}

export function ensureSameOrigin(request: Request, expectedOrigin: string): void {
  const origin = request.headers.get("origin")
  if (origin !== null && origin !== expectedOrigin) {
    throw new HttpError(403, "Cross-origin request rejected", "bad_origin")
  }
  const site = request.headers.get("sec-fetch-site")
  if (site !== null && site !== "same-origin" && site !== "none") {
    throw new HttpError(403, "Cross-origin request rejected", "bad_origin")
  }
}

export function applyHeaders(response: Response, headers: Record<string, string>): Response {
  for (const [key, value] of Object.entries(headers)) {
    if (!response.headers.has(key)) response.headers.set(key, value)
  }
  return response
}
