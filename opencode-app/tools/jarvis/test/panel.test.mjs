import { test, expect, afterAll } from "bun:test"
import { createServer } from "node:http"
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import os from "node:os"
import path from "node:path"

import { loadConfig } from "../src/config.mjs"
import { startPanel, loadPanelSettings, sanitizeSettings, buildPanelConfig } from "../src/panel.mjs"

const tempRoots = []
function tempDir(prefix) {
  const dir = mkdtempSync(path.join(os.tmpdir(), prefix))
  tempRoots.push(dir)
  return dir
}

afterAll(() => {
  for (const dir of tempRoots) rmSync(dir, { recursive: true, force: true })
})

function cleanEnv(extra = {}) {
  const base = { ...process.env }
  for (const key of Object.keys(base)) {
    if (key.startsWith("JARVIS_") || key === "AXCODE_DEV_PROFILE_DIR") delete base[key]
  }
  return { ...base, ...extra }
}

function listen(server) {
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve("http://127.0.0.1:" + server.address().port)))
}

test("panel settings sanitize, persist to stateDir, and redact the sidecar password", () => {
  const dir = tempDir("jarvis-panel-settings-")
  const config = loadConfig([], cleanEnv({ JARVIS_STATE_DIR: dir, JARVIS_BACKEND: "echo" }))
  const settings = sanitizeSettings(
    {
      inputMode: "wake",
      microphone: "2",
      sttProvider: "openai",
      sidecarUrl: "http://127.0.0.1:13422/",
      sidecarPassword: "secret",
      wakeWord: "Jarvis",
      ttsRate: 99,
      recordSeconds: 0,
      bogus: "ignored",
      backend: "cli",
    },
    loadPanelSettings(config),
  )
  expect(settings.inputMode).toBe("wake")
  expect(settings.microphone).toBe("2")
  expect(settings.backend).toBe("cli")
  expect(settings.wakeWord).toBe("jarvis")
  expect(settings.ttsRate).toBe(10)
  expect(settings.recordSeconds).toBe(1)
  expect("bogus" in settings).toBe(false)
  expect(settings.sidecarPassword).toBe("secret")

  const file = path.join(dir, "panel-settings.json")
  mkdirSync(dir, { recursive: true })
  writeFileSync(file, JSON.stringify(settings))
  const reloaded = loadPanelSettings(config)
  expect(reloaded.backend).toBe("cli")
  expect(reloaded.sidecarPassword).toBe("secret")

  // An empty password in a round-trip keeps the saved one; explicit clear removes it.
  const kept = sanitizeSettings({ sidecarPassword: "" }, reloaded)
  expect(kept.sidecarPassword).toBe("secret")
  const cleared = sanitizeSettings({ sidecarPassword: "", clearSidecarPassword: true }, reloaded)
  expect(cleared.sidecarPassword).toBe("")

  const applied = buildPanelConfig(config, { ...reloaded, sidecarUrl: "http://127.0.0.1:13422/" })
  expect(applied.backend).toBe("cli")
  expect(applied.sidecar.url).toBe("http://127.0.0.1:13422")
  expect(applied.sidecar.password).toBe("secret")
})

