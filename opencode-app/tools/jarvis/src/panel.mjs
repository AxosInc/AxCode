import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import os from "node:os"
import path from "node:path"
import { fileURLToPath } from "node:url"

import { findSidecarService } from "./config.mjs"
import { createBackend, discoverCatalog, commandExists, normalizeThinking } from "./backend.mjs"
import { localStatus, prepareLocal } from "./local.mjs"
import { Assistant } from "./assistant.mjs"
import { ConversationHistory } from "./history.mjs"
import {
  speakAsync,
  transcribeFile,
  ttsProvider,
  sttProvider,
  listVoicesAsync,
  listRecognizersAsync,
  listInputDevicesAsync,
  recordWavAsync,
  recognizeWavAsync,
  recognizeMicAsync,
  hasWindowsSpeech,
} from "./audio.mjs"

const PUBLIC_DIR = fileURLToPath(new URL("../public", import.meta.url))
const SETTINGS_FILE = "panel-settings.json"
const TRANSCRIPT_LIMIT = 200

export class PanelError extends Error {
  constructor(message, status = 400, code) {
    super(message)
    this.status = status
    this.code = code
  }
}

function normalizeUrl(value) {
  if (!value) return ""
  const trimmed = String(value).trim()
  return trimmed.endsWith("/") ? trimmed.slice(0, -1) : trimmed
}

function envDefaults(config) {
  return {
    inputMode: "ptt",
    microphone: "",
    sttProvider: config.stt === "auto" ? "auto" : config.stt,
    sttCulture: config.sttConfig.culture,
    sttBaseUrl: config.sttConfig.baseUrl === config.llm.baseUrl ? "" : config.sttConfig.baseUrl,
    sttModel: config.sttConfig.model === "whisper-1" ? "" : config.sttConfig.model,
    backend: config.backend,
    sidecarUrl: config.sidecar.url || "",
    sidecarPassword: "",
    sidecarAgent: config.sidecar.agent || "",
    llmBaseUrl: config.llm.baseUrl === "https://api.openai.com/v1" ? "" : config.llm.baseUrl,
    llmModel: config.llm.model === "gpt-4o-mini" ? "" : config.llm.model,
    cliCmd: config.cli.cmd === "opencode" ? "" : config.cli.cmd,
    cliArgs: config.cli.args || "",
    cliAgent: config.cli.agent || "",
    cliModel: config.cli.model || "",
    modelRef: config.modelRef || "",
    thinkingLevel: config.thinkingLevel || "",
    systemPrompt: config.systemPrompt || "",
    localVoice: config.local?.voice || "",
    localSttModel: config.local?.sttModel || "",
    localDevice: config.local?.device || "auto",
    ttsProvider: config.tts === "auto" ? "auto" : config.tts,
    speak: !config.noSpeak,
    sapiVoice: config.voice || "",
    ttsRate: config.rate ?? 0,
    ttsBaseUrl: config.ttsConfig.baseUrl === config.llm.baseUrl ? "" : config.ttsConfig.baseUrl,
    ttsModel: config.ttsConfig.model === "tts-1" ? "" : config.ttsConfig.model,
    ttsVoice: config.ttsConfig.voice === "alloy" ? "" : config.ttsConfig.voice,
    edgeVoice: config.ttsConfig.edgeVoice || "",
    wakeWord: config.wakeWord || "jarvis",
    pttKey: "Space",
    recordSeconds: config.recordSeconds ?? 6,
    listenTimeoutMs: config.listenTimeoutMs ?? 10000,
  }
}

const ENUMS = {
  inputMode: ["ptt", "wake", "text"],
  sttProvider: ["auto", "sapi", "openai", "faster-whisper", "moonshine", "none"],
  backend: ["auto", "sidecar", "cli", "openai", "echo"],
  ttsProvider: ["auto", "sapi", "openai", "edge", "kokoro", "piper", "none"],
  localDevice: ["auto", "cpu", "cuda", "gpu", "directml", "dml"],
}

const STRING_KEYS = [
  "microphone",
  "sttCulture",
  "sttBaseUrl",
  "sttModel",
  "sidecarUrl",
  "sidecarPassword",
  "sidecarAgent",
  "llmBaseUrl",
  "llmModel",
  "cliCmd",
  "cliArgs",
  "cliAgent",
  "cliModel",
  "modelRef",
  "thinkingLevel",
  "systemPrompt",
  "localVoice",
  "localSttModel",
  "sapiVoice",
  "ttsBaseUrl",
  "ttsModel",
  "ttsVoice",
  "edgeVoice",
  "wakeWord",
  "pttKey",
]

