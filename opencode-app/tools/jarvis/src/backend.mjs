import { spawn, spawnSync } from "node:child_process"
import { existsSync } from "node:fs"
import path from "node:path"
import { findSidecarService } from "./config.mjs"

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

export function commandExists(cmd) {
  if (!cmd) return false
  if (path.isAbsolute(cmd) || cmd.includes("/") || cmd.includes("\\\\")) return existsSync(cmd)
  const probe = process.platform === "win32" ? spawnSync("where", [cmd], { windowsHide: true }) : spawnSync("which", [cmd], { windowsHide: true })
  return probe.status === 0
}

export function extractMessageText(message) {
  if (!message || typeof message !== "object") return ""
  if (typeof message.text === "string" && message.type !== "assistant") return message.text
  if (typeof message.content === "string") return message.content
  if (Array.isArray(message.content)) {
    const parts = message.content
      .filter((part) => part && typeof part === "object")
      .flatMap((part) => {
        if (part.type === "text" && typeof part.text === "string") return [part.text]
        if (part.type === "output_text" && typeof part.text === "string") return [part.text]
        return []
      })
    if (parts.length) return parts.join("\n").trim()
  }
  if (typeof message.text === "string") return message.text
  return ""
}

function messageError(message) {
  if (!message || typeof message !== "object") return undefined
  if (message.type === "assistant" && message.error) {
    const err = message.error
    return typeof err === "string" ? err : err.message || JSON.stringify(err)
  }
  if (message.type === "idle" && (message.outcome === "failed" || message.outcome === "error")) {
    const err = message.error
    if (!err) return "backend turn failed"
    return typeof err === "string" ? err : err.message || JSON.stringify(err)
  }
  return undefined
}

class SidecarBackend {
  constructor(config, service) {
    this.config = config
    this.service = service
    this.name = "sidecar"
    this.url = service.url
    this.password = service.password
    this.sessionId = undefined
  }

  describe() {
    return "sidecar " + this.url + (this.service.source ? " (" + this.service.source + ")" : "")
  }

  headers(extra = {}) {
    const auth = "Basic " + Buffer.from("opencode:" + (this.password || "")).toString("base64")
    return { Authorization: auth, ...extra }
  }

  async request(method, route, body, { timeoutMs = 30000 } = {}) {
    const headers = this.headers(body === undefined ? {} : { "Content-Type": "application/json" })
    const response = await fetch(this.url + route, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(timeoutMs),
    })
    const text = await response.text()
    let parsed
    if (text) {
      try {
        parsed = JSON.parse(text)
      } catch {
        parsed = text
      }
    }
    if (!response.ok) {
      const detail = typeof parsed === "string" ? parsed : parsed?.message || JSON.stringify(parsed)
      throw new Error(method + " " + route + " -> HTTP " + response.status + ": " + String(detail).slice(0, 400))
    }
    return parsed
  }

  async ensureSession() {
    if (this.sessionId) return this.sessionId
    const created = await this.request("POST", "/api/session", {
      title: "Jarvis voice session",
      agent: this.config.sidecar.agent,
    })
    const id = created?.data?.id
    if (!id) throw new Error("Sidecar did not return a session id from POST /api/session.")
    this.sessionId = id
    return id
  }

  async listMessages(sessionId, timeoutMs) {
    const response = await this.request("GET", "/api/session/" + encodeURIComponent(sessionId) + "/message", undefined, { timeoutMs })
    const data = response?.data
    return Array.isArray(data) ? data : []
  }

  async collectReply(sessionId, baseline, deadline) {
    let lastError
    while (Date.now() < deadline) {
      try {
        const remaining = Math.max(1000, deadline - Date.now())
        const messages = await this.listMessages(sessionId, Math.min(remaining, 20000))
        const fresh = messages.slice(baseline)
        for (const message of fresh) {
          if (message?.type === "assistant") {
            const error = messageError(message)
            if (error) throw new Error("Sidecar assistant error: " + error)
            const text = extractMessageText(message)
            if (text) return text
          }
          if (message?.type === "idle") {
            const error = messageError(message)
            if (error) throw new Error("Sidecar turn failed: " + error)
          }
        }
      } catch (error) {
        if (String(error?.message || error).includes("Sidecar assistant error")) throw error
        if (String(error?.message || error).includes("Sidecar turn failed")) throw error
        lastError = error
      }
      await sleep(350)
    }
    if (lastError) throw lastError
    throw new Error("Timed out waiting for the sidecar reply.")
  }

  async ask(prompt, { history = [] } = {}) {
    const sessionId = await this.ensureSession()
    const deadline = Date.now() + this.config.timeoutMs
    const before = await this.listMessages(sessionId, 20000)
    await this.request("POST", "/api/session/" + encodeURIComponent(sessionId) + "/prompt", { text: prompt }, { timeoutMs: 30000 })
    return this.collectReply(sessionId, before.length, deadline)
  }

  reset() {
    this.sessionId = undefined
  }
}