test("panel server serves the HUD, state, settings, echo turn, reset and SSE", async () => {
  const dir = tempDir("jarvis-panel-http-")
  const config = loadConfig([], cleanEnv({ JARVIS_STATE_DIR: dir, JARVIS_BACKEND: "echo", JARVIS_NO_SPEAK: "1" }))
  const panel = await startPanel({ config, port: 0, skipHardware: true })
  try {
    expect(panel.url.startsWith("http://127.0.0.1:")).toBe(true)
    const html = await fetch(panel.url + "/")
    expect(html.status).toBe(200)
    expect(html.headers.get("content-type")).toContain("text/html")
    const body = await html.text()
    expect(body).toContain("J.A.R.V.I.S.")
    expect(body).toContain("data-setting=\"wakeWord\"")
    expect(body).toContain("select-microphone")
    expect(body).toContain("btn-ptt")
    expect(body).not.toMatch(/[\u{1F300}-\u{1FAFF}]/u)

    const css = await fetch(panel.url + "/panel.css")
    expect(css.status).toBe(200)
    expect(await css.text()).toContain("prefers-reduced-motion")
    const js = await fetch(panel.url + "/panel.js")
    expect(js.status).toBe(200)
    expect(await js.text()).toContain("EventSource")

    const stateResponse = await fetch(panel.url + "/api/state")
    expect(stateResponse.status).toBe(200)
    const initial = await stateResponse.json()
    expect(initial.ok).toBe(true)
    expect(initial.status).toBe("idle")
    expect(initial.backend.name).toBe("echo")
    expect(initial.settings.backend).toBe("echo")
    expect(initial.settings.sidecarPassword).toBe("")
    expect(Array.isArray(initial.transcript)).toBe(true)

    const updated = await (await fetch(panel.url + "/api/settings", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ inputMode: "text", wakeWord: "Ben", speak: true, sidecarUrl: "http://127.0.0.1:9", sidecarPassword: "pw" }),
    })).json()
    expect(updated.settings.inputMode).toBe("text")
    expect(updated.settings.wakeWord).toBe("ben")
    expect(updated.settings.speak).toBe(true)
    expect(updated.settings.sidecarPassword).toBe("")
    expect(updated.effective.hasLlmKey).toBe(false)
    expect(existsSync(path.join(dir, "panel-settings.json"))).toBe(true)
    const saved = JSON.parse(readFileSync(path.join(dir, "panel-settings.json"), "utf8"))
    expect(saved.sidecarPassword).toBe("pw")
    expect(saved.wakeWord).toBe("ben")

    const turn = await (await fetch(panel.url + "/api/input", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text: "hello hud" }),
    })).json()
    expect(turn.ok).toBe(true)
    expect(turn.reply).toBe("Echo: hello hud")
    expect(turn.snapshot.transcript.map((entry) => entry.role)).toEqual(["user", "jarvis"])
    expect(turn.snapshot.transcript[1].text).toBe("Echo: hello hud")
    expect(turn.snapshot.metrics.turns).toBe(1)
    expect(turn.snapshot.metrics.lastBackend).toBe("echo")
    expect(turn.snapshot.metrics.lastLatencyMs).toBeGreaterThanOrEqual(0)

    const second = await (await fetch(panel.url + "/api/input", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text: "ping" }),
    })).json()
    expect(second.reply).toBe("pong")
    expect(second.snapshot.metrics.turns).toBe(2)
    const historySaved = JSON.parse(readFileSync(path.join(dir, "history.json"), "utf8"))
    expect(historySaved.messages.map((m) => m.content)).toEqual(["hello hud", "Echo: hello hud", "ping", "pong"])

    const bad = await fetch(panel.url + "/api/input", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text: "   " }),
    })
    expect(bad.status).toBe(400)
    expect((await bad.json()).error).toContain("Empty prompt")

    const reset = await (await fetch(panel.url + "/api/reset", { method: "POST" })).json()
    expect(reset.transcript.length).toBe(0)
    expect(reset.metrics.turns).toBe(0)
    expect(JSON.parse(readFileSync(path.join(dir, "history.json"), "utf8")).messages.length).toBe(0)

    expect((await fetch(panel.url + "/api/nope")).status).toBe(404)

    // SSE delivers an initial state frame.
    const abort = new AbortController()
    const stream = await fetch(panel.url + "/api/events", { signal: abort.signal })
    expect(stream.status).toBe(200)
    expect(stream.headers.get("content-type")).toContain("text/event-stream")
    const reader = stream.body.getReader()
    const decoder = new TextDecoder()
    let buffer = ""
    while (!buffer.includes("\n\n")) {
      const chunk = await reader.read()
      if (chunk.done) break
      buffer += decoder.decode(chunk.value, { stream: true })
    }
    expect(buffer).toContain("event: state")
    expect(buffer).toContain("\"ok\":true")
    abort.abort()
  } finally {
    panel.close()
  }
}, 30000)