export function sanitizeSettings(input, base) {
  const next = { ...base }
  if (!input || typeof input !== "object") return next
  for (const [key, allowed] of Object.entries(ENUMS)) {
    if (typeof input[key] === "string" && allowed.includes(input[key])) next[key] = input[key]
  }
  for (const key of STRING_KEYS) {
    if (typeof input[key] === "string") next[key] = input[key].trim()
  }
  if (typeof input.speak === "boolean") next.speak = input.speak
  if (input.ttsRate !== undefined) {
    const rate = Number(input.ttsRate)
    if (Number.isFinite(rate)) next.ttsRate = Math.max(-10, Math.min(10, Math.round(rate)))
  }
  if (input.recordSeconds !== undefined) {
    const seconds = Number(input.recordSeconds)
    if (Number.isFinite(seconds)) next.recordSeconds = Math.max(1, Math.min(30, seconds))
  }
  if (input.listenTimeoutMs !== undefined) {
    const ms = Number(input.listenTimeoutMs)
    if (Number.isFinite(ms)) next.listenTimeoutMs = Math.max(1000, Math.min(60000, Math.round(ms)))
  }
  if (typeof next.wakeWord === "string") next.wakeWord = next.wakeWord.toLowerCase() || "jarvis"
  if (typeof next.pttKey === "string") next.pttKey = next.pttKey || "Space"
  if (typeof next.thinkingLevel === "string") next.thinkingLevel = normalizeThinking(next.thinkingLevel)
  if (typeof next.systemPrompt === "string") next.systemPrompt = next.systemPrompt.slice(0, 16000)
  // Empty password means "keep whatever is already set" so redacted round-trips never wipe it.
  if (typeof input.sidecarPassword === "string" && input.sidecarPassword === "" && input.clearSidecarPassword !== true) {
    next.sidecarPassword = base.sidecarPassword || ""
  }
  if (input.clearSidecarPassword === true) next.sidecarPassword = ""
  return next
}

export function loadPanelSettings(config) {
  const defaults = envDefaults(config)
  const file = path.join(config.stateDir, SETTINGS_FILE)
  if (!existsSync(file)) return defaults
  try {
    const parsed = JSON.parse(readFileSync(file, "utf8"))
    return sanitizeSettings(parsed, defaults)
  } catch {
    // A corrupt panel settings file falls back to env defaults.
    return defaults
  }
}

