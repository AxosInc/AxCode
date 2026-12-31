import { spawn, spawnSync } from "node:child_process"
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs"
import path from "node:path"
import { fileURLToPath } from "node:url"

const HERE = path.dirname(fileURLToPath(import.meta.url))

export const KOKORO_MODEL_URL = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/kokoro-v1.0.int8.onnx"
export const KOKORO_VOICES_URL = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/voices-v1.0.bin"
export const PIPER_BASE_URL = "https://huggingface.co/rhasspy/piper-voices/resolve/main/"

const PACKAGES = {
  kokoro: { pip: "kokoro-onnx", module: "kokoro_onnx" },
  piper: { pip: "piper-tts", module: "piper_tts" },
  "faster-whisper": { pip: "faster-whisper", module: "faster_whisper" },
  moonshine: { pip: "useful-moonshine-onnx", module: "moonshine_onnx" },
}

export const LOCAL_PROVIDERS = Object.keys(PACKAGES)

export function localPaths(config) {
  const root = path.join(config.stateDir, "local")
  const venvDir = path.join(root, "venv")
  const pythonExe = process.platform === "win32" ? path.join(venvDir, "Scripts", "python.exe") : path.join(venvDir, "bin", "python")
  const modelsDir = path.join(root, "models")
  return {
    root,
    venvDir,
    pythonExe,
    modelsDir,
    kokoroDir: path.join(modelsDir, "kokoro"),
    kokoroModel: path.join(modelsDir, "kokoro", "kokoro-v1.0.int8.onnx"),
    kokoroVoices: path.join(modelsDir, "kokoro", "voices-v1.0.bin"),
    piperDir: path.join(modelsDir, "piper"),
    whisperDir: path.join(modelsDir, "faster-whisper"),
    hfHome: path.join(modelsDir, "hf"),
  }
}

export function findSystemPython(config) {
  const configured = config?.local?.python || process.env.JARVIS_PYTHON
  const candidates = [configured, "python", "python3"].filter(Boolean)
  for (const candidate of candidates) {
    const probe = spawnSync(candidate, ["--version"], { encoding: "utf8", windowsHide: true, timeout: 8000 })
    if (probe.status === 0) return candidate
  }
  return ""
}

export function piperVoiceName(config) {
  const value = String(config?.local?.voice || "").trim()
  if (/^[a-z]{2}_[A-Z]{2}-[^-]+-.+$/.test(value)) return value
  return "en_US-amy-medium"
}

export function kokoroVoiceName(config) {
  const value = String(config?.local?.voice || "").trim()
  if (/^[a-z]{2}_[a-z0-9]+$/.test(value)) return value
  return "af_sarah"
}

export function localSttModel(config, engine) {
  const value = String(config?.local?.sttModel || "").trim()
  if (engine === "moonshine") {
    if (!value || value === "whisper-1" || /^[a-z]{2}_/.test(value)) return "moonshine/tiny"
    const name = value.toLowerCase().split("/").pop()
    if (name === "base" || name === "base.en") return "moonshine/base"
    return "moonshine/tiny"
  }
  if (engine === "faster-whisper") {
    if (!value || value === "whisper-1" || value.startsWith("moonshine/") || /^[a-z]{2}_/.test(value)) return "tiny.en"
    return value
  }
  return value || "tiny.en"
}

export function piperVoiceUrl(voice, extension) {
  const match = /^([a-z]{2})_([A-Z]{2})-([^-]+)-(.+)$/.exec(voice)
  if (!match) throw new Error("Invalid Piper voice name '" + voice + "'. Expected e.g. en_US-amy-medium.")
  return PIPER_BASE_URL + match[1] + "/" + match[1] + "_" + match[2] + "/" + match[3] + "/" + match[4] + "/" + voice + "." + extension
}

function safeName(value) {
  return String(value).replace(/[^a-zA-Z0-9._-]/g, "_")
}

function localEnv(config, paths) {
  mkdirSync(paths.hfHome, { recursive: true })
  const env = {
    ...process.env,
    HF_HOME: paths.hfHome,
    HF_HUB_CACHE: path.join(paths.hfHome, "hub"),
    HF_HUB_DISABLE_TELEMETRY: "1",
    PYTHONIOENCODING: "utf-8",
  }
  const device = String(config?.local?.device || "auto").toLowerCase()
  if (device === "cpu") env.ONNX_PROVIDER = "CPUExecutionProvider"
  else if (device === "cuda" || device === "gpu") env.ONNX_PROVIDER = "CUDAExecutionProvider"
  else if (device === "directml" || device === "dml") env.ONNX_PROVIDER = "DmlExecutionProvider"
  return env
}

