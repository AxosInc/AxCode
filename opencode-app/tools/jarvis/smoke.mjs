#!/usr/bin/env bun
// Standalone smoke check: temp dirs only, never touches the real profile or installed app.
import { mkdtempSync, readFileSync, rmSync } from "node:fs"
import os from "node:os"
import path from "node:path"
import { loadConfig } from "./src/config.mjs"
import { createBackend } from "./src/backend.mjs"
import { Assistant } from "./src/assistant.mjs"
import { speak, transcribeFile, listVoices, listRecognizers, hasWindowsSpeech } from "./src/audio.mjs"

const results = []
function record(name, ok, detail = "") {
  results.push({ name, ok, detail })
  console.log((ok ? "PASS " : "FAIL ") + name + (detail ? " — " + detail : ""))
}

const dir = mkdtempSync(path.join(os.tmpdir(), "axcode-jarvis-smoke-"))
try {
  const config = loadConfig([], { ...process.env, JARVIS_BACKEND: "echo", JARVIS_STATE_DIR: dir, JARVIS_NO_SPEAK: "1" })
  const assistant = new Assistant({ config, backend: createBackend(config) })
  const reply = await assistant.send("ping")
  record("echo backend turn", reply === "pong", reply)

  if (hasWindowsSpeech()) {
    const voices = listVoices()
    record("sapi voices", Boolean(voices.ok && voices.voices?.length), voices.ok ? String(voices.voices.length) + " voice(s)" : voices.error)
    const recognizers = listRecognizers()
    record("sapi recognizers", Boolean(recognizers.ok), recognizers.ok ? String(recognizers.recognizers?.length) + " recognizer(s)" : recognizers.error)

    const englishVoice = (voices.voices || []).find((v) => String(v.culture).toLowerCase().startsWith("en"))
    const ttsConfig = loadConfig([], { ...process.env, JARVIS_TTS: "sapi", JARVIS_STT: "sapi", JARVIS_STATE_DIR: dir, ...(englishVoice ? { JARVIS_VOICE: englishVoice.name } : {}) })
    const wav = path.join(dir, "smoke.wav")
    await speak(ttsConfig, "Hello Ben, the bench is hot today.", { outFile: wav })
    const bytes = readFileSync(wav)
    const valid = bytes.subarray(0, 4).toString("ascii") === "RIFF" && bytes.length > 4000
    record("sapi tts wav", valid, bytes.length + " bytes")

    const hasEnglishRecognizer = (recognizers.recognizers || []).some((r) => r.culture === "en-US")
    if (hasEnglishRecognizer) {
      const result = await transcribeFile(ttsConfig, wav)
      record("sapi stt round trip", result.text.length > 0, JSON.stringify(result.text))
    } else {
      record("sapi stt round trip", false, "en-US recognizer not installed; skipped")
    }
  } else {
    console.log("SKIP Windows speech checks (not Windows)")
  }
} finally {
  rmSync(dir, { recursive: true, force: true })
}

const failed = results.filter((r) => !r.ok)
console.log("\n" + (results.length - failed.length) + "/" + results.length + " checks passed")
if (failed.length) process.exitCode = 1
