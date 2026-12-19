import { statSync } from "node:fs"
import { extname, isAbsolute, relative, resolve } from "node:path"
import { securityHeaders } from "./security"

const MIME: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".map": "application/json; charset=utf-8",
  ".txt": "text/plain; charset=utf-8",
  ".xml": "application/xml; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".gif": "image/gif",
  ".webp": "image/webp",
  ".avif": "image/avif",
  ".ico": "image/x-icon",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
  ".ttf": "font/ttf",
  ".otf": "font/otf",
  ".mp4": "video/mp4",
  ".webm": "video/webm",
  ".pdf": "application/pdf",
  ".webmanifest": "application/manifest+json",
}

const ASSET_CACHE = "public, max-age=31536000, immutable"
const HTML_CACHE = "no-cache"
const DEFAULT_CACHE = "public, max-age=600"

function errorPage(status: number, title: string, message: string, https: boolean): Response {
  const body = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${status} ${title}</title>
</head>
<body>
<main>
<h1>${status} ${title}</h1>
<p>${message}</p>
<p><a href="/">Back to the site</a></p>
</main>
</body>
</html>
`
  return new Response(body, {
    status,
    headers: {
      "Content-Type": "text/html; charset=utf-8",
      "Cache-Control": "no-store",
      ...securityHeaders(https),
    },
  })
}

export function notFoundPage(https = false): Response {
  return errorPage(404, "Not Found", "That page does not exist.", https)
}

export function methodNotAllowedPage(allow: string, https = false): Response {
  const response = errorPage(405, "Method Not Allowed", "That method is not allowed here.", https)
  response.headers.set("Allow", allow)
  return response
}

function cacheFor(pathname: string): string {
  if (pathname.startsWith("/assets/")) return ASSET_CACHE
  if (pathname.endsWith(".html") || pathname === "/") return HTML_CACHE
  return DEFAULT_CACHE
}

function isFile(path: string): boolean {
  try {
    return statSync(path).isFile()
  } catch {
    return false
  }
}

export async function serveStatic(request: Request, root: string, https: boolean): Promise<Response> {
  if (request.method !== "GET" && request.method !== "HEAD") {
    return methodNotAllowedPage("GET, HEAD", https)
  }

  let pathname: string
  try {
    pathname = decodeURIComponent(new URL(request.url).pathname)
  } catch {
    return errorPage(400, "Bad Request", "Malformed path.", https)
  }

  if (pathname.includes("\u0000") || pathname.includes("\\")) {
    return notFoundPage(https)
  }

  const relativePath = pathname.replace(/^\/+/, "")
  const resolvedRoot = resolve(root)
  let target = resolve(resolvedRoot, relativePath === "" ? "index.html" : relativePath)
  const rel = relative(resolvedRoot, target)
  if (rel !== "" && (rel.startsWith("..") || isAbsolute(rel))) {
    return notFoundPage(https)
  }

  if (!isFile(target) && extname(target) === "") {
    const htmlCandidate = `${target}.html`
    if (isFile(htmlCandidate)) target = htmlCandidate
  }
  if (!isFile(target)) {
    return notFoundPage(https)
  }

  const headers: Record<string, string> = {
    "Content-Type": MIME[extname(target).toLowerCase()] ?? "application/octet-stream",
    "Cache-Control": cacheFor(pathname),
    ...securityHeaders(https),
  }

  if (request.method === "HEAD") {
    const size = statSync(target).size
    return new Response(null, { status: 200, headers: { ...headers, "Content-Length": String(size) } })
  }

  return new Response(Bun.file(target), { headers })
}
