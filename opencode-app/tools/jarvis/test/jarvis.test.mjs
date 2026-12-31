import { test, expect, beforeAll, afterAll } from "bun:test"
import { createServer } from "node:http"
import { spawn, spawnSync } from "node:child_process"
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import os from "node:os"
import path from "node:path"
import { fileURLToPath } from "node:url"

import { loadConfig, findSidecarService } from "../src/config.mjs"
import { ConversationHistory } from "../src/history.mjs"
import { Assistant } from "../src/assistant.mjs"
import { createBackend, discoverCatalog, extractMessageText, resolveBackendName, parseModelRef, modelWithThinking, normalizeThinking } from "../src/backend.mjs"
import { speak, transcribeFile, ttsProvider, sttProvider, listRecognizers, listVoices, hasWindowsSpeech } from "../src/audio.mjs"
import { localStatus, piperVoiceUrl, piperVoiceName, kokoroVoiceName } from "../src/local.mjs"

const HERE = path.dirname(fileURLToPath(import.meta.url))
const TOOL = path.dirname(HERE)
const tempRoots = []

function tempDir(prefix) {
  const dir = mkdtempSync(path.join(os.tmpdir(), prefix))
  tempRoots.push(dir)
  return dir
}

afterAll(() => {
  for (const dir of tempRoots) rmSync(dir, { recursive: true, force: true })
})

function listen(server) {
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve("http://127.0.0.1:" + server.address().port)))
}

function readBody(req) {
  return new Promise((resolve) => {
    const chunks = []
    req.on("data", (c) => chunks.push(c))
    req.on("end", () => resolve(Buffer.concat(chunks).toString("utf8")))
  })
}

function cleanEnv(extra = {}) {
  const base = { ...process.env }
  for (const key of Object.keys(base)) {
    if (key.startsWith("JARVIS_") || key.startsWith("AXCODE_") || key === "OPENCODE_DESKTOP_REUSE_SERVICE_FILE") delete base[key]
  }
  return { ...base, JARVIS_SIDECAR_DISCOVERY: "0", ...extra }
}

test("config parses flags and env, flags override env", () => {
  const env = cleanEnv({
    JARVIS_BACKEND: "openai",
    JARVIS_LLM_BASE_URL: "http://127.0.0.1:9999/v1/",
    JARVIS_LLM_API_KEY: "sk-test",
    JARVIS_LLM_MODEL: "local-model",
    JARVIS_STATE_DIR: tempDir("jarvis-cfg-"),
  })
  const config = loadConfig(["--backend", "echo", "--text", "hi there", "--no-speak"], env)
  expect(config.mode).toBe("text")
  expect(config.text).toBe("hi there")
  expect(config.backend).toBe("echo")
  expect(config.noSpeak).toBe(true)
  expect(config.llm.baseUrl).toBe("http://127.0.0.1:9999/v1")
  expect(config.llm.model).toBe("local-model")
})

test("config keeps per-provider endpoints and falls back to the llm endpoint", () => {
  const env = cleanEnv({ JARVIS_LLM_BASE_URL: "http://127.0.0.1:1234/v1", JARVIS_LLM_API_KEY: "k", JARVIS_STATE_DIR: tempDir("jarvis-cfg2-") })
  const config = loadConfig([], env)
  expect(config.ttsConfig.baseUrl).toBe("http://127.0.0.1:1234/v1")
  expect(config.sttConfig.apiKey).toBe("k")
  expect(config.mode).toBe("interactive")
})

test("history persists, trims and resets inside a temp dir", () => {
  const dir = tempDir("jarvis-history-")
  const history = new ConversationHistory({ dir, maxMessages: 4 })
  for (let i = 0; i < 6; i++) history.add(i % 2 === 0 ? "user" : "assistant", "m" + i)
  expect(history.prior().length).toBe(4)
  expect(history.prior()[0].content).toBe("m2")
  const reloaded = new ConversationHistory({ dir, maxMessages: 4 })
  expect(reloaded.prior().map((m) => m.content)).toEqual(["m2", "m3", "m4", "m5"])
  reloaded.clear()
  expect(new ConversationHistory({ dir }).prior().length).toBe(0)
})