test("panel turn uses a mock sidecar and exposes backend status and errors", async () => {
  const server = createServer(async (req, res) => {
    const auth = req.headers.authorization
    if (auth !== "Basic " + Buffer.from("opencode:pw").toString("base64")) {
      res.writeHead(401, { "Content-Type": "application/json" })
      res.end(JSON.stringify({ _tag: "UnauthorizedError", message: "Authentication required" }))
      return
    }
    const url = req.url.split("?")[0]
    const chunks = []
    for await (const chunk of req) chunks.push(chunk)
    const body = chunks.length ? JSON.parse(Buffer.concat(chunks).toString("utf8")) : undefined
    const json = (value) => {
      res.writeHead(200, { "Content-Type": "application/json" })
      res.end(JSON.stringify(value))
    }
    if (req.method === "POST" && url === "/api/session") return json({ data: { id: "ses_panel" } })
    if (req.method === "POST" && url === "/api/session/ses_panel/prompt") {
      server.messages = [
        { id: "u1", type: "user", text: body.text },
        { id: "a1", type: "assistant", content: [{ type: "text", text: "Sidecar panel reply" }], finish: "stop" },
      ]
      return json({ data: { id: "inb" } })
    }
    if (req.method === "GET" && url === "/api/session/ses_panel/message") return json({ data: server.messages || [] })
    res.writeHead(404)
    res.end("{}")
  })
  const sidecarUrl = await listen(server)
  const dir = tempDir("jarvis-panel-sidecar-")
  const config = loadConfig([], cleanEnv({
    JARVIS_STATE_DIR: dir,
    JARVIS_BACKEND: "echo",
    JARVIS_NO_SPEAK: "1",
    JARVIS_SIDECAR_URL: sidecarUrl,
    JARVIS_SIDECAR_PASSWORD: "pw",
    JARVIS_BACKEND_TIMEOUT_MS: "5000",
  }))
  const panel = await startPanel({ config, port: 0, skipHardware: true })
  try {
    const switched = await (await fetch(panel.url + "/api/settings", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ backend: "sidecar", speak: false }),
    })).json()
    expect(switched.backend.name).toBe("sidecar")
    expect(switched.effective.sidecarTarget).toBe(sidecarUrl)

    const turn = await (await fetch(panel.url + "/api/input", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text: "panel hello" }),
    })).json()
    expect(turn.ok).toBe(true)
    expect(turn.reply).toBe("Sidecar panel reply")
    expect(turn.snapshot.backend.name).toBe("sidecar")
    expect(turn.snapshot.metrics.lastBackend).toBe("sidecar")

    // Bad password surfaces as an error entry and non-2xx response.
    const failed = await fetch(panel.url + "/api/settings", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ sidecarPassword: "wrong" }),
    })
    expect(failed.status).toBe(200)
    const badTurn = await fetch(panel.url + "/api/input", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text: "should fail" }),
    })
    expect(badTurn.status).toBe(502)
    const badBody = await badTurn.json()
    expect(badBody.ok).toBe(false)
    expect(badBody.error).toContain("401")
  } finally {
    panel.close()
    await new Promise((resolve) => server.close(resolve))
  }
}, 30000)

test("panel cancel and stop-speaking are safe when idle", async () => {
  const dir = tempDir("jarvis-panel-idle-")
  const config = loadConfig([], cleanEnv({ JARVIS_STATE_DIR: dir, JARVIS_BACKEND: "echo", JARVIS_NO_SPEAK: "1" }))
  const panel = await startPanel({ config, port: 0, skipHardware: true })
  try {
    const stopped = await (await fetch(panel.url + "/api/stop-speaking", { method: "POST" })).json()
    expect(stopped.status).toBe("idle")
    const cancelled = await (await fetch(panel.url + "/api/cancel", { method: "POST" })).json()
    expect(cancelled.status).toBe("idle")
    const wake = await (await fetch(panel.url + "/api/wake", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ enabled: false }),
    })).json()
    expect(wake.wakeArmed).toBe(false)
  } finally {
    panel.close()
  }
})
