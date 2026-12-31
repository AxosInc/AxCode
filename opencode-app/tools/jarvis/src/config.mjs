import os from "node:os"
import path from "node:path"
import { existsSync, readFileSync } from "node:fs"

export const DEFAULT_SYSTEM_PROMPT =
  "You are Jarvis, a concise voice assistant. Answer in short spoken sentences and avoid markdown or lists."

export const USAGE = `jarvis — local voice assistant

Usage:
  bun run tools/jarvis/main.mjs                      push-to-talk loop (Enter records, or type a prompt)
  bun run tools/jarvis/main.mjs --wake               keep listening for the wake word ("jarvis")
  bun run tools/jarvis/main.mjs --text "hello"       one text turn, reply printed and spoken
  bun run tools/jarvis/main.mjs --say "hello"        TTS smoke: speak text (use --out file.wav to write a WAV)
  bun run tools/jarvis/main.mjs --transcribe x.wav   STT smoke: transcribe a WAV file
  bun run tools/jarvis/main.mjs --listen             STT smoke: one microphone utterance
  bun run tools/jarvis/main.mjs --panel              serve the HUD control panel (default port 17420)
  bun run tools/jarvis/main.mjs --doctor             show resolved config and audio/backend availability

Options:
  --backend auto|sidecar|openai|cli|echo   assistant backend (default auto)
  --model REF                              selected model (provider/model for sidecar/CLI, model id for OpenAI)
  --thinking LEVEL                         thinking level / variant (e.g. low, medium, high)
  --system TEXT                            system instructions for the assistant (empty string clears)
  --tts auto|sapi|openai|edge|kokoro|piper|none   text-to-speech provider
  --stt auto|sapi|openai|faster-whisper|moonshine|none   speech-to-text provider
  --voice NAME                             SAPI voice name (or OpenAI/edge/local voice)
  --rate N                                 speech rate, -10..10
  --state-dir DIR                          conversation history directory
  --out FILE.wav                           output file for --say / --transcribe source
  --no-speak                               print replies only
  --dry-run                                text-only: skip mic capture and speech output
  --timeout-ms N                           backend timeout in milliseconds
  --panel                                  start the local HUD panel server (127.0.0.1)
  --port N                                 panel port (default JARVIS_PANEL_PORT or 17420)
  --setup-local PROVIDER [voice|model]     install a local audio model (kokoro|piper|faster-whisper|moonshine)
  --models                                 list selectable models and thinking variants from the active backend

Environment (all optional; nothing is hardcoded):
  JARVIS_BACKEND, JARVIS_MODEL, JARVIS_THINKING
  JARVIS_TTS, JARVIS_STT, JARVIS_VOICE, JARVIS_TTS_RATE
  JARVIS_LLM_BASE_URL, JARVIS_LLM_API_KEY, JARVIS_LLM_MODEL, JARVIS_SYSTEM_PROMPT
  JARVIS_SIDECAR_URL, JARVIS_SIDECAR_PASSWORD, JARVIS_SIDECAR_SERVICE_FILE, JARVIS_SIDECAR_AGENT
  JARVIS_CLI_CMD, JARVIS_CLI_AGENT, JARVIS_CLI_MODEL
  JARVIS_STT_BASE_URL, JARVIS_STT_API_KEY, JARVIS_STT_MODEL, JARVIS_STT_CULTURE
  JARVIS_TTS_BASE_URL, JARVIS_TTS_API_KEY, JARVIS_TTS_MODEL, JARVIS_TTS_VOICE, JARVIS_EDGE_VOICE
  JARVIS_LOCAL_VOICE, JARVIS_LOCAL_STT_MODEL, JARVIS_LOCAL_DEVICE, JARVIS_PYTHON
  JARVIS_STATE_DIR, JARVIS_MAX_HISTORY, JARVIS_LISTEN_TIMEOUT_MS, JARVIS_RECORD_SECONDS
  JARVIS_BACKEND_TIMEOUT_MS, JARVIS_WAKE_WORD, JARVIS_PANEL_PORT
`

function readFlag(argv, name) {
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    if (arg === name) {
      const next = argv[i + 1]
      if (next === undefined || next.startsWith("--")) return true
      return next
    }
    if (arg.startsWith(name + "=")) return arg.slice(name.length + 1)
  }
  return undefined
}

function boolFlag(argv, name) {
  const value = readFlag(argv, name)
  return value === true || value === "1" || value === "true"
}

function normalizeBase(url) {
  if (!url) return undefined
  return url.endsWith("/") ? url.slice(0, -1) : url
}