test("history ignores a corrupt file", () => {
  const dir = tempDir("jarvis-history-bad-")
  writeFileSync(path.join(dir, "history.json"), "{not json")
  const history = new ConversationHistory({ dir })
  expect(history.prior().length).toBe(0)
})

test("assistant sends prior history to the backend and returns echo replies", async () => {
  const config = loadConfig(["--backend", "echo", "--state-dir", tempDir("jarvis-assistant-")], cleanEnv())
  const backend = createBackend(config)
  const assistant = new Assistant({ config, backend })
  expect(await assistant.send("hello bench")).toBe("Echo: hello bench")
  expect(await assistant.send("ping")).toBe("pong")
  expect(assistant.priorMessages().map((m) => m.role)).toEqual(["user", "assistant", "user", "assistant"])
  assistant.reset()
  expect(assistant.priorMessages().length).toBe(0)
  await expect(assistant.send("   ")).rejects.toThrow("Empty prompt")
})

test("extractMessageText handles content parts and strings", () => {
  expect(extractMessageText({ type: "assistant", content: [{ type: "text", text: "a" }, { type: "text", text: "b" }] })).toBe("a\nb")
  expect(extractMessageText({ type: "assistant", content: "plain" })).toBe("plain")
  expect(extractMessageText({ type: "assistant", content: [{ type: "tool" }] })).toBe("")
})

test("sidecar backend creates a session, prompts, polls messages, and enforces auth", async () => {
  const state = { sessions: 0, prompts: [], messages: [] }
  const server = createServer(async (req, res) => {
    const auth = req.headers.authorization || ""
    const expected = "Basic " + Buffer.from("opencode:secret").toString("base64")
    if (auth !== expected) {
      res.writeHead(401, { "Content-Type": "application/json" })
      res.end(JSON.stringify({ _tag: "UnauthorizedError", message: "Authentication required" }))
      return
    }
    const url = req.url.split("?")[0]
    const body = ["POST", "PUT", "PATCH"].includes(req.method) ? JSON.parse((await readBody(req)) || "{}") : undefined
    const json = (status, value) => {
      res.writeHead(status, { "Content-Type": "application/json" })
      res.end(JSON.stringify(value))
    }
    if (req.method === "POST" && url === "/api/session") {
      state.sessions++
      json(200, { data: { id: "ses_mock", title: body.title } })
      return
    }
    if (req.method === "POST" && url === "/api/session/ses_mock/prompt") {
      state.prompts.push(body.text)
      state.messages.push({ id: "msg_u", type: "user", text: body.text, time: { created: Date.now() } })
      state.messages.push({
        id: "msg_a",
        type: "assistant",
        agent: "build",
        model: { providerID: "mock", id: "mock-1" },
        content: [{ type: "text", text: "Mock sidecar reply to " + body.text }],
        finish: "stop",
        time: { created: Date.now() },
      })
      json(200, { data: { id: "inb_1", sessionID: "ses_mock", type: "user", payload: { text: body.text }, delivery: "steer" } })
      return
    }
    if (req.method === "GET" && url === "/api/session/ses_mock/message") {
      json(200, { data: state.messages, cursor: { next: null, previous: null } })
      return
    }
    if (req.method === "GET" && url === "/api/info") {
      json(200, { version: "mock", pid: process.pid })
      return
    }
    json(404, { _tag: "NotFoundError", message: "not found" })
  })
  const url = await listen(server)
  try {
    const config = loadConfig([], cleanEnv({
      JARVIS_BACKEND: "sidecar",
      JARVIS_SIDECAR_URL: url,
      JARVIS_SIDECAR_PASSWORD: "secret",
      JARVIS_STATE_DIR: tempDir("jarvis-sidecar-"),
      JARVIS_BACKEND_TIMEOUT_MS: "5000",
    }))
    const backend = createBackend(config)
    const assistant = new Assistant({ config, backend })
    const reply = await assistant.send("hello sidecar")
    expect(reply).toBe("Mock sidecar reply to hello sidecar")
    expect(state.sessions).toBe(1)
    expect(state.prompts).toEqual(["hello sidecar"])
    const second = await assistant.send("second turn")
    expect(second).toBe("Mock sidecar reply to second turn")
    expect(state.sessions).toBe(1)

    const bad = loadConfig([], cleanEnv({
      JARVIS_BACKEND: "sidecar",
      JARVIS_SIDECAR_URL: url,
      JARVIS_SIDECAR_PASSWORD: "wrong",
      JARVIS_STATE_DIR: tempDir("jarvis-sidecar-bad-"),
      JARVIS_BACKEND_TIMEOUT_MS: "5000",
    }))
    await expect(new Assistant({ config: bad, backend: createBackend(bad) }).send("hi")).rejects.toThrow("401")
  } finally {
    await new Promise((resolve) => server.close(resolve))
  }
})

