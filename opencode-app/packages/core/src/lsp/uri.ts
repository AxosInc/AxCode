export * as LspUri from "./uri.js"

export function toFileUri(filePath: string) {
  const normalized = filePath.replace(/\\/g, "/")
  if (normalized.startsWith("//")) {
    const encoded = normalized
      .slice(2)
      .split("/")
      .map((segment) => encodeURIComponent(segment))
      .join("/")
    return `file://${encoded}`
  }
  const parts = normalized.split("/")
  const encoded = parts
    .map((segment, index) => (index === 0 && /^[A-Za-z]:$/.test(segment) ? segment : encodeURIComponent(segment)))
    .join("/")
  if (/^[A-Za-z]:/.test(normalized)) return `file:///${encoded}`
  return `file://${encoded.startsWith("/") ? "" : "/"}${encoded}`
}

export function fromFileUri(uri: string) {
  if (!uri.toLowerCase().startsWith("file://")) return uri
  const rest = uri.slice("file://".length)
  const decoded = rest
    .split("/")
    .map((segment) => {
      try {
        return decodeURIComponent(segment)
      } catch {
        return segment
      }
    })
    .join("/")
  if (/^\/[A-Za-z]:\//.test(decoded)) return decoded.slice(1).replace(/\//g, "\\")
  if (!decoded.startsWith("/")) return "\\\\" + decoded.replace(/\//g, "\\")
  return decoded
}
