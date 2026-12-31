#!/usr/bin/env bun
import readline from "node:readline"
import { loadConfig, USAGE, findSidecarService } from "./src/config.mjs"
import { createBackend, discoverCatalog, resolveBackendName, commandExists, modelWithThinking } from "./src/backend.mjs"
import { findSystemPython, localStatus, prepareLocal, piperVoiceName, kokoroVoiceName, localSttModel } from "./src/local.mjs"
import { Assistant } from "./src/assistant.mjs"
import { ConversationHistory } from "./src/history.mjs"
import { startPanel } from "./src/panel.mjs"
import {
  speak,
  transcribeFile,
  listenOnce,
  speechAvailability,
  recognizerAvailability,
  ttsProvider,
  sttProvider,
  hasWindowsSpeech,
} from "./src/audio.mjs"

function out(line = "") {
  process.stdout.write(line + "\n")
}

function err(line) {
  process.stderr.write(line + "\n")
}

function speakReply(config, text) {
  if (config.noSpeak || config.dryRun) return Promise.resolve()
  return speak(config, text).catch((error) => {
    err("[tts] " + (error?.message || String(error)))
  })
}

function backendSummary(config) {
  try {
    const name = resolveBackendName(config)
    const backend = createBackend(config)
    return { name, description: backend.describe() }
  } catch (error) {
    return { name: "unavailable", description: error?.message || String(error) }
  }
}

async function doctor(config) {
  out("jarvis doctor")
  out("  platform:      " + process.platform + " " + process.arch)
  out("  state dir:     " + config.stateDir)
  out("  backend:       " + config.backend + " -> " + backendSummary(config).description)
  out("  tts provider:  " + ttsProvider(config))
  out("  stt provider:  " + sttProvider(config))
  out("  windows speech:" + (hasWindowsSpeech() ? " yes" : " no"))
  if (hasWindowsSpeech()) {
    const voices = speechAvailability()
    if (voices.ok) out("  sapi voices:   " + voices.voices.map((v) => v.name + " (" + v.culture + ")").join(", "))
    else out("  sapi voices:   unavailable (" + voices.error + ")")
    const rec = recognizerAvailability()
    if (rec.ok) out("  recognizers:   " + (rec.recognizers.length ? rec.recognizers.map((r) => r.id + " (" + r.culture + ")").join(", ") : "none installed"))
    else out("  recognizers:   unavailable (" + rec.error + ")")
  }
  const sidecar = findSidecarService(config)
  out("  sidecar:       " + (sidecar ? sidecar.url + " from " + sidecar.source : "not configured"))
  out("  cli command:   " + config.cli.cmd + (commandExists(config.cli.cmd) ? " (found)" : " (not found)"))
  out("  llm endpoint:  " + config.llm.baseUrl + " model=" + config.llm.model + (config.llm.key ? " (key set)" : " (no key)"))
  out("  model ref:     " + (modelWithThinking(config.modelRef, config.thinkingLevel) || "(backend default)"))
  out("  python:        " + (findSystemPython(config) || "not found"))
  try {
    const local = await localStatus(config)
    for (const [name, info] of Object.entries(local.providers || {})) {
      out("  local " + name.padEnd(17) + (info.ready ? "ready" : "not ready") + " — " + info.hint)
    }
  } catch (error) {
    out("  local models:  " + (error?.message || String(error)))
  }
}

async function runModels(config) {
  try {
    const catalog = await discoverCatalog(config)
    out("model catalog source: " + catalog.source)
    if (!catalog.models.length) {
      out("(no models reported)")
      return
    }
    for (const model of catalog.models) {
      const context = model.context ? " [" + model.context + " ctx]" : ""
      out(model.ref + context + (model.variants.length ? "  variants: " + model.variants.join(", ") : ""))
    }
  } catch (error) {
    err("models: " + (error?.message || String(error)))
    process.exitCode = 1
  }
}

async function runSetupLocal(config) {
  const provider = config.setupLocalProvider
  const target = config.setupLocalTarget
  const options = {}
  if (provider === "piper") options.voice = target || piperVoiceName(config)
  else if (provider === "faster-whisper" || provider === "moonshine") options.model = target || localSttModel(config, provider)
  else if (provider === "kokoro" && target) {
    config.local = { ...config.local, voice: target }
    options.voice = target
  }
  out("Setting up local provider " + provider + (target ? " (" + target + ")" : "") + " in " + config.stateDir + " ...")
  try {
    const status = await prepareLocal(config, provider, {
      ...options,
      onProgress: (message) => out("[local] " + message),
    })
    const info = status.providers?.[provider]
    out((info?.ready ? "Ready: " : "Finished: ") + provider + (info?.hint ? " — " + info.hint : ""))
  } catch (error) {
    err("setup-local: " + (error?.message || String(error)))
    process.exitCode = 1
  }
}

async function runOneShot(config) {
  const backend = createBackend(config)
  const history = new ConversationHistory({ dir: config.stateDir, maxMessages: config.maxHistory })
  const assistant = new Assistant({ config, backend, history })
  const reply = await assistant.send(config.text)
  out(reply)
  await speakReply(config, reply)
  assistant.close()
}

function printHistoryLine(message) {
  out(message.role + ": " + message.content)
}