test("sidecar discovery reads a service-prod.json file", () => {
  const root = tempDir("jarvis-profile-")
  const stateDir = path.join(root, "state", "axcode")
  mkdirSync(stateDir, { recursive: true })
  const file = path.join(stateDir, "service-prod.json")
  writeFileSync(file, JSON.stringify({ url: "http://127.0.0.1:13422", password: "pw" }))
  const config = loadConfig([], cleanEnv({ JARVIS_SIDECAR_SERVICE_FILE: file }))
  const service = findSidecarService(config)
  expect(service).toEqual({ url: "http://127.0.0.1:13422", password: "pw", source: file })
  expect(resolveBackendName(config)).toBe("sidecar")
})

test("openai-compatible backend sends auth and history", async () => {
  let seen
  const server = createServer(async (req, res) => {
    const body = JSON.parse(await readBody(req))
    seen = { auth: req.headers.authorization, body, url: req.url }
    res.writeHead(200, { "Content-Type": "application/json" })
    res.end(JSON.stringify({ choices: [{ message: { role: "assistant", content: "Provider says hi" } }] }))
  })
  const base = await listen(server)
  try {
    const config = loadConfig([], cleanEnv({
      JARVIS_BACKEND: "openai",
      JARVIS_LLM_BASE_URL: base + "/v1",
      JARVIS_LLM_API_KEY: "sk-local",
      JARVIS_LLM_MODEL: "local-model",
      JARVIS_STATE_DIR: tempDir("jarvis-openai-"),
    }))
    const backend = createBackend(config)
    const assistant = new Assistant({ config, backend })
    expect(await assistant.send("first")).toBe("Provider says hi")
    expect(await assistant.send("second")).toBe("Provider says hi")
    expect(seen.url).toBe("/v1/chat/completions")
    expect(seen.auth).toBe("Bearer sk-local")
    expect(seen.body.model).toBe("local-model")
    expect(seen.body.messages[0].role).toBe("system")
    expect(seen.body.messages.map((m) => m.content)).toEqual(["You are Jarvis, a concise voice assistant. Answer in short spoken sentences and avoid markdown or lists.", "first", "Provider says hi", "second"])
  } finally {
    await new Promise((resolve) => server.close(resolve))
  }
})