function defaultStateDir(env) {
  if (env.JARVIS_STATE_DIR) return env.JARVIS_STATE_DIR
  if (process.platform === "win32") {
    const local = env.LOCALAPPDATA || path.join(os.homedir(), "AppData", "Local")
    return path.join(local, "axcode-jarvis")
  }
  return path.join(env.XDG_STATE_HOME || path.join(os.homedir(), ".local", "state"), "axcode-jarvis")
}

function parseNumber(value, fallback) {
  if (value === undefined || value === "") return fallback
  const n = Number(value)
  return Number.isFinite(n) ? n : fallback
}

export function loadConfig(argv = process.argv.slice(2), env = process.env) {
  const llmBaseUrl = normalizeBase(env.JARVIS_LLM_BASE_URL || "https://api.openai.com/v1")
  const llmKey = env.JARVIS_LLM_API_KEY || ""

  const sidecarUrl = normalizeBase(env.JARVIS_SIDECAR_URL || "")
  const sidecarPassword = env.JARVIS_SIDECAR_PASSWORD || ""
  const sidecarServiceFile = env.JARVIS_SIDECAR_SERVICE_FILE || ""

  const config = {
    argv,
    help: boolFlag(argv, "--help") || argv.includes("-h"),
    mode: "interactive",
    backend: String(readFlag(argv, "--backend") ?? env.JARVIS_BACKEND ?? "auto").toLowerCase(),
    modelRef: String(readFlag(argv, "--model") ?? env.JARVIS_MODEL ?? "").trim(),
    thinkingLevel: String(readFlag(argv, "--thinking") ?? env.JARVIS_THINKING ?? "").trim(),
    tts: String(readFlag(argv, "--tts") ?? env.JARVIS_TTS ?? "auto").toLowerCase(),
    stt: String(readFlag(argv, "--stt") ?? env.JARVIS_STT ?? "auto").toLowerCase(),
    voice: String(readFlag(argv, "--voice") ?? env.JARVIS_VOICE ?? ""),
    rate: parseNumber(readFlag(argv, "--rate") ?? env.JARVIS_TTS_RATE, 0),
    stateDir: String(readFlag(argv, "--state-dir") ?? defaultStateDir(env)),
    outFile: typeof readFlag(argv, "--out") === "string" ? readFlag(argv, "--out") : "",
    noSpeak: boolFlag(argv, "--no-speak") || env.JARVIS_NO_SPEAK === "1",
    dryRun: boolFlag(argv, "--dry-run") || env.JARVIS_DRY_RUN === "1",
    timeoutMs: parseNumber(readFlag(argv, "--timeout-ms") ?? env.JARVIS_BACKEND_TIMEOUT_MS, 120000),
    listenTimeoutMs: parseNumber(env.JARVIS_LISTEN_TIMEOUT_MS, 10000),
    recordSeconds: parseNumber(env.JARVIS_RECORD_SECONDS, 6),
    maxHistory: parseNumber(env.JARVIS_MAX_HISTORY, 20),
    wakeWord: String(env.JARVIS_WAKE_WORD ?? "jarvis").toLowerCase(),
    panelPort: parseNumber(readFlag(argv, "--port") ?? env.JARVIS_PANEL_PORT, 17420),
    systemPrompt:
      (() => {
        const flag = readFlag(argv, "--system")
        if (typeof flag === "string") return flag
        if (env.JARVIS_SYSTEM_PROMPT !== undefined) return String(env.JARVIS_SYSTEM_PROMPT)
        return DEFAULT_SYSTEM_PROMPT
      })(),
    llm: {
      baseUrl: llmBaseUrl,
      key: llmKey,
      model: env.JARVIS_LLM_MODEL || "gpt-4o-mini",
    },
    sidecar: {
      url: sidecarUrl || undefined,
      password: sidecarPassword || undefined,
      serviceFile: sidecarServiceFile || undefined,
      agent: env.JARVIS_SIDECAR_AGENT || "build",
      discover: env.JARVIS_SIDECAR_DISCOVERY !== "0",
    },
    cli: {
      cmd: env.JARVIS_CLI_CMD || "opencode",
      args: env.JARVIS_CLI_ARGS || "",
      agent: env.JARVIS_CLI_AGENT || "",
      model: env.JARVIS_CLI_MODEL || "",
    },
    sttConfig: {
      baseUrl: normalizeBase(env.JARVIS_STT_BASE_URL || llmBaseUrl),
      apiKey: env.JARVIS_STT_API_KEY || llmKey,
      model: env.JARVIS_STT_MODEL || "whisper-1",
      culture: env.JARVIS_STT_CULTURE || "en-US",
    },
    ttsConfig: {
      baseUrl: normalizeBase(env.JARVIS_TTS_BASE_URL || llmBaseUrl),
      apiKey: env.JARVIS_TTS_API_KEY || llmKey,
      model: env.JARVIS_TTS_MODEL || "tts-1",
      voice: env.JARVIS_TTS_VOICE || "alloy",
      edgeVoice: env.JARVIS_EDGE_VOICE || "en-US-AriaNeural",
    },
    local: {
      python: env.JARVIS_PYTHON || "",
      device: String(env.JARVIS_LOCAL_DEVICE || "auto").toLowerCase(),
      voice: env.JARVIS_LOCAL_VOICE || "af_sarah",
      sttModel: env.JARVIS_LOCAL_STT_MODEL || "tiny.en",
    },
  }

  const cliVoice = readFlag(argv, "--voice")
  if (typeof cliVoice === "string" && cliVoice) {
    if (config.tts === "edge") config.ttsConfig.edgeVoice = cliVoice
    if (config.tts === "kokoro" || config.tts === "piper") config.local.voice = cliVoice
  }

  const text = readFlag(argv, "--text")
  if (typeof text === "string") {
    config.mode = "text"
    config.text = text
  }
  const say = readFlag(argv, "--say")
  if (typeof say === "string") {
    config.mode = "say"
    config.sayText = say
  }
  const transcribe = readFlag(argv, "--transcribe")
  if (typeof transcribe === "string") {
    config.mode = "transcribe"
    config.wavPath = transcribe
  }
  const setupLocal = readFlag(argv, "--setup-local")
  if (typeof setupLocal === "string") {
    config.mode = "setup-local"
    config.setupLocalProvider = setupLocal
    const extra = argv[argv.indexOf("--setup-local") + 2]
    if (extra && !extra.startsWith("--")) config.setupLocalTarget = extra
  }
  if (boolFlag(argv, "--panel")) config.mode = "panel"
  if (boolFlag(argv, "--models")) config.mode = "models"
  if (boolFlag(argv, "--doctor")) config.mode = "doctor"
  if (boolFlag(argv, "--listen")) config.mode = "listen"
  if (boolFlag(argv, "--wake")) config.mode = "wake"

  return config
}