export function runProcess(command, args, { input, timeoutMs = 120000, env, signal, cwd, onStdout, onStderr } = {}) {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) {
      const error = new Error("cancelled")
      error.name = "AbortError"
      reject(error)
      return
    }
    const child = spawn(command, args, { windowsHide: true, env, cwd, stdio: ["pipe", "pipe", "pipe"] })
    let stdout = ""
    let stderr = ""
    let settled = false
    let timer
    const cleanup = () => {
      clearTimeout(timer)
      if (signal) signal.removeEventListener("abort", onAbort)
    }
    const finish = (fn, value) => {
      if (settled) return
      settled = true
      cleanup()
      fn(value)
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
      const error = new Error("cancelled")
      error.name = "AbortError"
      finish(reject, error)
    }
    timer = setTimeout(() => {
      kill()
      finish(reject, new Error("Process timed out after " + timeoutMs + "ms: " + command))
    }, timeoutMs)
    if (signal) signal.addEventListener("abort", onAbort, { once: true })
    child.stdout.on("data", (chunk) => {
      const text = String(chunk)
      stdout += text
      if (onStdout) onStdout(text)
    })
    child.stderr.on("data", (chunk) => {
      const text = String(chunk)
      if (stderr.length < 200000) stderr += text
      if (onStderr) onStderr(text)
    })
    child.on("error", (error) => finish(reject, new Error("Could not start " + command + ": " + error.message)))
    child.on("close", (code) => finish(resolve, { status: code, stdout, stderr }))
    if (input !== undefined) child.stdin.end(input)
    else child.stdin.end()
  })
}

function parseJsonLine(stdout) {
  const lines = String(stdout || "").trim().split(/\r?\n/).filter(Boolean)
  for (let i = lines.length - 1; i >= 0; i--) {
    try {
      const parsed = JSON.parse(lines[i])
      if (parsed && typeof parsed === "object") return parsed
    } catch {
      // Skip stray output from native libraries.
    }
  }
  return undefined
}

async function runLocalScript(config, script, payload, { timeoutMs = 120000, signal, onStderr } = {}) {
  const paths = localPaths(config)
  if (!existsSync(paths.pythonExe)) {
    throw new Error("Local model runtime is not installed. Use the panel setup button or run: bun run main.mjs --setup-local " + (script === "local_tts.py" ? "kokoro" : "faster-whisper"))
  }
  mkdirSync(paths.hfHome, { recursive: true })
  const result = await runProcess(paths.pythonExe, [path.join(HERE, script)], {
    input: JSON.stringify(payload),
    timeoutMs,
    env: localEnv(config, paths),
    signal,
    onStderr,
  })
  const parsed = parseJsonLine(result.stdout)
  if (parsed && parsed.ok === false) throw new Error(parsed.error || "Local model failed.")
  if (!parsed) {
    const detail = (result.stderr || result.stdout || "").trim().slice(-600)
    throw new Error("Local model helper returned no JSON (exit " + result.status + "). " + detail)
  }
  return parsed
}

export async function synthesizeLocalWavAsync(config, engine, text, outFile, { rate = 0, signal, voice, device } = {}) {
  const paths = localPaths(config)
  mkdirSync(path.dirname(outFile), { recursive: true })
  const numericRate = Number(rate) || 0
  const speed = Math.max(0.5, Math.min(2.0, 1 + numericRate * 0.05))
  const payload = {
    action: "synthesize",
    engine,
    text,
    outFile,
    speed,
    device: device || config.local?.device || "auto",
  }
  if (engine === "kokoro") {
    payload.modelPath = paths.kokoroModel
    payload.voicesPath = paths.kokoroVoices
    payload.voice = voice || kokoroVoiceName(config)
    if (!existsSync(paths.kokoroModel) || !existsSync(paths.kokoroVoices)) {
      throw new Error("Kokoro model files are missing. Run setup for Kokoro in the panel or: bun run main.mjs --setup-local kokoro")
    }
  } else if (engine === "piper") {
    const voiceName = voice || piperVoiceName(config)
    payload.voice = voiceName
    payload.modelPath = path.join(paths.piperDir, voiceName + ".onnx")
    if (!existsSync(payload.modelPath)) {
      throw new Error("Piper voice '" + voiceName + "' is not downloaded. Run setup for Piper in the panel or: bun run main.mjs --setup-local piper " + voiceName)
    }
  } else {
    throw new Error("Unknown local TTS engine: " + engine)
  }
  return runLocalScript(config, "local_tts.py", payload, { timeoutMs: 180000, signal })
}