test("cli backend captures stdout from a stub command", () => {
  const dir = tempDir("jarvis-cli-")
  const stub = path.join(dir, "stub.mjs")
  writeFileSync(stub, 'process.stdout.write("CLI reply: " + process.argv.slice(2).join("|"))\n')
  const config = loadConfig(["--backend", "cli", "--state-dir", dir], cleanEnv({ JARVIS_CLI_CMD: process.execPath, JARVIS_BACKEND_TIMEOUT_MS: "15000" }))
  const originalArgs = process.env.JARVIS_CLI_ARGS
  delete process.env.JARVIS_CLI_ARGS
  config.cli.cmd = process.execPath
  // JARVIS_CLI_ARGS is the template hook; point it at the stub.
  process.env.JARVIS_CLI_ARGS = JSON.stringify([stub, "{prompt}"])
  try {
    const backend = createBackend(config)
    return backend.ask("hello cli").then((reply) => {
      expect(reply).toBe("CLI reply: hello cli")
    }).finally(() => {
      if (originalArgs === undefined) delete process.env.JARVIS_CLI_ARGS
      else process.env.JARVIS_CLI_ARGS = originalArgs
    })
  } catch (error) {
    if (originalArgs === undefined) delete process.env.JARVIS_CLI_ARGS
    else process.env.JARVIS_CLI_ARGS = originalArgs
    throw error
  }
})

function runNode(args, env, timeoutMs = 20000) {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, args, { env, windowsHide: true, stdio: ["ignore", "pipe", "pipe"] })
    const stdout = []
    const stderr = []
    const timer = setTimeout(() => {
      child.kill()
      resolve({ status: "timeout", stdout: Buffer.concat(stdout).toString("utf8"), stderr: Buffer.concat(stderr).toString("utf8") })
    }, timeoutMs)
    child.stdout.on("data", (c) => stdout.push(c))
    child.stderr.on("data", (c) => stderr.push(c))
    child.on("close", (status) => {
      clearTimeout(timer)
      resolve({ status, stdout: Buffer.concat(stdout).toString("utf8"), stderr: Buffer.concat(stderr).toString("utf8") })
    })
  })
}

test("main.mjs --text runs end to end against a mock sidecar in a temp state dir", async () => {
  const server = createServer(async (req, res) => {
    const auth = req.headers.authorization
    if (auth !== "Basic " + Buffer.from("opencode:pw").toString("base64")) {
      res.writeHead(401, { "Content-Type": "application/json" })
      res.end(JSON.stringify({ _tag: "UnauthorizedError", message: "Authentication required" }))
      return
    }
    const url = req.url.split("?")[0]
    const body = ["POST", "PUT", "PATCH"].includes(req.method) ? JSON.parse((await readBody(req)) || "{}") : undefined
    const json = (value) => {
      res.writeHead(200, { "Content-Type": "application/json" })
      res.end(JSON.stringify(value))
    }
    if (req.method === "POST" && url === "/api/session") return json({ data: { id: "ses_e2e" } })
    if (req.method === "POST" && url === "/api/session/ses_e2e/prompt") {
      server.messages = [
        { id: "u", type: "user", text: body.text },
        { id: "a", type: "assistant", content: [{ type: "text", text: "End to end reply" }], finish: "stop" },
      ]
      return json({ data: { id: "inb" } })
    }
    if (req.method === "GET" && url === "/api/session/ses_e2e/message") return json({ data: server.messages || [] })
    res.writeHead(404)
    res.end("{}")
  })
  const url = await listen(server)
  try {
    const stateDir = tempDir("jarvis-e2e-")
    const result = await runNode(
      [path.join(TOOL, "main.mjs"), "--backend", "sidecar", "--text", "hello", "--no-speak", "--state-dir", stateDir],
      cleanEnv({ JARVIS_SIDECAR_URL: url, JARVIS_SIDECAR_PASSWORD: "pw", JARVIS_BACKEND_TIMEOUT_MS: "5000" }),
    )
    expect(result.status).toBe(0)
    expect(result.stdout).toContain("End to end reply")
    const saved = JSON.parse(readFileSync(path.join(stateDir, "history.json"), "utf8"))
    expect(saved.messages.map((m) => m.content)).toEqual(["hello", "End to end reply"])
  } finally {
    await new Promise((resolve) => server.close(resolve))
  }
}, 30000)