class OpenAIBackend {
  constructor(config) {
    this.config = config
    this.name = "openai"
  }

  describe() {
    return "openai-compatible " + this.config.llm.baseUrl + " model=" + this.config.llm.model
  }

  async ask(prompt, { history = [] } = {}) {
    const { baseUrl, key, model } = this.config.llm
    if (!key && baseUrl === "https://api.openai.com/v1") {
      throw new Error("No API key. Set JARVIS_LLM_API_KEY or point JARVIS_LLM_BASE_URL at a local endpoint.")
    }
    const messages = [
      { role: "system", content: this.config.systemPrompt },
      ...history.filter((m) => m.role === "user" || m.role === "assistant").map((m) => ({ role: m.role, content: m.content })),
      { role: "user", content: prompt },
    ]
    const headers = { "Content-Type": "application/json" }
    if (key) headers.Authorization = "Bearer " + key
    const response = await fetch(baseUrl + "/chat/completions", {
      method: "POST",
      headers,
      body: JSON.stringify({ model, messages, stream: false }),
      signal: AbortSignal.timeout(this.config.timeoutMs),
    })
    const text = await response.text()
    if (!response.ok) throw new Error("OpenAI-compatible backend failed: HTTP " + response.status + " " + text.slice(0, 400))
    let data
    try {
      data = JSON.parse(text)
    } catch {
      throw new Error("OpenAI-compatible backend returned non-JSON: " + text.slice(0, 200))
    }
    const content = data?.choices?.[0]?.message?.content
    const reply = Array.isArray(content)
      ? content.map((part) => (typeof part === "string" ? part : part?.text || "")).join("")
      : typeof content === "string"
        ? content
        : ""
    if (!reply.trim()) throw new Error("OpenAI-compatible backend returned an empty reply.")
    return reply.trim()
  }
}

function quoteWinArg(arg) {
  const value = String(arg)
  if (value === "") return '""'
  return '"' + value.replace(/"/g, '\\"') + '"'
}

function tokenizeTemplate(template) {
  const tokens = []
  const re = /"([^"]*)"|'([^']*)'|(\S+)/g
  let match
  while ((match = re.exec(template))) tokens.push(match[1] ?? match[2] ?? match[3])
  return tokens
}

class CliBackend {
  constructor(config) {
    this.config = config
    this.name = "cli"
  }

  describe() {
    return "cli " + this.config.cli.cmd
  }

  buildArgs(prompt) {
    const template = process.env.JARVIS_CLI_ARGS
    if (template) {
      if (template.trim().startsWith("[")) {
        return JSON.parse(template).map((token) => String(token).replaceAll("{prompt}", prompt))
      }
      return tokenizeTemplate(template).map((token) => token.replaceAll("{prompt}", prompt))
    }
    const args = ["run"]
    if (this.config.cli.agent) args.push("--agent", this.config.cli.agent)
    if (this.config.cli.model) args.push("--model", this.config.cli.model)
    args.push(prompt)
    return args
  }