export function findSidecarService(config) {
  const configuredUrl = config.sidecar.url
  if (configuredUrl) {
    return { url: configuredUrl, password: config.sidecar.password, source: "env" }
  }
  const candidates = []
  if (config.sidecar.serviceFile) candidates.push(config.sidecar.serviceFile)
  if (config.sidecar.discover === false) {
    for (const file of candidates) {
      if (!file || !existsSync(file)) continue
      try {
        const info = JSON.parse(readFileSync(file, "utf8"))
        if (info && info.url && info.password) return { url: normalizeBase(info.url), password: info.password, source: file }
      } catch {
        // Malformed service file is not fatal.
      }
    }
    return undefined
  }
  if (process.env.OPENCODE_DESKTOP_REUSE_SERVICE_FILE) candidates.push(process.env.OPENCODE_DESKTOP_REUSE_SERVICE_FILE)
  const devRoot = process.env.AXCODE_DEV_PROFILE_DIR
  if (devRoot) candidates.push(path.join(devRoot, "state", "axcode", "service-prod.json"))
  if (process.env.AXCODE_STATE_DIR) {
    candidates.push(path.join(process.env.AXCODE_STATE_DIR, "service-prod.json"))
    candidates.push(path.join(process.env.AXCODE_STATE_DIR, "service.json"))
  }
  // Match Rune's released service registration paths so auto-discovery works out of the box.
  const home = os.homedir()
  const stateRoots = [
    process.env.XDG_STATE_HOME || path.join(home, ".local", "state"),
    path.join(home, ".local", "state"),
  ]
  for (const root of stateRoots) {
    candidates.push(path.join(root, "axcode", "service-prod.json"))
    candidates.push(path.join(root, "axcode", "service.json"))
  }
  if (process.platform === "win32" && process.env.LOCALAPPDATA) {
    candidates.push(path.join(process.env.LOCALAPPDATA, "axcode", "service-prod.json"))
    candidates.push(path.join(process.env.LOCALAPPDATA, "axcode", "service.json"))
  }
  const seen = new Set()
  for (const file of candidates) {
    if (!file || seen.has(file)) continue
    seen.add(file)
    if (!existsSync(file)) continue
    try {
      const info = JSON.parse(readFileSync(file, "utf8"))
      if (info && info.url && info.password) return { url: normalizeBase(info.url), password: info.password, source: file }
    } catch {
      // Try the next candidate; a malformed service file is not fatal for discovery.
    }
  }
  return undefined
}
