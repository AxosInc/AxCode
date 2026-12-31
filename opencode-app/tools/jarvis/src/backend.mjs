import { spawn, spawnSync } from "node:child_process"
import { existsSync } from "node:fs"
import path from "node:path"
import { findSidecarService } from "./config.mjs"
import { clearSessionId, getSessionId, newSessionId, setSessionId } from "./sessions.mjs"

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

export function commandExists(cmd) {
  if (!cmd) return false
  if (path.isAbsolute(cmd) || cmd.includes("/") || cmd.includes("\\")) return existsSync(cmd)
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

export function parseModelRef(value) {
  const text = String(value ?? "").trim()
  if (!text) return undefined
  const hash = text.indexOf("#")
  const base = hash >= 0 ? text.slice(0, hash) : text
  const variant = hash >= 0 ? text.slice(hash + 1) : ""
  const slash = base.indexOf("/")
  if (slash <= 0 || slash === base.length - 1) {
    return { ref: base, id: base, providerID: "", variant: variant || undefined }
  }
  return {
    ref: base,
    providerID: base.slice(0, slash),
    id: base.slice(slash + 1),
    variant: variant || undefined,
  }
}

export function normalizeThinking(value) {
  const text = String(value ?? "").trim().toLowerCase()
  if (!text || text === "auto" || text === "default" || text === "off" || text === "none") return ""
  return text.replace(/[^a-z0-9._-]/g, "").slice(0, 32)
}

export function modelWithThinking(ref, thinking) {
  const base = String(ref ?? "").trim().split("#")[0]
  if (!base) return ""
  const level = normalizeThinking(thinking) || normalizeThinking(String(ref ?? "").split("#")[1] || "")
  return level ? base + "#" + level : base
}

export function modelSelection(config) {
  const parsed = parseModelRef(config.modelRef)
  if (!parsed || !parsed.providerID || !parsed.id) return undefined
  const variant = normalizeThinking(config.thinkingLevel) || parsed.variant
  return {
    providerID: parsed.providerID,
    id: parsed.id,
    ...(variant ? { variant } : {}),
  }
}

function modelKey(selection) {
  if (!selection) return ""
  return selection.providerID + "/" + selection.id + (selection.variant ? "#" + selection.variant : "")
}

function normalizeModelList(payload, providers = []) {
  const rawModels = Array.isArray(payload?.data) ? payload.data : Array.isArray(payload) ? payload : []
  const providerNames = new Map()
  const providerList = Array.isArray(providers?.data) ? providers.data : Array.isArray(providers) ? providers : []
  for (const provider of providerList) {
    if (!provider || typeof provider !== "object") continue
    if (typeof provider.id === "string") providerNames.set(provider.id, typeof provider.name === "string" ? provider.name : provider.id)
  }
  const models = []
  for (const model of rawModels) {
    if (!model || typeof model !== "object") continue
    const providerID = String(model.providerID || model.provider || "")
    const id = String(model.id || model.modelID || "")
    if (!providerID || !id) continue
    if (model.enabled === false) continue
    const type = String(model.type || "chat")
    if (type !== "chat") continue
    const variants = Array.isArray(model.variants)
      ? model.variants
          .map((variant) => (typeof variant === "string" ? variant : variant && typeof variant === "object" ? variant.id : ""))
          .filter((variant) => typeof variant === "string" && variant.length > 0)
      : []
    const limit = model.limit && typeof model.limit === "object" ? model.limit : {}
    models.push({
      ref: providerID + "/" + id,
      id,
      providerID,
      name: typeof model.name === "string" ? model.name : id,
      providerName: providerNames.get(providerID) || providerID,
      variants,
      context: Number.isFinite(limit.context) ? limit.context : undefined,
      status: typeof model.status === "string" ? model.status : undefined,
      free: Array.isArray(model.cost) && model.cost.every((entry) => Number(entry?.input ?? 0) === 0 && Number(entry?.output ?? 0) === 0),
    })
  }
  models.sort((a, b) => a.providerName.localeCompare(b.providerName) || a.name.localeCompare(b.name))
  const providersOut = providerList
    .filter((provider) => provider && typeof provider === "object" && typeof provider.id === "string")
    .map((provider) => ({
      id: provider.id,
      name: typeof provider.name === "string" ? provider.name : provider.id,
      activation: provider.activation,
    }))
  return { models, providers: providersOut }
}

class SidecarBackend {
  constructor(config, service) {
    this.config = config
    this.service = service
    this.name = "sidecar"
    this.url = service.url
    this.password = service.password
    this.sessionKey = "sidecar:" + this.url
    this.sessionId = getSessionId(config.stateDir, this.sessionKey)
    this.sessionVerified = false
    this.sessionModelKey = ""
    this.instructionsKey = "jarvis"
    this.instructionsApplied = ""
    this.instructionsSession = undefined
    this.instructionsUnsupported = false
  }

  describe() {
    const selection = modelSelection(this.config)
    const model = selection ? modelKey(selection) : ""
    const session = this.sessionId ? " session=" + this.sessionId : ""
    return "sidecar " + this.url + (model ? " model=" + model : "") + session + (this.service.source ? " (" + this.service.source + ")" : "")
  }

  sessionInfo() {
    return { id: this.sessionId || undefined, key: this.sessionKey, persistent: true, mode: "sidecar" }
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

  async sessionExists(id) {
    try {
      await this.request("GET", "/api/session/" + encodeURIComponent(id), undefined, { timeoutMs: 10000 })
      return true
    } catch (error) {
      // A persisted session that was deleted server-side is recreated; network errors surface on the next call.
      if (/-> HTTP 404\b/.test(String(error?.message || error))) return false
      return true
    }
  }

  async ensureSession() {
    if (this.sessionId) {
      if (this.sessionVerified) return this.sessionId
      if (await this.sessionExists(this.sessionId)) {
        this.sessionVerified = true
        return this.sessionId
      }
      this.sessionId = undefined
      this.sessionModelKey = ""
      this.instructionsApplied = ""
      this.instructionsSession = undefined
      clearSessionId(this.config.stateDir, this.sessionKey)
    }
    const selection = modelSelection(this.config)
    const payload = {
      title: "Jarvis voice session",
      agent: this.config.sidecar.agent,
    }
    if (selection) payload.model = selection
    const created = await this.request("POST", "/api/session", payload)
    const id = created?.data?.id
    if (!id) throw new Error("Sidecar did not return a session id from POST /api/session.")
    this.sessionId = id
    this.sessionVerified = true
    this.sessionModelKey = selection ? modelKey(selection) : ""
    this.instructionsApplied = ""
    this.instructionsSession = undefined
    setSessionId(this.config.stateDir, this.sessionKey, id)
    return id
  }

  async applyInstructions(sessionId) {
    if (this.instructionsUnsupported) return
    const text = String(this.config.systemPrompt ?? "").trim()
    if (this.instructionsSession === sessionId && this.instructionsApplied === text) return
    const route =
      "/api/experimental/session/" +
      encodeURIComponent(sessionId) +
      "/instructions/entries/" +
      this.instructionsKey
    try {
      if (text) {
        await this.request("PUT", route, { value: text }, { timeoutMs: 15000 })
      } else if (this.instructionsApplied) {
        await this.request("DELETE", route, undefined, { timeoutMs: 15000 })
      }
      this.instructionsApplied = text
      this.instructionsSession = sessionId
    } catch (error) {
      const message = String(error?.message || error)
      if (/-> HTTP (404|405|501)\b/.test(message)) {
        this.instructionsUnsupported = true
        return
      }
      throw error
    }
  }

  async applyModel(sessionId) {
    const selection = modelSelection(this.config)
    if (!selection) return
    const desired = modelKey(selection)
    if (desired === this.sessionModelKey) return
    await this.request("POST", "/api/session/" + encodeURIComponent(sessionId) + "/model", { model: selection }, { timeoutMs: 30000 })
    this.sessionModelKey = desired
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
    await this.applyModel(sessionId)
    await this.applyInstructions(sessionId)
    const deadline = Date.now() + this.config.timeoutMs
    const before = await this.listMessages(sessionId, 20000)
    const selection = modelSelection(this.config)
    const payload = { text: prompt }
    if (selection) payload.model = selection
    await this.request("POST", "/api/session/" + encodeURIComponent(sessionId) + "/prompt", payload, { timeoutMs: 30000 })
    return this.collectReply(sessionId, before.length, deadline)
  }

  async listModels() {
    const [modelsResponse, providersResponse] = await Promise.all([
      this.request("GET", "/api/model", undefined, { timeoutMs: 15000 }),
      this.request("GET", "/api/provider", undefined, { timeoutMs: 15000 }).catch(() => ({ data: [] })),
    ])
    return normalizeModelList(modelsResponse, providersResponse)
  }

  reset() {
    const id = this.sessionId
    this.sessionId = undefined
    this.sessionVerified = false
    this.sessionModelKey = ""
    this.instructionsApplied = ""
    this.instructionsSession = undefined
    clearSessionId(this.config.stateDir, this.sessionKey)
    if (id) {
      fetch(this.url + "/api/session/" + encodeURIComponent(id), {
        method: "DELETE",
        headers: this.headers(),
        signal: AbortSignal.timeout(5000),
      }).catch(() => {})
    }
  }
}

class OpenAIBackend {
  constructor(config) {
    this.config = config
    this.name = "openai"
  }

  modelName() {
    return String(this.config.modelRef || this.config.llm.model || "").trim()
  }

  describe() {
    return "openai-compatible " + this.config.llm.baseUrl + " model=" + this.modelName() + (normalizeThinking(this.config.thinkingLevel) ? " thinking=" + normalizeThinking(this.config.thinkingLevel) : "")
  }

  authHeaders(extra = {}) {
    const headers = { ...extra }
    if (this.config.llm.key) headers.Authorization = "Bearer " + this.config.llm.key
    return headers
  }

  async ask(prompt, { history = [] } = {}) {
    const { baseUrl, key, model } = this.config.llm
    if (!key && baseUrl === "https://api.openai.com/v1") {
      throw new Error("No API key. Set JARVIS_LLM_API_KEY or point JARVIS_LLM_BASE_URL at a local endpoint.")
    }
    const system = String(this.config.systemPrompt ?? "").trim()
    const messages = [
      ...(system ? [{ role: "system", content: system }] : []),
      ...history.filter((m) => m.role === "user" || m.role === "assistant").map((m) => ({ role: m.role, content: m.content })),
      { role: "user", content: prompt },
    ]
    const body = { model: this.modelName() || model, messages, stream: false }
    const thinking = normalizeThinking(this.config.thinkingLevel)
    if (thinking) body.reasoning_effort = thinking
    const response = await fetch(baseUrl + "/chat/completions", {
      method: "POST",
      headers: this.authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(body),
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

  sessionInfo() {
    return { id: undefined, key: undefined, persistent: false, mode: "local-history" }
  }

  async listModels() {
    const response = await fetch(this.config.llm.baseUrl + "/models", {
      method: "GET",
      headers: this.authHeaders(),
      signal: AbortSignal.timeout(15000),
    })
    const text = await response.text()
    if (!response.ok) throw new Error("GET /models -> HTTP " + response.status + ": " + text.slice(0, 200))
    let parsed
    try {
      parsed = JSON.parse(text)
    } catch {
      throw new Error("Model catalog returned non-JSON.")
    }
    const raw = Array.isArray(parsed?.data) ? parsed.data : Array.isArray(parsed) ? parsed : []
    const models = raw
      .map((entry) => {
        if (typeof entry === "string") return entry
        return entry && typeof entry === "object" ? String(entry.id || entry.name || "") : ""
      })
      .filter(Boolean)
      .sort()
      .map((id) => ({
        ref: id,
        id,
        providerID: "openai",
        name: id,
        providerName: "OpenAI-compatible",
        variants: [],
        context: undefined,
        free: undefined,
      }))
    return { models, providers: [{ id: "openai", name: "OpenAI-compatible" }] }
  }

  reset() {}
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
    this.sessionKey = "cli:" + config.cli.cmd + ":" + (config.cli.agent || "")
    this.sessionId = getSessionId(config.stateDir, this.sessionKey)
  }

  ensureSessionId() {
    if (!this.sessionId) {
      this.sessionId = newSessionId()
      setSessionId(this.config.stateDir, this.sessionKey, this.sessionId)
    }
    return this.sessionId
  }

  sessionInfo() {
    return { id: this.sessionId || undefined, key: this.sessionKey, persistent: true, mode: "cli" }
  }

  modelName() {
    const base = this.config.modelRef || this.config.cli.model || ""
    return modelWithThinking(base, this.config.thinkingLevel)
  }

  describe() {
    const model = this.modelName()
    return "cli " + this.config.cli.cmd + (model ? " model=" + model : "")
  }

  buildArgs(prompt) {
    const template = process.env.JARVIS_CLI_ARGS
    const model = this.modelName()
    const system = String(this.config.systemPrompt ?? "").trim()
    if (template) {
      const session = template.includes("{session}") ? this.ensureSessionId() : ""
      const replace = (token) =>
        token
          .replaceAll("{prompt}", prompt)
          .replaceAll("{model}", model)
          .replaceAll("{session}", session)
          .replaceAll("{system}", system)
      if (template.trim().startsWith("[")) {
        return JSON.parse(template).map((token) => replace(String(token)))
      }
      return tokenizeTemplate(template).map(replace)
    }
    const args = ["run"]
    if (this.config.cli.agent) args.push("--agent", this.config.cli.agent)
    args.push("--session", this.ensureSessionId())
    if (model) args.push("--model", model)
    args.push(prompt)
    return args
  }

  run(args, timeoutMs) {
    const { cmd } = this.config.cli
    const deadline = timeoutMs ?? this.config.timeoutMs
    const isWindows = process.platform === "win32"
    const directExe = isWindows && /\.(exe|com)$/i.test(cmd)
    return new Promise((resolve, reject) => {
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
        const err = Buffer.concat(stderr).toString("utf8").trim()
        if (code !== 0) {
          reject(new Error("CLI backend exited with code " + code + ": " + (err || out).slice(0, 400)))
          return
        }
        if (!out) {
          reject(new Error("CLI backend returned no output." + (err ? " " + err.slice(0, 200) : "")))
          return
        }
        resolve(out)
      })
    })
  }

  ask(prompt) {
    return this.run(this.buildArgs(prompt))
  }

  reset() {
    clearSessionId(this.config.stateDir, this.sessionKey)
    this.sessionId = undefined
  }

  async listModels() {
    const output = await this.run(["models"], 12000)
    const models = []
    for (const rawLine of output.split(/\r?\n/)) {
      const line = rawLine.replace(/\x1b\[[0-9;]*m/g, "").trim()
      if (!line) continue
      const first = line.split(/\s+/)[0]
      const parsed = parseModelRef(first)
      if (!parsed || !parsed.providerID) continue
      models.push({
        ref: parsed.ref,
        id: parsed.id,
        providerID: parsed.providerID,
        name: parsed.ref,
        providerName: parsed.providerID,
        variants: parsed.variant ? [parsed.variant] : [],
        context: undefined,
        free: undefined,
      })
    }
    const unique = new Map()
    for (const model of models) if (!unique.has(model.ref)) unique.set(model.ref, model)
    return { models: [...unique.values()], providers: [] }
  }
}

class EchoBackend {
  constructor(config) {
    this.config = config
    this.name = "echo"
  }

  describe() {
    const model = this.config?.modelRef ? " model=" + modelWithThinking(this.config.modelRef, this.config.thinkingLevel) : ""
    return "echo (offline deterministic reply)" + model
  }

  async ask(prompt) {
    if (/^ping[.!]?$/i.test(prompt.trim())) return "pong"
    return "Echo: " + prompt
  }

  sessionInfo() {
    return { id: undefined, key: undefined, persistent: false, mode: "echo" }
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
  return new EchoBackend(config)
}

export async function discoverCatalog(config) {
  const name = resolveBackendName(config)
  if (name === "sidecar") {
    const service = findSidecarService(config)
    if (!service) throw new Error("No sidecar service registration found.")
    const catalog = await new SidecarBackend(config, service).listModels()
    return { source: "sidecar", ...catalog }
  }
  if (name === "openai") {
    const catalog = await new OpenAIBackend(config).listModels()
    return { source: "openai", ...catalog }
  }
  if (name === "cli") {
    const catalog = await new CliBackend(config).listModels()
    return { source: "cli", ...catalog }
  }
  return { source: "echo", models: [], providers: [] }
}

export { SidecarBackend, OpenAIBackend, CliBackend, EchoBackend }
