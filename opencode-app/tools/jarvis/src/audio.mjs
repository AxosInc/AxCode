import { spawn, spawnSync } from "node:child_process"
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import os from "node:os"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { kokoroVoiceName, piperVoiceName, synthesizeLocalWavAsync, transcribeLocalWavAsync } from "./local.mjs"

const SCRIPT = fileURLToPath(new URL("./speech.ps1", import.meta.url))
const DEFAULT_OPENAI_BASE = "https://api.openai.com/v1"

function needsOpenAiKey(baseUrl) {
  return !baseUrl || baseUrl === DEFAULT_OPENAI_BASE
}

function powershell() {
  return process.env.JARVIS_POWERSHELL || "powershell.exe"
}

export function hasWindowsSpeech() {
  return process.platform === "win32"
}

// Every SAPI call goes through speech.ps1 with a JSON payload on stdin and one JSON line back.
export function runSpeech(mode, payload = {}, options = {}) {
  if (!hasWindowsSpeech()) {
    return { ok: false, error: "Windows speech components need Windows." }
  }
  const timeout = options.timeoutMs ?? 30000
  const result = spawnSync(
    powershell(),
    ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", SCRIPT, "-Mode", mode],
    {
      input: JSON.stringify(payload),
      encoding: "utf8",
      windowsHide: true,
      timeout,
    },
  )
  if (result.error) return { ok: false, error: result.error.message }
  const lines = String(result.stdout || "").trim().split(/\r?\n/).filter(Boolean)
  for (let i = lines.length - 1; i >= 0; i--) {
    try {
      const parsed = JSON.parse(lines[i])
      if (parsed && typeof parsed === "object") return parsed
    } catch {
      // Skip non-JSON chatter from PowerShell startup.
    }
  }
  const detail = String(result.stderr || result.stdout || "").trim()
  return { ok: false, error: detail || "PowerShell speech helper returned no JSON (exit " + result.status + ")." }
}

function must(result, label) {
  if (!result.ok) throw new Error(label + ": " + (result.error || "unknown error"))
  return result
}

export function listVoices() {
  return runSpeech("voices")
}

export function listRecognizers() {
  return runSpeech("recognizers")
}

export function synthesizeToFile({ text, outFile, voice, rate }) {
  return must(runSpeech("tts", { text, outFile, voice, rate }, { timeoutMs: 60000 }), "TTS (SAPI)")
}

export function speakSapi({ text, voice, rate }) {
  return must(runSpeech("tts", { text, voice, rate }, { timeoutMs: 120000 }), "TTS (SAPI)")
}

export function recognizeWav({ wavPath, culture = "en-US" }) {
  return must(runSpeech("stt", { wavPath, culture }, { timeoutMs: 60000 }), "STT (SAPI)")
}

export function recognizeMic({ timeoutMs = 10000, culture = "en-US" }) {
  return must(runSpeech("stt", { timeoutMs, culture }, { timeoutMs: timeoutMs + 20000 }), "STT (SAPI)")
}

export function recordWav({ outFile, seconds = 6, sampleRate = 16000, device = -1 }) {
  return must(runSpeech("record", { outFile, seconds, sampleRate, device }, { timeoutMs: seconds * 1000 + 30000 }), "microphone capture")
}

export function playWav(file) {
  return must(runSpeech("play-wav", { file }, { timeoutMs: 120000 }), "WAV playback")
}

export function playMedia(file) {
  return runSpeech("play-media", { file, timeoutMs: 60000 }, { timeoutMs: 75000 })
}

function resolveTts(config) {
  const choice = config.tts
  if (choice && choice !== "auto") return choice
  if (hasWindowsSpeech()) return "sapi"
  if (config.ttsConfig.apiKey || (config.ttsConfig.baseUrl && config.ttsConfig.baseUrl !== DEFAULT_OPENAI_BASE)) return "openai"
  return "none"
}

function resolveStt(config) {
  const choice = config.stt
  if (choice && choice !== "auto") return choice
  if (hasWindowsSpeech()) return "sapi"
  if (config.sttConfig.apiKey || (config.sttConfig.baseUrl && config.sttConfig.baseUrl !== DEFAULT_OPENAI_BASE)) return "openai"
  return "none"
}

