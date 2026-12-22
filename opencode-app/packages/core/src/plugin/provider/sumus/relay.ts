import { randomBytes } from "node:crypto"

export type ChatContentPart = { type?: string; text?: string }
export type ChatToolCall = {
  id?: string
  type?: string
  function?: { name?: string; arguments?: string }
}
export type ChatMessage = {
  role: string
  content?: string | ChatContentPart[] | null
  name?: string
  tool_call_id?: string
  tool_calls?: ChatToolCall[]
}
export type ChatTool = {
  type?: string
  function?: { name?: string; description?: string; parameters?: unknown }
}

export type ParsedToolCall = { id: string; name: string; arguments: string }
export type ParsedReply = { content: string; toolCalls: ParsedToolCall[] }

export const RELAY_RULES =
  'You are a raw LLM backend for a coding agent. Do NOT use any of your own tools, memory, web, files, or sandboxes. ' +
  'Do NOT speak outside the JSON envelope. Translate the transcript exactly into the next assistant message. ' +
  'Reply with ONLY one JSON object: ' +
  '{"content":"<assistant text, empty string when calling tools>","tool_calls":[{"name":"<tool name>","arguments":{...}}]}. ' +
  'Omit tool_calls when replying with text. arguments must be a JSON object matching the tool schema. ' +
  'When the last transcript entry is a tool result, continue from it and produce the next assistant message. ' +
  'Never wrap the JSON in prose. Never mention being an agent or that you have tools of your own.'

export const TOOL_RESULT_LIMIT = 12_000
export const TRANSCRIPT_LIMIT = 160_000

export function contentText(content: ChatMessage["content"]): string {
  if (content == null) return ""
  if (typeof content === "string") return content
  return content
    .map((part) => (typeof part.text === "string" ? part.text : part.type === "image_url" ? "[image]" : ""))
    .filter(Boolean)
    .join("\n")
}

export function renderMessage(message: ChatMessage): string {
  const role = message.role === "developer" ? "system" : message.role
  if (role === "tool") {
    const id = message.tool_call_id ? " id=" + message.tool_call_id : ""
    return "[tool result" + id + "]\n" + clip(contentText(message.content), TOOL_RESULT_LIMIT)
  }
  if (role === "assistant") {
    const parts = []
    const text = contentText(message.content)
    if (text.trim()) parts.push(text)
    for (const call of message.tool_calls ?? []) {
      const name = call.function?.name ?? call.id ?? "tool"
      const args = call.function?.arguments ?? "{}"
      parts.push("[tool_call name=" + name + (call.id ? " id=" + call.id : "") + "] " + args)
    }
    return "assistant: " + (parts.join("\n") || "(empty)")
  }
  return role + ": " + contentText(message.content)
}

export function renderTools(tools: ChatTool[] | undefined): string {
  if (!tools?.length) return "(none)"
  return tools
    .map((tool) => {
      const fn = tool.function ?? {}
      const schema = fn.parameters === undefined ? "{}" : JSON.stringify(fn.parameters)
      return "- " + (fn.name ?? "tool") + ": " + clip(fn.description ?? "", 2000) + " | parameters: " + schema
    })
    .join("\n")
}

export function systemText(messages: ChatMessage[]) {
  return messages
    .filter((message) => message.role === "system" || message.role === "developer")
    .map((message) => contentText(message.content))
    .filter((text) => text.trim().length > 0)
    .join("\n\n")
}

export function buildInitialPrompt(input: { messages: ChatMessage[]; tools?: ChatTool[] }) {
  const system = systemText(input.messages)
  const transcript = input.messages
    .filter((message) => message.role !== "system" && message.role !== "developer")
    .map(renderMessage)
    .join("\n")
  return [
    RELAY_RULES,
    "",
    "[system]",
    clip(system || "(none)", TRANSCRIPT_LIMIT),
    "",
    "[tools]",
    clip(renderTools(input.tools), TRANSCRIPT_LIMIT),
    "",
    "[transcript]",
    clip(transcript, TRANSCRIPT_LIMIT),
    "",
    "Reply with ONLY the JSON object for the next assistant message.",
  ].join("\n")
}

export function buildDeltaPrompt(input: { messages: ChatMessage[]; tools?: ChatTool[]; toolsChanged?: boolean }) {
  const lines = input.messages.filter((message) => message.role !== "system" && message.role !== "developer").map(renderMessage)
  const parts = ["[transcript continues]"]
  if (input.toolsChanged) {
    parts.push("[tools]", clip(renderTools(input.tools), TRANSCRIPT_LIMIT))
  }
  parts.push(clip(lines.join("\n") || "[no new messages; regenerate the previous reply]", TRANSCRIPT_LIMIT))
  parts.push("Reply with ONLY the JSON object for the next assistant message. The envelope rules above still apply.")
  return parts.join("\n")
}

/** Incremental slice starts at the first non-system message; the assistant reply we produced is skipped because Sumus stored it. */
export function deltaMessages(messages: ChatMessage[], sent: number) {
  const nonSystem = messages.filter((message) => message.role !== "system" && message.role !== "developer")
  if (sent <= 0) return nonSystem
  if (nonSystem.length < sent) return undefined
  return nonSystem.slice(sent)
}

export function toolsFingerprint(tools: ChatTool[] | undefined) {
  if (!tools?.length) return "none"
  return JSON.stringify(
    tools.map((tool) => [tool.function?.name ?? "", tool.function?.description ?? "", tool.function?.parameters ?? null]),
  )
}

export function parseReply(raw: string): ParsedReply {
  const text = raw.trim()
  const parsed = decodeEnvelope(text)
  if (!parsed) return { content: text, toolCalls: [] }
  return normalizeEnvelope(parsed, text)
}