test("main.mjs --text with the echo backend works offline", () => {
  const stateDir = tempDir("jarvis-echo-")
  const result = spawnSync(process.execPath, [path.join(TOOL, "main.mjs"), "--backend", "echo", "--text", "ping", "--dry-run", "--state-dir", stateDir], {
    encoding: "utf8",
    windowsHide: true,
    timeout: 20000,
    env: cleanEnv(),
  })
  expect(result.status).toBe(0)
  expect(result.stdout.trim()).toBe("pong")
})

const windowsSpeech = process.platform === "win32" && hasWindowsSpeech()

test.skipIf(!windowsSpeech)("Windows SAPI TTS writes a valid WAV in a temp dir", async () => {
  const dir = tempDir("jarvis-tts-")
  const outFile = path.join(dir, "hello.wav")
  const voices = listVoices()
  expect(voices.ok).toBe(true)
  const english = (voices.voices || []).find((v) => String(v.culture).toLowerCase().startsWith("en"))
  const config = loadConfig([], cleanEnv({ JARVIS_TTS: "sapi", JARVIS_STATE_DIR: dir, ...(english ? { JARVIS_VOICE: english.name } : {}) }))
  expect(ttsProvider(config)).toBe("sapi")
  const result = await speak(config, "Hello Ben, the bench is hot today.", { outFile })
  expect(result.provider).toBe("sapi")
  expect(result.outFile).toBe(outFile)
  const bytes = readFileSync(outFile)
  expect(bytes.subarray(0, 4).toString("ascii")).toBe("RIFF")
  expect(bytes.subarray(8, 12).toString("ascii")).toBe("WAVE")
  expect(bytes.length).toBeGreaterThan(4000)
}, 30000)

test.skipIf(!windowsSpeech)("Windows SAPI STT transcribes the synthesized WAV", async () => {
  const recognizers = listRecognizers()
  expect(recognizers.ok).toBe(true)
  const hasEnglish = (recognizers.recognizers || []).some((r) => r.culture === "en-US")
  if (!hasEnglish) return
  const dir = tempDir("jarvis-stt-")
  const outFile = path.join(dir, "hello.wav")
  const voices = listVoices()
  const english = (voices.voices || []).find((v) => String(v.culture).toLowerCase().startsWith("en"))
  const config = loadConfig([], cleanEnv({ JARVIS_TTS: "sapi", JARVIS_STT: "sapi", JARVIS_STT_CULTURE: "en-US", JARVIS_STATE_DIR: dir, ...(english ? { JARVIS_VOICE: english.name } : {}) }))
  expect(sttProvider(config)).toBe("sapi")
  await speak(config, "Hello Ben, the bench is hot today.", { outFile })
  const result = await transcribeFile(config, outFile)
  expect(result.provider).toBe("sapi")
  expect(result.text.length).toBeGreaterThan(0)
}, 30000)

test("model references parse provider/model#variant and normalize thinking levels", () => {
  expect(parseModelRef("openai/gpt-5#high")).toEqual({ ref: "openai/gpt-5", providerID: "openai", id: "gpt-5", variant: "high" })
  expect(parseModelRef("local-only")).toEqual({ ref: "local-only", id: "local-only", providerID: "", variant: undefined })
  expect(parseModelRef("")).toBeUndefined()
  expect(modelWithThinking("anthropic/claude", "high")).toBe("anthropic/claude#high")
  expect(modelWithThinking("anthropic/claude#low", "high")).toBe("anthropic/claude#high")
  expect(modelWithThinking("anthropic/claude#low", "")).toBe("anthropic/claude#low")
  expect(modelWithThinking("", "high")).toBe("")
  expect(normalizeThinking(" High! ")).toBe("high")
  expect(normalizeThinking("off")).toBe("")
  expect(normalizeThinking("default")).toBe("")
})

