export * as RemoteFormat from "./format.js"

/**
 * Splits a reply into platform-sized messages without cutting a line in half.
 *
 * A tool report can be longer than a chat message allows, and dropping the tail would hide the part that matters. A
 * single line longer than the limit is cut where it must be, because there is nowhere better.
 */
export function split(text: string, limit: number) {
  if (text.length <= limit) return [text]
  const chunks: string[] = []
  let current = ""
  for (const line of text.split("\n")) {
    if (line.length > limit) {
      if (current !== "") chunks.push(current)
      current = ""
      for (let at = 0; at < line.length; at += limit) chunks.push(line.slice(at, at + limit))
      continue
    }
    const candidate = current === "" ? line : `${current}\n${line}`
    if (candidate.length > limit) {
      chunks.push(current)
      current = line
      continue
    }
    current = candidate
  }
  if (current !== "") chunks.push(current)
  return chunks
}

/** Trims a platform reply so a wall of output still fits one screenful of chat. */
export const clip = (text: string, limit: number) =>
  text.length <= limit ? text : `${text.slice(0, limit - 1).trimEnd()}\u2026`