export async function transcribeLocalWavAsync(config, engine, wavPath, { culture = "en-US", signal } = {}) {
  const paths = localPaths(config)
  const model = localSttModel(config, engine)
  const payload = {
    action: "transcribe",
    engine,
    model,
    wavPath,
    culture,
    device: config.local?.device || "auto",
    downloadRoot: paths.whisperDir,
    precision: "quantized",
  }
  mkdirSync(paths.whisperDir, { recursive: true })
  return runLocalScript(config, "local_stt.py", payload, { timeoutMs: 300000, signal })
}

function moduleInstalled(paths, pythonExe, module) {
  const probe = spawnSync(pythonExe, ["-c", "import importlib.util,sys; sys.exit(0 if importlib.util.find_spec('" + module + "') else 1)"], {
    windowsHide: true,
    timeout: 10000,
    env: { ...process.env, PYTHONIOENCODING: "utf-8" },
  })
  return probe.status === 0
}

export async function localStatus(config) {
  const paths = localPaths(config)
  const systemPython = findSystemPython(config)
  const venv = existsSync(paths.pythonExe)
  const providers = {}
  const voice = piperVoiceName(config)
  const kokoroVoice = kokoroVoiceName(config)
  const whisperModel = localSttModel(config, "faster-whisper")
  const moonshineModel = localSttModel(config, "moonshine")
  const moduleState = {}
  if (venv) {
    for (const [provider, info] of Object.entries(PACKAGES)) moduleState[provider] = moduleInstalled(paths, paths.pythonExe, info.module)
  }
  const kokoroModels = existsSync(paths.kokoroModel) && existsSync(paths.kokoroVoices)
  const piperModels = existsSync(path.join(paths.piperDir, voice + ".onnx")) && existsSync(path.join(paths.piperDir, voice + ".onnx.json"))
  const whisperMarker = existsSync(path.join(paths.whisperDir, ".ready-" + safeName(whisperModel)))
  const moonshineMarker = existsSync(path.join(paths.modelsDir, ".ready-moonshine-" + safeName(moonshineModel)))
  providers.kokoro = {
    installed: Boolean(moduleState.kokoro),
    models: kokoroModels,
    ready: Boolean(moduleState.kokoro && kokoroModels),
    voice: kokoroVoice,
    kind: "tts",
    hint: !venv ? "Python venv not created yet" : !moduleState.kokoro ? "kokoro-onnx not installed" : !kokoroModels ? "Model files not downloaded (~142 MB)" : "Ready (Kokoro-82M int8 ONNX)",
  }
  providers.piper = {
    installed: Boolean(moduleState.piper),
    models: piperModels,
    ready: Boolean(moduleState.piper && piperModels),
    voice,
    kind: "tts",
    hint: !venv ? "Python venv not created yet" : !moduleState.piper ? "piper-tts not installed" : !piperModels ? "Voice " + voice + " not downloaded (~63 MB)" : "Ready (Piper " + voice + ")",
  }
  providers["faster-whisper"] = {
    installed: Boolean(moduleState["faster-whisper"]),
    models: whisperMarker,
    ready: Boolean(moduleState["faster-whisper"]),
    model: whisperModel,
    kind: "stt",
    hint: !venv ? "Python venv not created yet" : !moduleState["faster-whisper"] ? "faster-whisper not installed" : !whisperMarker ? "Runtime ready; model " + whisperModel + " downloads on first use" : "Ready (faster-whisper " + whisperModel + ")",
  }
  providers.moonshine = {
    installed: Boolean(moduleState.moonshine),
    models: moonshineMarker,
    ready: Boolean(moduleState.moonshine),
    model: moonshineModel,
    kind: "stt",
    hint: !venv ? "Python venv not created yet" : !moduleState.moonshine ? "useful-moonshine-onnx not installed" : !moonshineMarker ? "Runtime ready; model " + moonshineModel + " downloads on first use" : "Ready (Moonshine " + moonshineModel + ")",
  }
  return {
    python: systemPython,
    venv,
    venvPython: paths.pythonExe,
    root: paths.root,
    providers,
  }
}

async function ensureVenv(config, onProgress) {
  const paths = localPaths(config)
  if (existsSync(paths.pythonExe)) return paths
  const systemPython = findSystemPython(config)
  if (!systemPython) {
    throw new Error("Python 3.10+ was not found. Install Python or set JARVIS_PYTHON to its executable.")
  }
  mkdirSync(paths.root, { recursive: true })
  onProgress?.("Creating Python virtual environment in " + paths.venvDir)
  const result = await runProcess(systemPython, ["-m", "venv", paths.venvDir], { timeoutMs: 180000, env: { ...process.env, PYTHONIOENCODING: "utf-8" } })
  if (result.status !== 0 || !existsSync(paths.pythonExe)) {
    throw new Error("Could not create Python venv: " + (result.stderr || result.stdout || "").trim().slice(-400))
  }
  return paths
}