  ask(prompt) {
    const { cmd } = this.config.cli
    const args = this.buildArgs(prompt)
    const deadline = this.config.timeoutMs
    const isWindows = process.platform === "win32"
    const directExe = isWindows && /\.(exe|com)$/i.test(cmd)
    const run = () =>
      new Promise((resolve, reject) => {
        let child
        if (isWindows && !directExe) {
          const line = [cmd, ...args].map(quoteWinArg).join(" ")
          child = spawn(process.env.ComSpec || "cmd.exe", ["/d", "/s", "/c", '"' + line + '"'], {
            windowsHide: true,
            windowsVerbatimArguments: true,
            stdio: ["ignore", "pipe", "pipe"],
          })
        } else {
          child = spawn(cmd, args, { windowsHide: true, stdio: ["ignore", "pipe", "pipe"] })
        }
        const stdout = []
        const stderr = []
        let bytes = 0
        const cap = 4 * 1024 * 1024
        const timer = setTimeout(() => {
          child.kill()
          reject(new Error("CLI backend timed out after " + deadline + "ms."))
        }, deadline)
        child.stdout.on("data", (chunk) => {
          if (bytes > cap) return
          bytes += chunk.length
          stdout.push(chunk)
        })
        child.stderr.on("data", (chunk) => {
          if (stderr.length < 200) stderr.push(chunk)
        })
        child.on("error", (error) => {
          clearTimeout(timer)
          reject(new Error("CLI backend could not start '" + cmd + "': " + error.message))
        })
        child.on("close", (code) => {
          clearTimeout(timer)
          const out = Buffer.concat(stdout).toString("utf8").trim()
          if (code !== 0) {
            const err = Buffer.concat(stderr).toString("utf8").trim()
            reject(new Error("CLI backend exited with code " + code + ": " + (err || out).slice(0, 400)))
            return
          }
          if (!out) {
            const err = Buffer.concat(stderr).toString("utf8").trim()
            reject(new Error("CLI backend returned no output." + (err ? " " + err.slice(0, 200) : "")))
            return
          }
          resolve(out)
        })
      })
    return run()
  }

  reset() {}
}

class EchoBackend {
  constructor() {
    this.name = "echo"
  }

  describe() {
    return "echo (offline deterministic reply)"
  }

  async ask(prompt) {
    if (/^ping[.!]?$/i.test(prompt.trim())) return "pong"
    return "Echo: " + prompt
  }

  reset() {}
}

export function resolveBackendName(config) {
  const requested = config.backend
  if (requested !== "auto") {
    if (!["sidecar", "openai", "cli", "echo"].includes(requested)) {
      throw new Error("Unknown backend '" + requested + "'. Use auto, sidecar, openai, cli, or echo.")
    }
    return requested
  }
  if (findSidecarService(config)) return "sidecar"
  if (commandExists(config.cli.cmd)) return "cli"
  if (config.llm.key || config.llm.baseUrl !== "https://api.openai.com/v1") return "openai"
  return "echo"
}

export function createBackend(config) {
  const name = resolveBackendName(config)
  if (name === "sidecar") {
    const service = findSidecarService(config)
    if (!service) {
      throw new Error("Sidecar backend selected but no service is configured. Set JARVIS_SIDECAR_URL and JARVIS_SIDECAR_PASSWORD, or JARVIS_SIDECAR_SERVICE_FILE (or AXCODE_DEV_PROFILE_DIR).")
    }
    return new SidecarBackend(config, service)
  }
  if (name === "openai") return new OpenAIBackend(config)
  if (name === "cli") return new CliBackend(config)
  return new EchoBackend()
}

export { SidecarBackend, OpenAIBackend, CliBackend, EchoBackend }