export function buildPanelConfig(baseConfig, settings) {
  const llmBaseUrl = normalizeUrl(settings.llmBaseUrl || baseConfig.llm.baseUrl)
  const config = {
    ...baseConfig,
    backend: settings.backend || "auto",
    modelRef: settings.modelRef || "",
    thinkingLevel: normalizeThinking(settings.thinkingLevel),
    systemPrompt: settings.systemPrompt !== undefined ? String(settings.systemPrompt) : baseConfig.systemPrompt,
    tts: settings.ttsProvider || "auto",
    stt: settings.sttProvider || "auto",
    voice: settings.sapiVoice || baseConfig.voice,
    rate: Number(settings.ttsRate ?? baseConfig.rate),
    wakeWord: (settings.wakeWord || baseConfig.wakeWord || "jarvis").toLowerCase(),
    recordSeconds: Number(settings.recordSeconds ?? baseConfig.recordSeconds),
    listenTimeoutMs: Number(settings.listenTimeoutMs ?? baseConfig.listenTimeoutMs),
    noSpeak: !settings.speak,
    llm: {
      ...baseConfig.llm,
      baseUrl: llmBaseUrl,
      model: settings.llmModel || baseConfig.llm.model,
    },
    sidecar: {
      ...baseConfig.sidecar,
      url: normalizeUrl(settings.sidecarUrl || baseConfig.sidecar.url || "") || undefined,
      password: settings.sidecarPassword || baseConfig.sidecar.password,
      serviceFile: baseConfig.sidecar.serviceFile,
      agent: settings.sidecarAgent || baseConfig.sidecar.agent,
    },
    cli: {
      ...baseConfig.cli,
      cmd: settings.cliCmd || baseConfig.cli.cmd,
      args: settings.cliArgs || baseConfig.cli.args || "",
      agent: settings.cliAgent || baseConfig.cli.agent,
      model: settings.cliModel || baseConfig.cli.model,
    },
    sttConfig: {
      ...baseConfig.sttConfig,
      baseUrl: normalizeUrl(settings.sttBaseUrl || baseConfig.sttConfig.baseUrl),
      model: settings.sttModel || baseConfig.sttConfig.model,
      culture: settings.sttCulture || baseConfig.sttConfig.culture,
    },
    ttsConfig: {
      ...baseConfig.ttsConfig,
      baseUrl: normalizeUrl(settings.ttsBaseUrl || baseConfig.ttsConfig.baseUrl),
      model: settings.ttsModel || baseConfig.ttsConfig.model,
      voice: settings.ttsVoice || baseConfig.ttsConfig.voice,
      edgeVoice: settings.edgeVoice || baseConfig.ttsConfig.edgeVoice,
    },
    local: {
      ...(baseConfig.local || {}),
      python: baseConfig.local?.python || "",
      device: settings.localDevice || baseConfig.local?.device || "auto",
      voice: settings.localVoice || baseConfig.local?.voice || "",
      sttModel: settings.localSttModel || baseConfig.local?.sttModel || "",
    },
  }
  return config
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

export class PanelController {
  constructor({ config, skipHardware = false }) {
    this.baseConfig = config
    this.stateDir = config.stateDir
    this.settingsFile = path.join(this.stateDir, SETTINGS_FILE)
    this.settings = loadPanelSettings(config)
    this.skipHardware = skipHardware || process.env.JARVIS_PANEL_SKIP_HARDWARE === "1"
    this.devices = []
    this.voices = []
    this.recognizers = []
    this.hardwareError = undefined
    this.hardwareLoaded = false
    this.transcript = []
    this.nextEntryId = 1
    this.status = "idle"
    this.busy = false
    this.listening = false
    this.wakeArmed = false
    this.wakeLoopRunning = false
    this.metrics = { lastLatencyMs: undefined, lastBackend: undefined, lastTurnAt: undefined, turns: 0, lastOk: undefined }
    this.clients = new Set()
    this.history = new ConversationHistory({ dir: this.stateDir, maxMessages: config.maxHistory })
    this.runToken = 0
    this.speakingAbort = undefined
    this.listenAbort = undefined
    this.wakeAbort = undefined
    this.backend = undefined
    this.backendError = undefined
    this.assistant = undefined
    this.backendInfo = { name: "unavailable", description: "Not configured" }
    this.catalog = { source: "", models: [], providers: [], loading: false, error: undefined, updatedAt: undefined }
    this.local = undefined
    this.localProgress = undefined
    this.prepareRunning = undefined
    this.rebuild()
  }

  async init() {
    await this.refreshHardware()
    this.emit()
    this.refreshCatalog().catch(() => {})
    this.refreshLocal().catch(() => {})
  }

  async refreshCatalog() {
    const backendName = this.backendInfo.name
    this.catalog = { ...this.catalog, loading: true, error: undefined, source: backendName }
    this.emit()
    try {
      const result = await discoverCatalog(this.config)
      this.catalog = {
        source: result.source || backendName,
        models: result.models || [],
        providers: result.providers || [],
        loading: false,
        error: undefined,
        updatedAt: Date.now(),
      }
    } catch (error) {
      this.catalog = {
        ...this.catalog,
        source: backendName,
        loading: false,
        error: error?.message || String(error),
      }
    }
    this.emit()
    return this.catalog
  }

  async refreshLocal() {
    try {
      this.local = await localStatus(this.config)
    } catch (error) {
      this.local = { error: error?.message || String(error), providers: {} }
    }
    this.emit()
    return this.local
  }

  async prepareLocalProvider(provider, options = {}) {
    const name = String(provider || "").trim()
    if (!["kokoro", "piper", "faster-whisper", "moonshine"].includes(name)) {
      throw new PanelError("Unknown local provider: " + name, 400)
    }
    if (this.prepareRunning) throw new PanelError("Local setup is already running for " + this.prepareRunning + ".", 409)
    this.prepareRunning = name
    this.localProgress = { provider: name, message: "Starting setup for " + name + " ...", at: Date.now() }
    this.emit()
    let lastEmit = 0
    try {
      await prepareLocal(this.config, name, {
        ...options,
        onProgress: (message) => {
          this.localProgress = { provider: name, message: String(message).slice(0, 300), at: Date.now() }
          if (Date.now() - lastEmit > 250) {
            lastEmit = Date.now()
            this.emit()
          }
        },
      })
      await this.refreshLocal()
      this.appendEntry("system", "Local provider ready: " + name, { source: "local" })
      return this.local
    } catch (error) {
      this.appendEntry("error", "Local setup (" + name + "): " + (error?.message || String(error)), { source: "local" })
      throw new PanelError("Local setup (" + name + "): " + (error?.message || String(error)), 502)
    } finally {
      this.prepareRunning = undefined
      this.localProgress = undefined
      this.emit()
    }
  }

  rebuild() {
    this.config = buildPanelConfig(this.baseConfig, this.settings)
    this.history.maxMessages = this.config.maxHistory
    this.backend = undefined
    this.backendError = undefined
    try {
      this.backend = createBackend(this.config)
      this.backendInfo = { name: this.backend.name, description: this.backend.describe() }
    } catch (error) {
      this.backendInfo = { name: "unavailable", description: error?.message || String(error) }
      this.backendError = error?.message || String(error)
    }
    this.assistant = this.backend ? new Assistant({ config: this.config, backend: this.backend, history: this.history }) : undefined
  }

  async refreshHardware() {
    if (this.skipHardware) {
      this.hardwareLoaded = true
      this.emit()
      return this.hardwareSummary()
    }
    if (!hasWindowsSpeech()) {
      this.hardwareLoaded = true
      this.emit()
      return this.hardwareSummary()
    }
    const [voices, recognizers, devices] = await Promise.all([
      listVoicesAsync().catch((error) => ({ ok: false, error: error.message })),
      listRecognizersAsync().catch((error) => ({ ok: false, error: error.message })),
      listInputDevicesAsync().catch((error) => ({ ok: false, error: error.message })),
    ])
    this.voices = voices.ok ? voices.voices || [] : []
    this.recognizers = recognizers.ok ? recognizers.recognizers || [] : []
    this.devices = devices.ok ? devices.devices || [] : []
    const errors = [voices, recognizers, devices].filter((r) => !r.ok).map((r) => r.error)
    this.hardwareError = errors.length ? errors.join("; ") : undefined
    this.hardwareLoaded = true
    this.emit()
    return this.hardwareSummary()
  }

  hardwareSummary() {
    return { voices: this.voices, recognizers: this.recognizers, devices: this.devices, error: this.hardwareError }
  }

  hardware() {
    return { voices: this.voices, recognizers: this.recognizers, devices: this.devices, loaded: this.hardwareLoaded, error: this.hardwareError }
  }

  publicSettings() {
    return { ...this.settings, sidecarPassword: "" }
  }

  effective() {
    const config = this.config
    const sidecar = findSidecarService(config)
    return {
      backend: this.backendInfo.name,
      backendDescription: this.backendInfo.description,
      backendError: this.backendError,
      ttsProvider: ttsProvider(config),
      sttProvider: sttProvider(config),
      modelRef: config.modelRef || "",
      thinkingLevel: config.thinkingLevel || "",
      systemPrompt: config.systemPrompt || "",
      voice: config.voice || "",
      localVoice: config.local?.voice || "",
      localSttModel: config.local?.sttModel || "",
      localDevice: config.local?.device || "auto",
      rate: config.rate,
      sttCulture: config.sttConfig.culture,
      llmBaseUrl: config.llm.baseUrl,
      llmModel: config.llm.model,
      sttBaseUrl: config.sttConfig.baseUrl,
      sttModel: config.sttConfig.model,
      ttsBaseUrl: config.ttsConfig.baseUrl,
      ttsModel: config.ttsConfig.model,
      ttsVoice: config.ttsConfig.voice,
      edgeVoice: config.ttsConfig.edgeVoice,
      cliCmd: config.cli.cmd,
      cliArgs: config.cli.args || "",
      wakeWord: config.wakeWord,
      recordSeconds: config.recordSeconds,
      listenTimeoutMs: config.listenTimeoutMs,
      sidecarTarget: sidecar ? sidecar.url : "",
      sidecarPasswordSet: Boolean(settingsPasswordSet(this.settings)),
      hasLlmKey: Boolean(config.llm.key),
      hasSttKey: Boolean(config.sttConfig.apiKey),
      hasTtsKey: Boolean(config.ttsConfig.apiKey),
      cliFound: commandExists(config.cli.cmd),
    }
  }

  sessionInfo() {
    return this.backend?.sessionInfo?.() || { id: undefined, key: undefined, persistent: false, mode: "unavailable" }
  }

  snapshot() {
    return {
      ok: true,
      platform: process.platform,
      stateDir: this.stateDir,
      session: this.sessionInfo(),
      status: this.status,
      busy: this.busy,
      listening: this.listening,
      wakeArmed: this.wakeArmed,
      settings: this.publicSettings(),
      effective: this.effective(),
      hardware: this.hardware(),
      backend: this.backendInfo,
      transcript: this.transcript.slice(-TRANSCRIPT_LIMIT),
      metrics: this.metrics,
      catalog: this.catalog,
      local: this.local,
      localProgress: this.localProgress,
      windowsSpeech: hasWindowsSpeech(),
    }
  }

  subscribe(send) {
    this.clients.add(send)
    return () => this.clients.delete(send)
  }

  emit() {
    if (!this.clients.size) return
    const payload = "event: state\ndata: " + JSON.stringify(this.snapshot()) + "\n\n"
    for (const send of [...this.clients]) {
      try {
        send(payload)
      } catch {
        this.clients.delete(send)
      }
    }
  }

  setStatus(status) {
    if (this.status === status) {
      this.emit()
      return
    }
    this.status = status
    this.emit()
  }

  appendEntry(role, text, extra = {}) {
    const entry = { id: "t" + this.nextEntryId++, role, text: String(text), time: Date.now(), ...extra }
    this.transcript.push(entry)
    if (this.transcript.length > TRANSCRIPT_LIMIT) this.transcript = this.transcript.slice(-TRANSCRIPT_LIMIT)
    this.emit()
    return entry
  }

  updateSettings(patch) {
    const next = sanitizeSettings(patch, this.settings)
    this.settings = next
    try {
      mkdirSync(this.stateDir, { recursive: true })
      writeFileSync(this.settingsFile, JSON.stringify(next, null, 2))
    } catch (error) {
      throw new PanelError("Could not save panel settings: " + error.message, 500)
    }
    const wasWake = this.wakeArmed
    this.rebuild()
    if (wasWake && next.inputMode !== "wake") this.setWake(false)
    this.emit()
    return this.snapshot()
  }

  cancel() {
    this.runToken++
    this.speakingAbort?.abort()
    this.listenAbort?.abort()
    this.busy = false
    this.listening = false
    if (this.wakeArmed) this.setWake(false)
    this.setStatus("idle")
    return this.snapshot()
  }

  reset() {
    this.runToken++
    this.speakingAbort?.abort()
    this.listenAbort?.abort()
    this.busy = false
    this.listening = false
    if (this.wakeArmed) this.setWake(false)
    if (this.assistant) this.assistant.reset()
    else this.history.clear()
    this.transcript = []
    this.metrics = { lastLatencyMs: undefined, lastBackend: undefined, lastTurnAt: undefined, turns: 0, lastOk: undefined }
    this.status = "idle"
    this.emit()
    return this.snapshot()
  }

  stopSpeaking() {
    if (this.speakingAbort) {
      this.speakingAbort.abort()
      this.speakingAbort = undefined
    }
    if (!this.busy && this.status === "speaking") this.setStatus("idle")
    else this.emit()
    return this.snapshot()
  }

  async testVoice(text) {
    const controller = new AbortController()
    this.speakingAbort?.abort()
    this.speakingAbort = controller
    const runId = this.runToken
    try {
      this.status = "speaking"
      this.emit()
      await speakAsync(this.config, text || "Jarvis systems online.", { signal: controller.signal })
    } catch (error) {
      if (error?.name !== "AbortError") {
        if (runId === this.runToken) this.appendEntry("error", "TTS: " + error.message)
        throw new PanelError("TTS: " + error.message, 502)
      }
    } finally {
      if (this.speakingAbort === controller) this.speakingAbort = undefined
      if (runId === this.runToken && !this.busy) {
        this.status = "idle"
        this.emit()
      }
    }
    return this.snapshot()
  }

  async speakText(text, runId) {
    if (!this.settings.speak) return
    this.speakingAbort?.abort()
    const controller = new AbortController()
    this.speakingAbort = controller
    this.status = "speaking"
    this.emit()
    try {
      await speakAsync(this.config, text, { signal: controller.signal })
    } catch (error) {
      if (error?.name !== "AbortError" && runId === this.runToken) {
        this.appendEntry("error", "TTS: " + error.message, { source: "tts" })
      }
    } finally {
      if (this.speakingAbort === controller) this.speakingAbort = undefined
    }
  }

  async runTurn(text, source = "typed") {
    if (this.busy || this.listening) throw new PanelError("Jarvis is busy.", 409, "busy")
    const prompt = String(text ?? "").trim()
    if (!prompt) throw new PanelError("Empty prompt.", 400, "empty")
    const runId = ++this.runToken
    const started = Date.now()
    this.busy = true
    this.appendEntry("user", prompt, { source })
    this.setStatus("thinking")
    let reply
    try {
      if (!this.assistant) throw new Error(this.backendError || "No assistant backend is available.")
      reply = await this.assistant.send(prompt)
      if (runId !== this.runToken) return { ok: true, cancelled: true, snapshot: this.snapshot() }
      this.appendEntry("jarvis", reply)
      this.metrics = {
        lastLatencyMs: Date.now() - started,
        lastBackend: this.backendInfo.name,
        lastTurnAt: Date.now(),
        turns: this.metrics.turns + 1,
        lastOk: true,
      }
      this.emit()
    } catch (error) {
      if (runId === this.runToken) {
        this.metrics = { ...this.metrics, lastLatencyMs: Date.now() - started, lastBackend: this.backendInfo.name, lastTurnAt: Date.now(), lastOk: false }
        this.appendEntry("error", error?.message || String(error))
        this.busy = false
        this.status = "idle"
        this.emit()
      }
      throw error
    }
    try {
      await this.speakText(reply, runId)
    } finally {
      if (runId === this.runToken) {
        this.busy = false
        this.status = "idle"
        this.emit()
      }
    }
    return { ok: true, reply, snapshot: this.snapshot() }
  }

  async captureSpeech(signal) {
    const config = this.config
    const provider = sttProvider(config)
    if (provider === "none") throw new Error("No STT provider is selected.")
    const culture = config.sttConfig.culture
    const device = this.settings.microphone === "" ? -1 : Number(this.settings.microphone)
    const useDevice = Number.isInteger(device) && device >= 0

    if (provider === "sapi") {
      if (!hasWindowsSpeech()) throw new Error("SAPI speech recognition needs Windows.")
      if (!useDevice) {
        const heard = await recognizeMicAsync({ timeoutMs: config.listenTimeoutMs, culture, signal })
        return String(heard.text || "").trim()
      }
      const dir = mkdtempSync(path.join(os.tmpdir(), "axcode-jarvis-mic-"))
      const wav = path.join(dir, "mic.wav")
      try {
        await recordWavAsync({ outFile: wav, seconds: config.recordSeconds, device, signal })
        const heard = await recognizeWavAsync({ wavPath: wav, culture, signal })
        return String(heard.text || "").trim()
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    }

    // OpenAI-compatible transcription always records a WAV before uploading.
    if (!hasWindowsSpeech()) throw new Error("Microphone capture needs Windows (winmm).")
    const dir = mkdtempSync(path.join(os.tmpdir(), "axcode-jarvis-stt-"))
    const wav = path.join(dir, "mic.wav")
    try {
      await recordWavAsync({ outFile: wav, seconds: config.recordSeconds, device, signal })
      const result = await transcribeFile(config, wav, { signal })
      return String(result.text || "").trim()
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  }

  async listenAndTurn() {
    if (this.busy || this.listening) throw new PanelError("Jarvis is busy.", 409, "busy")
    const runId = this.runToken
    const controller = new AbortController()
    this.listenAbort = controller
    this.listening = true
    this.status = "listening"
    this.emit()
    let text = ""
    try {
      text = await this.captureSpeech(controller.signal)
    } catch (error) {
      if (error?.name === "AbortError" || error?.cancelled) {
        return { ok: true, cancelled: true, snapshot: this.snapshot() }
      }
      this.listening = false
      this.listenAbort = undefined
      this.appendEntry("error", "STT: " + (error?.message || String(error)))
      if (runId === this.runToken) this.status = "idle"
      this.emit()
      throw new PanelError("STT: " + (error?.message || String(error)), 502)
    } finally {
      this.listening = false
      this.listenAbort = undefined
      if (runId === this.runToken && !this.busy && this.status === "listening") {
        this.status = "idle"
        this.emit()
      }
    }
    if (controller.signal.aborted || runId !== this.runToken) return { ok: true, cancelled: true, snapshot: this.snapshot() }
    if (!text) {
      this.appendEntry("system", "No speech recognized.", { source: "stt" })
      this.status = "idle"
      this.emit()
      return { ok: false, error: "No speech recognized.", snapshot: this.snapshot() }
    }
    return this.runTurn(text, "voice")
  }

  setWake(enabled) {
    const want = Boolean(enabled)
    if (want === this.wakeArmed) return this.snapshot()
    this.wakeArmed = want
    if (want) {
      const controller = new AbortController()
      this.wakeAbort = controller
      this.wakeLoop(controller).catch(() => {})
    } else {
      this.wakeAbort?.abort()
      this.wakeAbort = undefined
    }
    this.emit()
    return this.snapshot()
  }

  async wakeLoop(controller) {
    if (this.wakeLoopRunning) return
    this.wakeLoopRunning = true
    try {
      while (this.wakeArmed && !controller.signal.aborted) {
        if (this.busy || this.listening) {
          await sleep(200)
          continue
        }
        let heard = ""
        try {
          const listenController = new AbortController()
          this.listenAbort = listenController
          this.listening = true
          this.status = "listening"
          this.emit()
          heard = await this.captureSpeech(AbortSignal.any([controller.signal, listenController.signal]))
        } catch (error) {
          if (controller.signal.aborted) break
          if (error?.name === "AbortError" || error?.cancelled) continue
          this.appendEntry("error", "Wake listener: " + (error?.message || String(error)))
          break
        } finally {
          this.listening = false
          this.listenAbort = undefined
          if (!this.busy) {
            this.status = "idle"
            this.emit()
          }
        }
        if (!heard) continue
        const lower = heard.toLowerCase()
        const wake = this.config.wakeWord || "jarvis"
        if (!lower.includes(wake)) continue
        let prompt = heard.replace(new RegExp("^.*?\\b" + wake.replace(/[.*+?^$(){}|[\]\\]/g, "\\$&") + "\\b[,\\s]*", "i"), "").trim()
        if (!prompt) {
          // "jarvis ..." with nothing after it: take the next utterance as the prompt.
          try {
            const nextController = new AbortController()
            this.listenAbort = nextController
            this.listening = true
            this.status = "listening"
            this.emit()
            prompt = await this.captureSpeech(AbortSignal.any([controller.signal, nextController.signal]))
          } catch (error) {
            if (controller.signal.aborted) break
            if (!(error?.name === "AbortError" || error?.cancelled)) {
              this.appendEntry("error", "STT: " + (error?.message || String(error)))
            }
            continue
          } finally {
            this.listening = false
            this.listenAbort = undefined
            if (!this.busy) {
              this.status = "idle"
              this.emit()
            }
          }
        }
        if (!prompt) continue
        if (controller.signal.aborted) break
        try {
          await this.runTurn(prompt, "wake")
        } catch {
          // runTurn already appended the error entry.
        }
      }
    } finally {
      this.wakeLoopRunning = false
      if (this.wakeAbort === controller) {
        this.wakeAbort = undefined
        if (this.wakeArmed) this.wakeArmed = false
        this.emit()
      }
    }
  }

  dispose() {
    this.runToken++
    this.wakeArmed = false
    this.wakeAbort?.abort()
    this.speakingAbort?.abort()
    this.listenAbort?.abort()
    this.clients.clear()
  }
}

function settingsPasswordSet(settings) {
  return Boolean(settings.sidecarPassword)
}

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".svg": "image/svg+xml",
}

function json(value, status = 200) {
  return new Response(JSON.stringify(value), {
    status,
    headers: { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-store" },
  })
}

async function readJson(req) {
  const text = await req.text()
  if (!text) return {}
  try {
    const parsed = JSON.parse(text)
    return parsed && typeof parsed === "object" ? parsed : {}
  } catch {
    throw new PanelError("Invalid JSON body.", 400)
  }
}

export function createPanelHandler(controller) {
  return async function handle(req) {
    const url = new URL(req.url)
    const route = url.pathname
    const method = req.method.toUpperCase()

    if (method === "GET" && (route === "/" || route === "/index.html")) {
      const file = path.join(PUBLIC_DIR, "index.html")
      return new Response(readFileSync(file), { headers: { "Content-Type": MIME[".html"], "Cache-Control": "no-store" } })
    }
    if (method === "GET" && ["/panel.css", "/panel.js", "/ironman.js"].includes(route)) {
      const name = route.slice(1)
      const file = path.join(PUBLIC_DIR, name)
      return new Response(readFileSync(file), {
        headers: { "Content-Type": MIME[path.extname(name)], "Cache-Control": "no-store" },
      })
    }
    if (method === "GET" && route === "/api/state") {
      return json(controller.snapshot())
    }
    if (method === "GET" && route === "/api/events") {
      let cleanup
      const stream = new ReadableStream({
        start(streamController) {
          const encoder = new TextEncoder()
          const send = (chunk) => {
            try {
              streamController.enqueue(encoder.encode(chunk))
            } catch {
              // Client disconnected.
            }
          }
          send("event: state\ndata: " + JSON.stringify(controller.snapshot()) + "\n\n")
          const unsubscribe = controller.subscribe(send)
          const heartbeat = setInterval(() => send(": ping\n\n"), 15000)
          cleanup = () => {
            clearInterval(heartbeat)
            unsubscribe()
            try {
              streamController.close()
            } catch {
              // Already closed.
            }
          }
          req.signal?.addEventListener("abort", () => cleanup?.())
        },
        cancel() {
          cleanup?.()
        },
      })
      return new Response(stream, {
        headers: {
          "Content-Type": "text/event-stream",
          "Cache-Control": "no-cache",
          Connection: "keep-alive",
        },
      })
    }

    try {
      if (method === "POST" && route === "/api/settings") {
        const body = await readJson(req)
        return json(controller.updateSettings(body))
      }
      if (method === "POST" && route === "/api/input") {
        const body = await readJson(req)
        return json(await controller.runTurn(body.text, "typed"))
      }
      if (method === "POST" && route === "/api/listen") {
        return json(await controller.listenAndTurn())
      }
      if (method === "POST" && route === "/api/stop-speaking") {
        return json(controller.stopSpeaking())
      }
      if (method === "POST" && route === "/api/cancel") {
        return json(controller.cancel())
      }
      if (method === "POST" && route === "/api/reset") {
        return json(controller.reset())
      }
      if (method === "POST" && route === "/api/refresh") {
        const hardware = await controller.refreshHardware()
        return json({ ok: true, ...controller.snapshot(), hardware: { ...controller.hardware(), ...hardware } })
      }
      if (method === "POST" && route === "/api/wake") {
        const body = await readJson(req)
        return json(controller.setWake(Boolean(body.enabled)))
      }
      if (method === "POST" && route === "/api/speak-test") {
        const body = await readJson(req)
        await controller.testVoice(body.text)
        return json(controller.snapshot())
      }
      if (method === "GET" && route === "/api/hardware") {
        return json({ ok: true, ...controller.hardware() })
      }
      if (method === "GET" && route === "/api/catalog") {
        return json({ ok: true, catalog: controller.catalog })
      }
      if (method === "POST" && route === "/api/catalog/refresh") {
        const catalog = await controller.refreshCatalog()
        return json({ ok: !catalog.error, catalog, error: catalog.error, snapshot: controller.snapshot() })
      }
      if (method === "GET" && route === "/api/local") {
        const local = await controller.refreshLocal()
        return json({ ok: !local.error, local, error: local.error, snapshot: controller.snapshot() })
      }
      if (method === "POST" && route === "/api/local/prepare") {
        const body = await readJson(req)
        await controller.prepareLocalProvider(body.provider, { voice: body.voice, model: body.model })
        return json(controller.snapshot())
      }
    } catch (error) {
      const status = error instanceof PanelError ? error.status : 502
      return json({ ok: false, error: error?.message || String(error), code: error?.code }, status)
    }

    if (method === "GET" && route === "/favicon.ico") {
      return new Response(null, { status: 204 })
    }
    return json({ ok: false, error: "Not found" }, 404)
  }
}

export async function startPanel({ config, port, hostname = "127.0.0.1", skipHardware = false } = {}) {
  const controller = new PanelController({ config, skipHardware })
  await controller.init()
  const handler = createPanelHandler(controller)
  const requested = port ?? config.panelPort ?? 17420
  const maxAttempts = requested === 0 ? 1 : 20
  let server
  let lastError
  for (let attempt = 0; attempt < maxAttempts; attempt++) {
    const candidate = requested === 0 ? 0 : requested + attempt
    try {
      server = Bun.serve({
        port: candidate,
        hostname,
        fetch: handler,
        error(error) {
          return json({ ok: false, error: error?.message || String(error) }, 500)
        },
      })
      break
    } catch (error) {
      lastError = error
      if (!/EADDRINUSE|address already in use|port/i.test(String(error?.message || error))) throw error
    }
  }
  if (!server) throw lastError || new Error("Could not bind the panel port.")
  const actualPort = server.port
  return {
    server,
    controller,
    port: actualPort,
    url: "http://" + hostname + ":" + actualPort + "/",
    close() {
      controller.dispose()
      server.stop(true)
    },
  }
}

export { PUBLIC_DIR }
