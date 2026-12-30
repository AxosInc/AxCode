import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"
import path from "node:path"

export function createContractClient(service) {
  const auth = "Basic " + Buffer.from("opencode:" + service.password).toString("base64")
  const request = async (method, route, options = {}) => {
    const headers = { Authorization: auth, ...(options.headers ?? {}) }
    if (options.body !== undefined) headers["Content-Type"] = options.bodyType ?? "application/json"
    const res = await fetch(service.url + route, {
      method,
      headers,
      body: options.body === undefined ? undefined : typeof options.body === "string" ? options.body : JSON.stringify(options.body),
      signal: options.signal,
    })
    const text = await res.text()
    let json
    try { json = text ? JSON.parse(text) : undefined } catch { json = undefined }
    return { status: res.status, contentType: res.headers.get("content-type") ?? "", headers: Object.fromEntries(res.headers.entries()), text, json }
  }
  return { request, auth, url: service.url }
}

export async function readSse(client, route, options = {}) {
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), options.waitMs ?? 2500)
  let raw = ""
  let status = 0
  let contentType = ""
  try {
    const res = await fetch(client.url + route, {
      headers: { Authorization: client.auth, Accept: "text/event-stream" },
      signal: controller.signal,
    })
    status = res.status
    contentType = res.headers.get("content-type") ?? ""
    const reader = res.body.getReader()
    const decoder = new TextDecoder()
    while (true) {
      const { value, done } = await reader.read()
      if (done) break
      raw += decoder.decode(value, { stream: true })
      if (options.until && options.until(raw)) break
      if (raw.length > 512 * 1024) break
    }
    controller.abort()
  } catch (error) {
    if (error?.name !== "AbortError") throw error
  } finally {
    clearTimeout(timer)
  }
  const events = raw
    .split(/\n\n/)
    .map((block) => {
      const lines = block.split(/\n/).filter((line) => line && !line.startsWith(":"))
      const event = { event: "message", data: [] }
      for (const line of lines) {
        if (line.startsWith("event:")) event.event = line.slice(6).trim()
        else if (line.startsWith("data:")) event.data.push(line.slice(5).trim())
      }
      return lines.length ? { event: event.event, data: event.data.join("\n") } : null
    })
    .filter(Boolean)
  return { status, contentType, raw, events }
}

function pick(value, keys) {
  if (value === null || typeof value !== "object") return value
  const out = {}
  for (const key of keys) if (key in value) out[key] = value[key]
  return out
}

export function shape(value, depth = 0) {
  if (value === null) return "null"
  if (Array.isArray(value)) return depth > 2 ? "array" : [shape(value[0], depth + 1)]
  if (typeof value === "object") {
    if (depth > 3) return "object"
    const out = {}
    for (const key of Object.keys(value).sort()) out[key] = shape(value[key], depth + 1)
    return out
  }
  return typeof value
}