test("cli backend passes model and thinking variant via --model provider/model#variant", () => {
  const dir = tempDir("jarvis-cli-args-")
  const config = loadConfig([], cleanEnv({
    JARVIS_BACKEND: "cli",
    JARVIS_CLI_CMD: "opencode",
    JARVIS_CLI_AGENT: "build",
    JARVIS_MODEL: "mock/model-a",
    JARVIS_THINKING: "high",
    JARVIS_STATE_DIR: dir,
  }))
  const backend = createBackend(config)
  const args = backend.buildArgs("hello there")
  expect(args.slice(0, 4)).toEqual(["run", "--agent", "build", "--session"])
  expect(args[4]).toMatch(/^ses_[0-9A-Za-z]{26}$/)
  expect(args.slice(5)).toEqual(["--model", "mock/model-a#high", "hello there"])
  const sessionId = backend.sessionInfo().id
  expect(sessionId).toBe(args[4])
  const restarted = createBackend(config)
  expect(restarted.buildArgs("again")[4]).toBe(sessionId)
  restarted.reset()
  const fresh = createBackend(config)
  expect(fresh.buildArgs("fresh")[4]).not.toBe(sessionId)
  const originalArgs = process.env.JARVIS_CLI_ARGS
  process.env.JARVIS_CLI_ARGS = JSON.stringify(["stub", "--model", "{model}", "--session", "{session}", "--system", "{system}", "{prompt}"])
  try {
    const templated = fresh.buildArgs("hi")
    expect(templated[0]).toBe("stub")
    expect(templated[1]).toBe("--model")
    expect(templated[2]).toBe("mock/model-a#high")
    expect(templated[4]).toBe(fresh.sessionInfo().id)
    expect(templated[6]).toContain("You are Jarvis")
    expect(templated[7]).toBe("hi")
  } finally {
    if (originalArgs === undefined) delete process.env.JARVIS_CLI_ARGS
    else process.env.JARVIS_CLI_ARGS = originalArgs
  }
})

test("openai-compatible backend sends the selected model and reasoning effort", async () => {
  let seen
  const server = createServer(async (req, res) => {
    if (req.url === "/v1/models") {
      res.writeHead(200, { "Content-Type": "application/json" })
      res.end(JSON.stringify({ data: [{ id: "local-b" }, { id: "local-a" }] }))
      return
    }
    const body = JSON.parse(await readBody(req))
    seen = { url: req.url, body }
    res.writeHead(200, { "Content-Type": "application/json" })
    res.end(JSON.stringify({ choices: [{ message: { role: "assistant", content: "ok" } }] }))
  })
  const base = await listen(server)
  try {
    const config = loadConfig([], cleanEnv({
      JARVIS_BACKEND: "openai",
      JARVIS_LLM_BASE_URL: base + "/v1",
      JARVIS_MODEL: "local-a",
      JARVIS_THINKING: "medium",
      JARVIS_STATE_DIR: tempDir("jarvis-openai-reason-"),
    }))
    const backend = createBackend(config)
    expect(await backend.ask("hi")).toBe("ok")
    expect(seen.url).toBe("/v1/chat/completions")
    expect(seen.body.model).toBe("local-a")
    expect(seen.body.reasoning_effort).toBe("medium")
    const catalog = await discoverCatalog(config)
    expect(catalog.source).toBe("openai")
    expect(catalog.models.map((m) => m.id)).toEqual(["local-a", "local-b"])
  } finally {
    await new Promise((resolve) => server.close(resolve))
  }
})