async function runInteractive(config) {
  const backend = createBackend(config)
  const history = new ConversationHistory({ dir: config.stateDir, maxMessages: config.maxHistory })
  const assistant = new Assistant({ config, backend, history })

  out("Jarvis ready. backend=" + backend.describe() + " | tts=" + ttsProvider(config) + " | stt=" + sttProvider(config))
  if (!config.dryRun) out("Press Enter to talk, or type a prompt. /reset, /history, /quit.")

  const rl = readline.createInterface({ input: process.stdin, output: process.stdout })
  let closed = false
  rl.on("close", () => {
    closed = true
  })
  rl.on("SIGINT", () => {
    closed = true
    rl.close()
  })

  while (!closed) {
    let line
    try {
      line = await rl.question(config.dryRun ? "you> " : "[Enter to talk | /quit]> ")
    } catch {
      break
    }
    if (closed && line === undefined) break
    const input = String(line ?? "").trim()

    if (input === "/quit" || input === "/exit") break
    if (input === "/reset") {
      assistant.reset()
      out("History cleared.")
      continue
    }
    if (input === "/history") {
      const messages = history.prior()
      if (!messages.length) out("(empty)")
      for (const message of messages) printHistoryLine(message)
      continue
    }
    if (input === "/help") {
      out("Commands: /reset, /history, /quit. Type a prompt or press Enter to capture speech.")
      continue
    }

    let prompt = input
    if (!input) {
      if (config.dryRun) continue
      process.stdout.write("Listening... ")
      try {
        const heard = await listenOnce(config)
        prompt = heard.text
        if (!prompt) {
          out("(no speech recognized)")
          continue
        }
        out("you: " + prompt)
      } catch (error) {
        out("")
        err("[stt] " + (error?.message || String(error)))
        continue
      }
    } else {
      out("you: " + prompt)
    }

    try {
      const reply = await assistant.send(prompt)
      out("Jarvis: " + reply)
      await speakReply(config, reply)
    } catch (error) {
      err("[backend] " + (error?.message || String(error)))
    }
  }

  try {
    rl.close()
  } catch {
    // Already closed.
  }
  assistant.close()
  out("Bye.")
}

async function runWake(config) {
  const backend = createBackend(config)
  const history = new ConversationHistory({ dir: config.stateDir, maxMessages: config.maxHistory })
  const assistant = new Assistant({ config, backend, history })
  const wake = config.wakeWord
  out("Listening for wake word '" + wake + "' (Ctrl+C to exit). backend=" + backend.describe())
  let stop = false
  process.on("SIGINT", () => {
    stop = true
  })

  while (!stop) {
    let heard
    try {
      heard = await listenOnce(config)
    } catch (error) {
      err("[stt] " + (error?.message || String(error)))
      break
    }
    if (stop) break
    const text = (heard.text || "").trim()
    if (!text) continue
    const lower = text.toLowerCase()
    if (!lower.includes(wake)) continue

    let prompt = text.replace(new RegExp("^.*?\\b" + wake + "\\b[,\\s]*", "i"), "").trim()
    if (!prompt) {
      out("you: " + wake)
      process.stdout.write("Listening... ")
      try {
        const next = await listenOnce(config)
        prompt = (next.text || "").trim()
      } catch (error) {
        err("[stt] " + (error?.message || String(error)))
        break
      }
      if (!prompt) {
        out("(no speech recognized)")
        continue
      }
    }
    out("you: " + prompt)
    try {
      const reply = await assistant.send(prompt)
      out("Jarvis: " + reply)
      await speakReply(config, reply)
    } catch (error) {
      err("[backend] " + (error?.message || String(error)))
    }
  }

  assistant.close()
  out("Bye.")
}

async function runPanel(config) {
  const panel = await startPanel({ config, port: config.panelPort })
  out("Jarvis HUD panel: " + panel.url)
  out("  state dir: " + config.stateDir)
  out("  backend:   " + panel.controller.backendInfo.description)
  out("  model:     " + (modelWithThinking(panel.controller.config.modelRef, panel.controller.config.thinkingLevel) || "(backend default)"))
  out("  tts:       " + panel.controller.effective().ttsProvider + " | stt: " + panel.controller.effective().sttProvider)
  out("Press Ctrl+C to stop.")
  await new Promise((resolve) => {
    const stop = () => {
      try {
        panel.close()
      } finally {
        resolve()
      }
    }
    process.once("SIGINT", stop)
    process.once("SIGTERM", stop)
  })
}

async function main() {
  const config = loadConfig(process.argv.slice(2), process.env)

  if (config.help) {
    out(USAGE)
    return
  }
  if (config.mode === "panel") {
    await runPanel(config)
    return
  }
  if (config.mode === "doctor") {
    await doctor(config)
    return
  }
  if (config.mode === "models") {
    await runModels(config)
    return
  }
  if (config.mode === "setup-local") {
    await runSetupLocal(config)
    return
  }
  if (config.mode === "say") {
    const result = await speak(config, config.sayText, { outFile: config.outFile || undefined })
    out(result.outFile ? "wrote " + result.outFile + " (" + result.provider + ")" : "spoke " + config.sayText.length + " chars (" + result.provider + ")")
    return
  }
  if (config.mode === "transcribe") {
    const result = await transcribeFile(config, config.wavPath)
    out(result.text)
    return
  }
  if (config.mode === "listen") {
    const result = await listenOnce(config)
    out(result.text)
    return
  }
  if (config.mode === "text") {
    await runOneShot(config)
    return
  }
  if (config.mode === "wake") {
    await runWake(config)
    return
  }
  await runInteractive(config)
}

main().catch((error) => {
  err("jarvis: " + (error?.message || String(error)))
  process.exitCode = 1
})
