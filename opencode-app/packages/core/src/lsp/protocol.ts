export * as LspProtocol from "./protocol.js"

export type JsonRpcId = string | number

export interface JsonRpcRequest {
  readonly jsonrpc: "2.0"
  readonly id: JsonRpcId
  readonly method: string
  readonly params?: unknown
}

export interface JsonRpcNotification {
  readonly jsonrpc: "2.0"
  readonly method: string
  readonly params?: unknown
}

export interface JsonRpcError {
  readonly code: number
  readonly message: string
  readonly data?: unknown
}

export interface JsonRpcResponse {
  readonly jsonrpc: "2.0"
  readonly id: JsonRpcId
  readonly result?: unknown
  readonly error?: JsonRpcError
}

export type JsonRpcMessage = JsonRpcRequest | JsonRpcNotification | JsonRpcResponse

export class ProtocolError extends Error {
  readonly code: string
  constructor(message: string, code = "invalid") {
    super(message)
    this.name = "LSP.ProtocolError"
    this.code = code
  }
}

export interface FramerOptions {
  readonly maxHeaderBytes?: number
  readonly maxFrameBytes?: number
}

export interface Framer {
  readonly push: (chunk: Uint8Array) => JsonRpcMessage[]
  readonly reset: () => void
  readonly buffered: () => number
}

const DEFAULT_MAX_HEADER_BYTES = 8 * 1024
const DEFAULT_MAX_FRAME_BYTES = 16 * 1024 * 1024
const encoder = new TextEncoder()
const headerDecoder = new TextDecoder("utf-8")
const bodyDecoder = new TextDecoder("utf-8", { fatal: true })

export function encodeMessage(message: JsonRpcMessage): Uint8Array {
  const body = encoder.encode(JSON.stringify(message))
  const header = encoder.encode(`Content-Length: ${body.byteLength}\r\n\r\n`)
  const frame = new Uint8Array(header.byteLength + body.byteLength)
  frame.set(header, 0)
  frame.set(body, header.byteLength)
  return frame
}

function concatBytes(parts: readonly Uint8Array[], total: number): Uint8Array {
  if (parts.length === 1) return parts[0]!
  const result = new Uint8Array(total)
  let offset = 0
  for (const part of parts) {
    result.set(part, offset)
    offset += part.byteLength
  }
  return result
}

function findHeaderEnd(bytes: Uint8Array, from: number): { index: number; length: number } | undefined {
  for (let index = from; index < bytes.byteLength; index++) {
    if (bytes[index] === 10 && bytes[index + 1] === 10) return { index, length: 2 }
    if (
      bytes[index] === 13 &&
      bytes[index + 1] === 10 &&
      bytes[index + 2] === 13 &&
      bytes[index + 3] === 10
    )
      return { index, length: 4 }
  }
  return undefined
}

function parseContentLength(header: Uint8Array): number {
  const text = headerDecoder.decode(header)
  let length: number | undefined
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim()
    if (line === "") continue
    const colon = line.indexOf(":")
    if (colon === -1) throw new ProtocolError("Malformed LSP header line", "header")
    const name = line.slice(0, colon).trim().toLowerCase()
    const value = line.slice(colon + 1).trim()
    if (name !== "content-length") continue
    if (!/^\d+$/.test(value)) throw new ProtocolError("Invalid Content-Length header", "header")
    const parsed = Number(value)
    if (!Number.isSafeInteger(parsed)) throw new ProtocolError("Invalid Content-Length header", "header")
    if (length !== undefined && length !== parsed) throw new ProtocolError("Conflicting Content-Length headers", "header")
    length = parsed
  }
  if (length === undefined) throw new ProtocolError("Missing Content-Length header", "header")
  return length
}

function parseBody(body: Uint8Array): JsonRpcMessage {
  let text: string
  try {
    text = bodyDecoder.decode(body)
  } catch {
    throw new ProtocolError("Invalid UTF-8 in JSON-RPC body", "body")
  }
  let value: unknown
  try {
    value = JSON.parse(text)
  } catch {
    throw new ProtocolError("Invalid JSON in JSON-RPC body", "body")
  }
  if (typeof value !== "object" || value === null || Array.isArray(value))
    throw new ProtocolError("JSON-RPC message must be an object", "body")
  const message = value as Record<string, unknown>
  if (message.jsonrpc !== "2.0") throw new ProtocolError("JSON-RPC message must use version 2.0", "body")
  if (typeof message.method === "string") {
    if (!("id" in message) || message.id === undefined) return message as unknown as JsonRpcNotification
    if (typeof message.id !== "string" && typeof message.id !== "number")
      throw new ProtocolError("JSON-RPC request id must be a string or number", "body")
    return message as unknown as JsonRpcRequest
  }
  if (typeof message.id !== "string" && typeof message.id !== "number")
    throw new ProtocolError("JSON-RPC response id must be a string or number", "body")
  if ("error" in message && message.error !== undefined) {
    const error = message.error
    if (typeof error !== "object" || error === null || Array.isArray(error))
      throw new ProtocolError("JSON-RPC error must be an object", "body")
    const detail = error as Record<string, unknown>
    if (typeof detail.code !== "number" || typeof detail.message !== "string")
      throw new ProtocolError("JSON-RPC error requires code and message", "body")
  }
  return message as unknown as JsonRpcResponse
}

export function createFramer(options: FramerOptions = {}): Framer {
  const maxHeaderBytes = options.maxHeaderBytes ?? DEFAULT_MAX_HEADER_BYTES
  const maxFrameBytes = options.maxFrameBytes ?? DEFAULT_MAX_FRAME_BYTES
  let pending = new Uint8Array(0)

  const reset = () => {
    pending = new Uint8Array(0)
  }

  const buffered = () => pending.byteLength

  const push = (chunk: Uint8Array): JsonRpcMessage[] => {
    const messages: JsonRpcMessage[] = []
    const data = pending.byteLength === 0 ? chunk : concatBytes([pending, chunk], pending.byteLength + chunk.byteLength)
    let offset = 0
    while (offset < data.byteLength) {
      const end = findHeaderEnd(data, offset)
      if (!end) {
        const remaining = data.byteLength - offset
        if (remaining > maxHeaderBytes) throw new ProtocolError("LSP header exceeds limit", "limit")
        pending = data.slice(offset)
        return messages
      }
      if (end.index - offset > maxHeaderBytes) throw new ProtocolError("LSP header exceeds limit", "limit")
      const length = parseContentLength(data.subarray(offset, end.index))
      if (length > maxFrameBytes) throw new ProtocolError("LSP frame exceeds limit", "limit")
      const bodyStart = end.index + end.length
      const bodyEnd = bodyStart + length
      if (data.byteLength < bodyEnd) {
        if (data.byteLength - offset > maxHeaderBytes + maxFrameBytes)
          throw new ProtocolError("LSP frame exceeds limit", "limit")
        pending = data.slice(offset)
        return messages
      }
      messages.push(parseBody(data.subarray(bodyStart, bodyEnd)))
      offset = bodyEnd
    }
    pending = new Uint8Array(0)
    return messages
  }

  return { push, reset, buffered }
}