test("sidecar backend discovers models and variants and sends model selection on prompt and switch", async () => {
  const calls = { create: [], model: [], prompt: [] }
  const server = createServer(async (req, res) => {
    const url = req.url.split("?")[0]
    const body = ["POST", "PUT", "PATCH"].includes(req.method) ? JSON.parse((await readBody(req)) || "{}") : undefined
    const json = (value) => {
      res.writeHead(200, { "Content-Type": "application/json" })
      res.end(JSON.stringify(value))
    }
    if (req.method === "GET" && url === "/api/model") {
      return json({
        data: [
          {
            id: "alpha",
            modelID: "alpha",
            providerID: "mock",
            name: "Alpha",
            type: "chat",
            enabled: true,
            variants: [{ id: "low" }, { id: "high" }],
            cost: [],
            limit: { context: 128000 },
            status: "active",
          },
          { id: "beta", providerID: "mock", name: "Beta", type: "chat", enabled: true, variants: [], cost: [{ input: 1, output: 2 }], limit: { context: 64000 }, status: "active" },
          { id: "off", providerID: "mock", name: "Disabled", type: "chat", enabled: false, variants: [], cost: [], limit: { context: 64000 }, status: "active" },
          { id: "img", providerID: "mock", name: "Image", type: "image", enabled: true, variants: [], cost: [], limit: { context: 0 }, status: "active" },
        ],
      })
    }
    if (req.method === "GET" && url === "/api/provider") return json({ data: [{ id: "mock", name: "Mock Provider" }] })
    if (req.method === "POST" && url === "/api/session") {
      calls.create.push(body)
      return json({ data: { id: "ses_model" } })
    }
    if (req.method === "GET" && url === "/api/session/ses_model") {
      return json({ data: { id: "ses_model", agent: "build" } })
    }
    if (req.method === "POST" && url === "/api/session/ses_model/model") {
      calls.model.push(body)
      return json({ data: true })
    }
    if (url === "/api/experimental/session/ses_model/instructions/entries/jarvis") {
      calls.instructions = calls.instructions || []
      calls.instructions.push({ method: req.method, value: body?.value })
      if (req.method === "PUT") {
        res.writeHead(204)
        res.end()
        return
      }
      if (req.method === "DELETE") {
        res.writeHead(204)
        res.end()
        return
      }
    }
    if (req.method === "POST" && url === "/api/session/ses_model/prompt") {
      calls.prompt.push(body)
      server.messages = [
        ...(server.messages || []),
        { id: "u" + calls.prompt.length, type: "user", text: body.text },
        { id: "a" + calls.prompt.length, type: "assistant", content: [{ type: "text", text: "model reply" }], finish: "stop" },
      ]
      return json({ data: { id: "inb" } })
    }
    if (req.method === "GET" && url === "/api/session/ses_model/message") return json({ data: server.messages || [] })
    res.writeHead(404)
    res.end("{}")
  })
  const url = await listen(server)
  try {
    const config = loadConfig([], cleanEnv({
      JARVIS_BACKEND: "sidecar",
      JARVIS_SIDECAR_URL: url,
      JARVIS_SIDECAR_PASSWORD: "pw",
      JARVIS_MODEL: "mock/alpha",
      JARVIS_THINKING: "high",
      JARVIS_STATE_DIR: tempDir("jarvis-sidecar-model-"),
      JARVIS_BACKEND_TIMEOUT_MS: "5000",
    }))
    const backend = createBackend(config)
    const catalog = await discoverCatalog(config)
    expect(catalog.source).toBe("sidecar")
    expect(catalog.models.map((m) => m.ref)).toEqual(["mock/alpha", "mock/beta"])
    const alpha = catalog.models.find((m) => m.ref === "mock/alpha")
    expect(alpha.providerName).toBe("Mock Provider")
    expect(alpha.variants).toEqual(["low", "high"])
    expect(alpha.free).toBe(true)
    expect(alpha.context).toBe(128000)
    expect(catalog.models.find((m) => m.ref === "mock/beta").free).toBe(false)
    expect(catalog.providers).toEqual([{ id: "mock", name: "Mock Provider", activation: undefined }])

    expect(await backend.ask("first")).toBe("model reply")
    expect(calls.create.length).toBe(1)
    expect(calls.create[0].model).toEqual({ providerID: "mock", id: "alpha", variant: "high" })
    expect(calls.prompt[0]).toEqual({ text: "first", model: { providerID: "mock", id: "alpha", variant: "high" } })
    expect(calls.model.length).toBe(0)
    expect(calls.instructions).toEqual([{ method: "PUT", value: config.systemPrompt }])
    expect(backend.sessionInfo().id).toBe("ses_model")

    backend.config.thinkingLevel = "low"
    expect(await backend.ask("second")).toBe("model reply")
    expect(calls.model).toEqual([{ model: { providerID: "mock", id: "alpha", variant: "low" } }])
    expect(calls.prompt[1]).toEqual({ text: "second", model: { providerID: "mock", id: "alpha", variant: "low" } })
    expect(calls.instructions.length).toBe(1)

    backend.config.systemPrompt = "Speak like a pirate."
    expect(await backend.ask("third")).toBe("model reply")
    expect(calls.instructions[1]).toEqual({ method: "PUT", value: "Speak like a pirate." })

    // A fresh backend process reuses the persisted sidecar session and its settings.
    const restarted = createBackend(config)
    expect(restarted.sessionInfo().id).toBe("ses_model")
    expect(await restarted.ask("fourth")).toBe("model reply")
    expect(calls.create.length).toBe(1)
    expect(calls.prompt[3]).toEqual({ text: "fourth", model: { providerID: "mock", id: "alpha", variant: "low" } })

    restarted.config.systemPrompt = ""
    expect(await restarted.ask("fifth")).toBe("model reply")
    expect(calls.instructions.at(-1)).toEqual({ method: "DELETE", value: undefined })

    restarted.reset()
    expect(restarted.sessionInfo().id).toBeUndefined()
    const afterReset = createBackend(config)
    expect(afterReset.sessionInfo().id).toBeUndefined()
  } finally {
    server.closeAllConnections?.()
    await new Promise((resolve) => server.close(resolve))
  }
}, 30000)