function speechVoice(config, provider) {
  if (provider === "edge") return config.ttsConfig.edgeVoice
  if (provider === "openai") return config.ttsConfig.voice
  if (provider === "kokoro") return kokoroVoiceName(config)
  if (provider === "piper") return piperVoiceName(config)
  return config.voice
}

export function ttsProvider(config) {
  return resolveTts(config)
}

export function sttProvider(config) {
  return resolveStt(config)
}

async function openaiTts(config, text, outFile) {
  if (!config.ttsConfig.apiKey && needsOpenAiKey(config.ttsConfig.baseUrl)) {
    throw new Error("TTS (OpenAI) needs JARVIS_TTS_API_KEY or JARVIS_LLM_API_KEY.")
  }
  const headers = { "Content-Type": "application/json" }
  if (config.ttsConfig.apiKey) headers.Authorization = "Bearer " + config.ttsConfig.apiKey
  const response = await fetch(config.ttsConfig.baseUrl + "/audio/speech", {
    method: "POST",
    headers,
    body: JSON.stringify({
      model: config.ttsConfig.model,
      input: text,
      voice: speechVoice(config, "openai"),
      response_format: "wav",
    }),
  })
  if (!response.ok) throw new Error("TTS (OpenAI) failed: HTTP " + response.status + " " + (await response.text()).slice(0, 300))
  const bytes = Buffer.from(await response.arrayBuffer())
  if (outFile) {
    writeFileSync(outFile, bytes)
    return outFile
  }
  const dir = mkdtempSync(path.join(os.tmpdir(), "axcode-jarvis-tts-"))
  const temp = path.join(dir, "speech.wav")
  try {
    writeFileSync(temp, bytes)
    playWav(temp)
    return temp
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

async function edgeTts(config, text, outFile) {
  const command = process.env.JARVIS_EDGE_TTS || "edge-tts"
  const dir = outFile ? null : mkdtempSync(path.join(os.tmpdir(), "axcode-jarvis-edge-"))
  const target = outFile || path.join(dir, "speech.mp3")
  const result = spawnSync(
    command,
    ["--voice", speechVoice(config, "edge"), "--text", text, "--write-media", target],
    { encoding: "utf8", windowsHide: true, timeout: 120000, shell: process.platform === "win32" },
  )
  if (result.error || result.status !== 0) {
    if (dir) rmSync(dir, { recursive: true, force: true })
    const detail = result.error ? result.error.message : String(result.stderr || result.stdout || "").trim()
    throw new Error("TTS (edge-tts) failed (install edge-tts or set JARVIS_EDGE_TTS): " + (detail || "exit " + result.status))
  }
  if (outFile) return outFile
  try {
    const played = playMedia(target)
    if (!played.ok) throw new Error("Could not play edge-tts output: " + (played.error || "playback failed"))
    return target
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

export async function speak(config, text, { outFile } = {}) {
  const provider = resolveTts(config)
  if (provider === "none") return { provider, spoken: false }
  if (provider === "sapi") {
    if (!hasWindowsSpeech()) throw new Error("TTS (SAPI) needs Windows.")
    if (outFile) {
      synthesizeToFile({ text, outFile, voice: config.voice, rate: config.rate })
      return { provider, spoken: false, outFile }
    }
    speakSapi({ text, voice: config.voice, rate: config.rate })
    return { provider, spoken: true }
  }
  if (provider === "openai") {
    const file = await openaiTts(config, text, outFile)
    return { provider, spoken: !outFile, outFile: outFile || undefined, file }
  }
  if (provider === "edge") {
    const file = await edgeTts(config, text, outFile)
    return { provider, spoken: !outFile, outFile: outFile || undefined, file }
  }
  if (provider === "kokoro" || provider === "piper") return localTts(config, provider, text, outFile)
  throw new Error("Unknown TTS provider: " + provider)
}

async function localTts(config, provider, text, outFile, { signal } = {}) {
  const dir = outFile ? null : mkdtempSync(path.join(os.tmpdir(), "axcode-jarvis-local-tts-"))
  const target = outFile || path.join(dir, "speech.wav")
  try {
    await synthesizeLocalWavAsync(config, provider, text, target, { rate: config.rate, signal, voice: speechVoice(config, provider) })
    if (outFile) return { provider, spoken: false, outFile, file: outFile }
    await playWavAsync(target, { signal })
    return { provider, spoken: true, file: target }
  } finally {
    if (dir) rmSync(dir, { recursive: true, force: true })
  }
}

export function listInputDevices() {
  return runSpeech("devices")
}

// Async variants used by the panel server: they keep the event loop free and can be cancelled.
export function runSpeechAsync(mode, payload = {}, { timeoutMs = 30000, signal } = {}) {
  if (!hasWindowsSpeech()) return Promise.resolve({ ok: false, error: "Windows speech components need Windows." })
  return new Promise((resolve) => {
    const child = spawn(powershell(), ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", SCRIPT, "-Mode", mode], {
      windowsHide: true,
      stdio: ["pipe", "pipe", "pipe"],
    })
    let stdout = ""
    let stderr = ""
    let settled = false
    let timer
    const cleanup = () => {
      clearTimeout(timer)
      if (signal) signal.removeEventListener("abort", onAbort)
    }
    const finish = (value) => {
      if (settled) return
      settled = true
      cleanup()
      resolve(value)
    }
    const kill = () => {
      try {
        child.kill()
      } catch {
        // Already gone.
      }
    }
    const onAbort = () => {
      kill()
      finish({ ok: false, error: "cancelled", cancelled: true })
    }
    timer = setTimeout(() => {
      kill()
      finish({ ok: false, error: "speech helper timed out" })
    }, timeoutMs)
    if (signal) {
      if (signal.aborted) {
        kill()
        finish({ ok: false, error: "cancelled", cancelled: true })
        return
      }
      signal.addEventListener("abort", onAbort, { once: true })
    }
    child.stdout.on("data", (chunk) => {
      stdout += chunk
    })
    child.stderr.on("data", (chunk) => {
      stderr += chunk
    })
    child.on("error", (error) => finish({ ok: false, error: error.message }))
    child.on("close", (code) => {
      const lines = String(stdout || "").trim().split(/\r?\n/).filter(Boolean)
      for (let i = lines.length - 1; i >= 0; i--) {
        try {
          const parsed = JSON.parse(lines[i])
          if (parsed && typeof parsed === "object") return finish(parsed)
        } catch {
          // Skip non-JSON chatter.
        }
      }
      const detail = String(stderr || stdout || "").trim()
      finish({ ok: false, error: detail || "speech helper returned no JSON (exit " + code + ")." })
    })
    child.stdin.end(JSON.stringify(payload))
  })
}

function mustAsync(result, label) {
  if (!result.ok) {
    if (result.cancelled) {
      const error = new Error("cancelled")
      error.name = "AbortError"
      error.cancelled = true
      throw error
    }
    throw new Error(label + ": " + (result.error || "unknown error"))
  }
  return result
}

export async function listVoicesAsync() {
  return runSpeechAsync("voices", {}, { timeoutMs: 30000 })
}

export async function listRecognizersAsync() {
  return runSpeechAsync("recognizers", {}, { timeoutMs: 30000 })
}

export async function listInputDevicesAsync() {
  return runSpeechAsync("devices", {}, { timeoutMs: 30000 })
}

export async function synthesizeToFileAsync({ text, outFile, voice, rate, signal }) {
  return mustAsync(await runSpeechAsync("tts", { text, outFile, voice, rate }, { timeoutMs: 60000, signal }), "TTS (SAPI)")
}

export async function speakSapiAsync({ text, voice, rate, signal }) {
  return mustAsync(await runSpeechAsync("tts", { text, voice, rate }, { timeoutMs: 120000, signal }), "TTS (SAPI)")
}

export async function recognizeWavAsync({ wavPath, culture = "en-US", signal }) {
  return mustAsync(await runSpeechAsync("stt", { wavPath, culture }, { timeoutMs: 60000, signal }), "STT (SAPI)")
}

export async function recognizeMicAsync({ timeoutMs = 10000, culture = "en-US", signal }) {
  return mustAsync(await runSpeechAsync("stt", { timeoutMs, culture }, { timeoutMs: timeoutMs + 20000, signal }), "STT (SAPI)")
}

export async function recordWavAsync({ outFile, seconds = 6, sampleRate = 16000, device = -1, signal }) {
  return mustAsync(await runSpeechAsync("record", { outFile, seconds, sampleRate, device }, { timeoutMs: seconds * 1000 + 30000, signal }), "microphone capture")
}

export async function playWavAsync(file, { signal } = {}) {
  return mustAsync(await runSpeechAsync("play-wav", { file }, { timeoutMs: 120000, signal }), "WAV playback")
}

export async function playMediaAsync(file, { signal, timeoutMs = 60000 } = {}) {
  return runSpeechAsync("play-media", { file, timeoutMs }, { timeoutMs: timeoutMs + 15000, signal })
}

function combinedSignal(signal, ms) {
  const timeout = AbortSignal.timeout(ms)
  if (!signal) return timeout
  return typeof AbortSignal.any === "function" ? AbortSignal.any([signal, timeout]) : signal
}

async function openaiTtsAsync(config, text, outFile, signal) {
  if (!config.ttsConfig.apiKey && needsOpenAiKey(config.ttsConfig.baseUrl)) {
    throw new Error("TTS (OpenAI) needs JARVIS_TTS_API_KEY or JARVIS_LLM_API_KEY.")
  }
  const headers = { "Content-Type": "application/json" }
  if (config.ttsConfig.apiKey) headers.Authorization = "Bearer " + config.ttsConfig.apiKey
  const response = await fetch(config.ttsConfig.baseUrl + "/audio/speech", {
    method: "POST",
    headers,
    body: JSON.stringify({
      model: config.ttsConfig.model,
      input: text,
      voice: speechVoice(config, "openai"),
      response_format: "wav",
    }),
    signal: combinedSignal(signal, 120000),
  })
  if (!response.ok) throw new Error("TTS (OpenAI) failed: HTTP " + response.status + " " + (await response.text()).slice(0, 300))
  const bytes = Buffer.from(await response.arrayBuffer())
  if (outFile) {
    writeFileSync(outFile, bytes)
    return outFile
  }
  const dir = mkdtempSync(path.join(os.tmpdir(), "axcode-jarvis-tts-"))
  const temp = path.join(dir, "speech.wav")
  try {
    writeFileSync(temp, bytes)
    await playWavAsync(temp, { signal })
    return temp
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

async function edgeTtsAsync(config, text, outFile, signal) {
  const command = process.env.JARVIS_EDGE_TTS || "edge-tts"
  const dir = outFile ? null : mkdtempSync(path.join(os.tmpdir(), "axcode-jarvis-edge-"))
  const target = outFile || path.join(dir, "speech.mp3")
  const exitCode = await new Promise((resolve, reject) => {
    const child = spawn(command, ["--voice", speechVoice(config, "edge"), "--text", text, "--write-media", target], {
      windowsHide: true,
      shell: process.platform === "win32",
      stdio: ["ignore", "ignore", "pipe"],
    })
    let stderr = ""
    child.stderr.on("data", (chunk) => {
      stderr += chunk
    })
    const onAbort = () => {
      try {
        child.kill()
      } catch {
        // Already gone.
      }
    }
    if (signal) {
      if (signal.aborted) onAbort()
      else signal.addEventListener("abort", onAbort, { once: true })
    }
    child.on("error", (error) => reject(new Error("TTS (edge-tts) failed (install edge-tts or set JARVIS_EDGE_TTS): " + error.message)))
    child.on("close", (code) => {
      if (signal) signal.removeEventListener("abort", onAbort)
      if (code !== 0) reject(new Error("TTS (edge-tts) failed (install edge-tts or set JARVIS_EDGE_TTS): " + (stderr.trim() || "exit " + code)))
      else resolve(code)
    })
  })
  if (exitCode !== 0) return ""
  if (outFile) return outFile
  try {
    const played = await playMediaAsync(target, { signal })
    if (!played.ok) throw new Error("Could not play edge-tts output: " + (played.error || "playback failed"))
    return target
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

// Cancellable equivalent of speak() used by the panel's "stop speaking" control.
export async function speakAsync(config, text, { outFile, signal } = {}) {
  const provider = resolveTts(config)
  if (provider === "none") return { provider, spoken: false }
  if (provider === "sapi") {
    if (!hasWindowsSpeech()) throw new Error("TTS (SAPI) needs Windows.")
    if (outFile) {
      await synthesizeToFileAsync({ text, outFile, voice: config.voice, rate: config.rate, signal })
      return { provider, spoken: false, outFile }
    }
    await speakSapiAsync({ text, voice: config.voice, rate: config.rate, signal })
    return { provider, spoken: true }
  }
  if (provider === "openai") {
    const file = await openaiTtsAsync(config, text, outFile, signal)
    return { provider, spoken: !outFile, outFile: outFile || undefined, file }
  }
  if (provider === "edge") {
    const file = await edgeTtsAsync(config, text, outFile, signal)
    return { provider, spoken: !outFile, outFile: outFile || undefined, file }
  }
  if (provider === "kokoro" || provider === "piper") return localTts(config, provider, text, outFile, { signal })
  throw new Error("Unknown TTS provider: " + provider)
}

async function openaiTranscribe(config, wavPath, signal) {
  if (!config.sttConfig.apiKey && needsOpenAiKey(config.sttConfig.baseUrl)) {
    throw new Error("STT (OpenAI) needs JARVIS_STT_API_KEY or JARVIS_LLM_API_KEY.")
  }
  const form = new FormData()
  form.set("file", new Blob([readFileSync(wavPath)], { type: "audio/wav" }), path.basename(wavPath))
  form.set("model", config.sttConfig.model)
  const language = String(config.sttConfig.culture || "").split("-")[0].toLowerCase()
  if (language) form.set("language", language)
  const headers = {}
  if (config.sttConfig.apiKey) headers.Authorization = "Bearer " + config.sttConfig.apiKey
  const response = await fetch(config.sttConfig.baseUrl + "/audio/transcriptions", {
    method: "POST",
    headers,
    body: form,
    signal: combinedSignal(signal, 120000),
  })
  if (!response.ok) throw new Error("STT (OpenAI) failed: HTTP " + response.status + " " + (await response.text()).slice(0, 300))
  const data = await response.json()
  return { text: String(data.text || "").trim(), confidence: undefined }
}

export async function transcribeFile(config, wavPath, { signal } = {}) {
  const provider = resolveStt(config)
  if (provider === "sapi") {
    return { text: String(recognizeWav({ wavPath, culture: config.sttConfig.culture }).text || "").trim(), provider }
  }
  if (provider === "openai") {
    const result = await openaiTranscribe(config, wavPath, signal)
    return { text: result.text, provider }
  }
  if (provider === "faster-whisper" || provider === "moonshine") {
    const result = await transcribeLocalWavAsync(config, provider, wavPath, { culture: config.sttConfig.culture, signal })
    return { text: String(result.text || "").trim(), provider }
  }
  throw new Error("No STT provider is available. Use --stt sapi on Windows, faster-whisper, moonshine, or configure an OpenAI-compatible STT endpoint.")
}

export async function listenOnce(config) {
  const provider = resolveStt(config)
  if (provider === "sapi") {
    if (!hasWindowsSpeech()) throw new Error("STT (SAPI) needs Windows.")
    const result = recognizeMic({ timeoutMs: config.listenTimeoutMs, culture: config.sttConfig.culture })
    return { text: String(result.text || "").trim(), provider, confidence: result.confidence }
  }
  if (provider === "openai" || provider === "faster-whisper" || provider === "moonshine") {
    if (!hasWindowsSpeech()) throw new Error("Microphone capture needs Windows (winmm).")
    const dir = mkdtempSync(path.join(os.tmpdir(), "axcode-jarvis-stt-"))
    const wav = path.join(dir, "mic.wav")
    try {
      recordWav({ outFile: wav, seconds: config.recordSeconds })
      if (provider === "openai") {
        const result = await openaiTranscribe(config, wav)
        return { text: result.text, provider }
      }
      const result = await transcribeLocalWavAsync(config, provider, wav, { culture: config.sttConfig.culture })
      return { text: String(result.text || "").trim(), provider }
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  }
  throw new Error("No STT provider is available. Configure --stt or JARVIS_STT.")
}

export function speechAvailability() {
  if (!hasWindowsSpeech()) return { ok: false, error: "Not Windows." }
  const result = runSpeech("voices", {}, { timeoutMs: 30000 })
  return result.ok ? { ok: true, voices: result.voices || [] } : { ok: false, error: result.error }
}

export function recognizerAvailability() {
  const result = listRecognizers()
  return result.ok ? { ok: true, recognizers: result.recognizers || [] } : { ok: false, error: result.error }
}