async function downloadFile(url, dest, onProgress, label) {
  if (existsSync(dest)) return dest
  mkdirSync(path.dirname(dest), { recursive: true })
  const temp = dest + ".part"
  onProgress?.("Downloading " + (label || path.basename(dest)) + " ...")
  const response = await fetch(url, { redirect: "follow", headers: { "User-Agent": "axcode-jarvis" }, signal: AbortSignal.timeout(600000) })
  if (!response.ok) throw new Error("Download failed (HTTP " + response.status + "): " + url)
  const bytes = Buffer.from(await response.arrayBuffer())
  if (!bytes.length) throw new Error("Download returned 0 bytes: " + url)
  writeFileSync(temp, bytes)
  renameSync(temp, dest)
  onProgress?.("Downloaded " + (label || path.basename(dest)) + " (" + (bytes.length / 1048576).toFixed(1) + " MB)")
  return dest
}

export async function prepareLocal(config, provider, options = {}) {
  const packageInfo = PACKAGES[provider]
  if (!packageInfo) throw new Error("Unknown local provider: " + provider)
  const onProgress = options.onProgress || (() => {})
  const paths = await ensureVenv(config, onProgress)
  let device = ""
  if (!moduleInstalled(paths, paths.pythonExe, packageInfo.module)) {
    onProgress("Installing Python package " + packageInfo.pip + " ...")
    const result = await runProcess(
      paths.pythonExe,
      ["-m", "pip", "install", "--disable-pip-version-check", "--no-input", packageInfo.pip],
      { timeoutMs: 900000, env: localEnv(config, paths), onStdout: (text) => { const line = text.trim().split(/\r?\n/).pop(); if (line) onProgress(line.slice(0, 160)) } },
    )
    if (result.status !== 0) throw new Error("pip install " + packageInfo.pip + " failed: " + (result.stderr || result.stdout).trim().slice(-600))
  }
  if (provider === "kokoro") {
    await downloadFile(KOKORO_MODEL_URL, paths.kokoroModel, onProgress, "kokoro-v1.0.int8.onnx")
    await downloadFile(KOKORO_VOICES_URL, paths.kokoroVoices, onProgress, "voices-v1.0.bin")
  } else if (provider === "piper") {
    const voice = options.voice || piperVoiceName(config)
    if (!/^[a-z]{2}_[A-Z]{2}-[^-]+-.+$/.test(voice)) throw new Error("Invalid Piper voice '" + voice + "'. Use a name like en_US-amy-medium.")
    await downloadFile(piperVoiceUrl(voice, "onnx"), path.join(paths.piperDir, voice + ".onnx"), onProgress, voice + ".onnx")
    await downloadFile(piperVoiceUrl(voice, "onnx.json"), path.join(paths.piperDir, voice + ".onnx.json"), onProgress, voice + ".onnx.json")
  } else if (provider === "faster-whisper") {
    const model = options.model || localSttModel(config, "faster-whisper")
    onProgress("Preparing faster-whisper model " + model + " ...")
    mkdirSync(paths.whisperDir, { recursive: true })
    const result = await runLocalScript(config, "local_stt.py", {
      action: "prepare",
      engine: "faster-whisper",
      model,
      device: config.local?.device || "auto",
      downloadRoot: paths.whisperDir,
    }, { timeoutMs: 900000 })
    if (!result.ok) throw new Error(result.error || "faster-whisper prepare failed")
    writeFileSync(path.join(paths.whisperDir, ".ready-" + safeName(model)), new Date().toISOString())
  } else if (provider === "moonshine") {
    const model = options.model || localSttModel(config, "moonshine")
    onProgress("Preparing Moonshine model " + model + " ...")
    const result = await runLocalScript(config, "local_stt.py", {
      action: "prepare",
      engine: "moonshine",
      model,
      precision: "quantized",
    }, { timeoutMs: 900000 })
    if (!result.ok) throw new Error(result.error || "Moonshine prepare failed")
    writeFileSync(path.join(paths.modelsDir, ".ready-moonshine-" + safeName(model)), new Date().toISOString())
  }
  onProgress("Ready.")
  return localStatus(config)
}

export { runLocalScript, safeName }