export async function captureContract(client, options = {}) {
  const stamp = Date.now().toString(36)
  const sessionID = "ses_contract_" + stamp
  const parentID = "ses_contract_parent_" + stamp
  const childID = "ses_contract_child_" + stamp
  const captures = []

  const record = async (name, method, route, requestOptions = {}, check) => {
    const response = await client.request(method, route, requestOptions)
    const ok = check ? check(response) : response.status >= 200 && response.status < 300
    captures.push({
      name,
      method,
      route,
      request: {
        headers: requestOptions.body === undefined ? {} : { "content-type": requestOptions.bodyType ?? "application/json" },
        body: requestOptions.fixture,
      },
      response: { status: response.status, contentType: response.contentType, ok, shape: shape(response.json), body: response.json ?? response.text.slice(0, 4000) },
    })
    return response
  }

  const model = (await record("model-default", "GET", "/api/model/default", {}, undefined)).json?.data ?? { providerID: "opencode", modelID: "big-pickle" }
  const modelRef = { providerID: model.providerID, id: model.modelID ?? model.id }

  await record("info", "GET", "/api/info")
  await record("unauthorized", "GET", "/api/info", { headers: { Authorization: "" } }, (r) => r.status === 401)
  await record("providers", "GET", "/api/provider")
  await record("models", "GET", "/api/model")
  await record("agents", "GET", "/api/agent")
  await record("config", "GET", "/api/config")
  await record("session-list", "GET", "/api/session")

  const createBody = { id: parentID, title: "Contract parent", agent: "build", model: modelRef, metadata: { "axcode.mode": "build" } }
  await record("session-create-parent", "POST", "/api/session", { body: createBody, fixture: createBody })

  const childBody = { id: childID, parentID, title: "Contract child", agent: "explore", model: modelRef, metadata: { "axcode.subagent.allow": ["read", "grep"] } }
  await record("session-create-child", "POST", "/api/session", { body: childBody, fixture: childBody })

  await record("session-get", "GET", "/api/session/" + parentID)
  await record("session-active", "GET", "/api/session/active")

  const updateBody = { metadata: { "axcode.mode": "plan", "axcode.plan": { phase: "drafting", revision: 1, steps: [] } } }
  await record("session-update-metadata", "PATCH", "/api/session/" + parentID, { body: updateBody, fixture: updateBody })

  const promptBody = { id: "msg_contract_" + stamp, text: "Reply with exactly: contract-ok", model: modelRef, agent: "build" }
  const prompt = await record("session-prompt", "POST", "/api/session/" + parentID + "/prompt", { body: promptBody, fixture: promptBody }, (r) => (r.status >= 200 && r.status < 300) || r.status === 409)
  if (prompt.status >= 200 && prompt.status < 300) {
    const wait = await client.request("POST", "/api/experimental/session/" + parentID + "/wait", { body: undefined })
    captures.push({ name: "session-wait", method: "POST", route: "/api/experimental/session/" + parentID + "/wait", request: {}, response: { status: wait.status, contentType: wait.contentType, ok: wait.status >= 200 && wait.status < 300, shape: shape(wait.json), body: wait.status === 204 ? null : wait.json } })
  }

  await record("session-messages", "GET", "/api/session/" + parentID + "/message")
  await record("session-context", "GET", "/api/session/" + parentID + "/context")
  await record("session-message-get", "GET", "/api/session/" + parentID + "/message/" + "msg_contract_" + stamp, {}, (r) => [200, 404].includes(r.status))
  await record("session-forms", "GET", "/api/session/" + parentID + "/form")
  await record("session-inbox", "GET", "/api/session/" + parentID + "/inbox")
  await record("permission-requests", "GET", "/api/permission/request")
  await record("permission-saved", "GET", "/api/permission/saved")
  await record("session-permissions", "GET", "/api/session/" + parentID + "/permission")
  await record("session-fork", "POST", "/api/session/" + parentID + "/fork", { body: { id: "ses_contract_fork_" + stamp }, fixture: { id: "ses_contract_fork_" + stamp } }, (r) => [200, 400, 404, 501].includes(r.status))

  const compactBody = { id: "msg_contract_compact_" + stamp }
  await record("session-compact", "POST", "/api/session/" + parentID + "/compact", { body: compactBody, fixture: compactBody }, (r) => [200, 204, 409, 404, 503].includes(r.status))

  const sse = await readSse(client, "/api/event", { waitMs: 1500, until: (raw) => raw.includes("server.connected") })
  captures.push({
    name: "event-stream",
    method: "GET",
    route: "/api/event",
    request: { headers: { accept: "text/event-stream" } },
    response: {
      status: sse.status,
      contentType: sse.contentType,
      ok: sse.status === 200 && sse.contentType.includes("text/event-stream"),
      eventCount: sse.events.length,
      eventTypes: [...new Set(sse.events.map((e) => { try { return JSON.parse(e.data).type } catch { return e.event } }))].slice(0, 30),
      firstEvent: sse.events[0] ?? null,
    },
  })

  await record("session-delete-child", "DELETE", "/api/session/" + childID)
  await record("session-delete-parent", "DELETE", "/api/session/" + parentID)

  return { capturedAt: new Date().toISOString(), service: { url: client.url }, captures }
}

export function writeCapture(outDir, capture) {
  mkdirSync(outDir, { recursive: true })
  writeFileSync(path.join(outDir, "capture.json"), JSON.stringify(capture, null, 2))
  const tick = String.fromCharCode(96)
  const lines = ["# Sidecar contract capture", "", "- Captured: " + capture.capturedAt, "- Service: " + capture.service.url, "", "| Check | Method | Route | Status | OK | Shape |", "| --- | --- | --- | --- | --- | --- |"]
  for (const c of capture.captures) {
    lines.push("| " + c.name + " | " + c.method + " | " + c.route.replaceAll("|", "\\|") + " | " + c.response.status + " | " + (c.response.ok ? "yes" : "NO") + " | " + tick + JSON.stringify(c.response.shape ?? null).slice(0, 160) + tick + " |")
  }
  writeFileSync(path.join(outDir, "capture.md"), lines.join("\n") + "\n")
}

export async function runContract(service, options = {}) {
  const client = createContractClient(service)
  const capture = await captureContract(client, options)
  if (options.outDir) writeCapture(options.outDir, capture)
  const failed = capture.captures.filter((c) => !c.response.ok)
  return { capture, failed }
}

export function readFixtures(dir) {
  const file = path.join(dir, "capture.json")
  if (!existsSync(file)) throw new Error("no contract capture at " + file)
  return JSON.parse(readFileSync(file, "utf8"))
}