function decodeEnvelope(text: string): unknown {
  const candidate = stripFence(text)
  const direct = tryParse(candidate)
  if (direct !== undefined) return direct
  const start = candidate.indexOf("{")
  const end = candidate.lastIndexOf("}")
  if (start >= 0 && end > start) {
    const inner = tryParse(candidate.slice(start, end + 1))
    if (inner !== undefined) return inner
  }
  const arrayStart = candidate.indexOf("[")
  const arrayEnd = candidate.lastIndexOf("]")
  if (arrayStart >= 0 && arrayEnd > arrayStart) {
    const inner = tryParse(candidate.slice(arrayStart, arrayEnd + 1))
    if (inner !== undefined) return inner
  }
  return undefined
}

function stripFence(text: string) {
  const match = /^```(?:json)?\s*([\s\S]*?)\s*```$/i.exec(text)
  return match ? match[1].trim() : text
}

function tryParse(text: string): unknown {
  try {
    return JSON.parse(text)
  } catch {
    return undefined
  }
}

function normalizeEnvelope(parsed: unknown, fallback: string): ParsedReply {
  const candidates = Array.isArray(parsed) ? parsed : [parsed]
  const toolCalls: ParsedToolCall[] = []
  let content = ""
  for (const item of candidates) {
    if (!item || typeof item !== "object") continue
    const record = item as Record<string, unknown>
    if (typeof record.content === "string" && record.content.length > 0) content += record.content
    else if (typeof record.text === "string" && record.text.length > 0 && content.length === 0) content = record.text
    const calls = Array.isArray(record.tool_calls)
      ? record.tool_calls
      : record.tool_call || record.function_call
        ? [record.tool_call ?? record.function_call]
        : typeof record.name === "string" && record.arguments !== undefined
          ? [record]
          : []
    for (const call of calls) toolCalls.push(normalizeCall(call))
  }
  return { content, toolCalls: toolCalls.filter((call) => call.name.length > 0) }
}

function normalizeCall(raw: unknown): ParsedToolCall {
  const record = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {}
  const fn = record.function && typeof record.function === "object" ? (record.function as Record<string, unknown>) : undefined
  const name = stringValue(record.name) || stringValue(fn?.name) || ""
  const args = record.arguments ?? record.parameters ?? record.input ?? record.arguments_json ?? fn?.arguments ?? fn?.parameters
  const serialized = typeof args === "string" ? args : args === undefined ? "{}" : JSON.stringify(args)
  const id = stringValue(record.id) || "call_" + randomBytes(12).toString("hex")
  return { id, name, arguments: serialized }
}

function stringValue(value: unknown) {
  return typeof value === "string" ? value : ""
}

export function clip(text: string, limit: number) {
  if (text.length <= limit) return text
  const head = Math.floor(limit * 0.7)
  const tail = limit - head
  return text.slice(0, head) + "\n...[truncated " + (text.length - limit) + " chars]...\n" + text.slice(-tail)
}

export type Usage = { input: number; output: number; cacheRead: number; cacheWrite: number }

export function normalizeUsage(usage: Usage) {
  const prompt = usage.input + usage.cacheRead + usage.cacheWrite
  return {
    prompt_tokens: prompt,
    completion_tokens: usage.output,
    total_tokens: prompt + usage.output,
    prompt_tokens_details: { cached_tokens: usage.cacheRead, cache_write_tokens: usage.cacheWrite },
  }
}

export function completionId() {
  return "chatcmpl-" + randomBytes(12).toString("hex")
}

export function streamChunks(input: {
  id: string
  model: string
  reply: ParsedReply
  usage: Usage
  created?: number
}) {
  const created = input.created ?? Math.floor(Date.now() / 1000)
  const base = { id: input.id, object: "chat.completion.chunk", created, model: input.model }
  const frames: string[] = []
  const push = (payload: unknown) => frames.push("data: " + JSON.stringify(payload) + "\n\n")
  push({ ...base, choices: [{ index: 0, delta: { role: "assistant", content: "" }, finish_reason: null }] })
  if (input.reply.content) {
    push({ ...base, choices: [{ index: 0, delta: { content: input.reply.content }, finish_reason: null }] })
  }
  input.reply.toolCalls.forEach((call, index) => {
    push({
      ...base,
      choices: [
        {
          index: 0,
          delta: {
            tool_calls: [
              {
                index,
                id: call.id,
                type: "function",
                function: { name: call.name, arguments: call.arguments },
              },
            ],
          },
          finish_reason: null,
        },
      ],
    })
  })
  push({
    ...base,
    choices: [
      {
        index: 0,
        delta: {},
        finish_reason: input.reply.toolCalls.length > 0 ? "tool_calls" : "stop",
      },
    ],
  })
  push({ ...base, choices: [], usage: normalizeUsage(input.usage) })
  frames.push("data: [DONE]\n\n")
  return frames
}

export function completionResponse(input: { id: string; model: string; reply: ParsedReply; usage: Usage; created?: number }) {
  return {
    id: input.id,
    object: "chat.completion",
    created: input.created ?? Math.floor(Date.now() / 1000),
    model: input.model,
    choices: [
      {
        index: 0,
        message: {
          role: "assistant",
          content: input.reply.content || null,
          ...(input.reply.toolCalls.length > 0
            ? {
                tool_calls: input.reply.toolCalls.map((call) => ({
                  id: call.id,
                  type: "function",
                  function: { name: call.name, arguments: call.arguments },
                })),
              }
            : {}),
        },
        finish_reason: input.reply.toolCalls.length > 0 ? "tool_calls" : "stop",
      },
    ],
    usage: normalizeUsage(input.usage),
  }
}