test("local audio providers resolve without API keys and report model readiness in a temp state dir", async () => {
  const dir = tempDir("jarvis-local-status-")
  const base = cleanEnv({ JARVIS_STATE_DIR: dir })
  expect(ttsProvider(loadConfig([], { ...base, JARVIS_TTS: "kokoro" }))).toBe("kokoro")
  expect(ttsProvider(loadConfig([], { ...base, JARVIS_TTS: "piper" }))).toBe("piper")
  expect(sttProvider(loadConfig([], { ...base, JARVIS_STT: "faster-whisper" }))).toBe("faster-whisper")
  expect(sttProvider(loadConfig([], { ...base, JARVIS_STT: "moonshine" }))).toBe("moonshine")
  const status = await localStatus(loadConfig([], base))
  expect(typeof status.root).toBe("string")
  expect(status.root.startsWith(dir)).toBe(true)
  expect(status.venv).toBe(false)
  expect(status.providers.kokoro.ready).toBe(false)
  expect(status.providers.piper.ready).toBe(false)
  expect(status.providers["faster-whisper"].ready).toBe(false)
  expect(status.providers.moonshine.ready).toBe(false)
  expect(status.providers.kokoro.hint).toContain("venv")
  expect(piperVoiceName(loadConfig([], { ...base, JARVIS_LOCAL_VOICE: "en_US-amy-medium" }))).toBe("en_US-amy-medium")
  expect(piperVoiceName(loadConfig([], { ...base, JARVIS_LOCAL_VOICE: "af_sarah" }))).toBe("en_US-amy-medium")
  expect(kokoroVoiceName(loadConfig([], { ...base, JARVIS_LOCAL_VOICE: "af_sarah" }))).toBe("af_sarah")
  expect(piperVoiceUrl("en_US-amy-medium", "onnx")).toContain("/en/en_US/amy/medium/en_US-amy-medium.onnx")
  expect(() => piperVoiceUrl("bad voice", "onnx")).toThrow("Invalid Piper voice")
})

