import { existsSync, readFileSync } from "node:fs"
import path from "node:path"

export async function waitForService(root, timeoutMs = 90000) {
  const file = path.join(root, "state/axcode/service-prod.json")
  const started = Date.now()
  while (Date.now() - started < timeoutMs) {
    if (existsSync(file)) {
      try {
        const info = JSON.parse(readFileSync(file, "utf8"))
        if (info.url && info.password) {
          const auth = "Basic " + Buffer.from("opencode:" + info.password).toString("base64"); const ready = await fetch(info.url + "/api/info", { headers: { Authorization: auth } }).then((r) => r.ok).catch(() => false)
          if (ready) return info
        }
      } catch {}
    }
    await new Promise((r) => setTimeout(r, 400))
  }
  throw new Error("timed out waiting for sidecar service at " + file)
}

export function createApi(service) {
  const auth = "Basic " + Buffer.from("opencode:" + service.password).toString("base64")
  const request = async (method, route, body) => {
    const res = await fetch(service.url + route, {
      method,
      headers: { Authorization: auth, ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
      body: body === undefined ? undefined : JSON.stringify(body),
    })
    const text = await res.text()
    let parsed
    try { parsed = text ? JSON.parse(text) : undefined } catch { parsed = text }
    if (!res.ok) throw new Error(method + " " + route + " -> " + res.status + ": " + text.slice(0, 800))
    return parsed
  }
  return {
    get: (route) => request("GET", route),
    post: (route, body) => request("POST", route, body),
    patch: (route, body) => request("PATCH", route, body),
  }
}

export async function resolveModel(api) {
  try {
    const def = await api.get("/api/model/default")
    if (def?.data) {
      return { providerID: def.data.providerID, id: def.data.modelID ?? def.data.id }
    }
  } catch {}
  try {
    const list = await api.get("/api/model")
    const first = (list?.data ?? list)?.[0]
    if (first) return { providerID: first.providerID, id: first.modelID ?? first.id }
  } catch {}
  return { providerID: "opencode", id: "big-pickle" }
}

export const PLAN_STEPS = [
  { id: "step-1", title: "Freeze the current Electron renderer as the visual baseline", detail: "Capture every key screen under an isolated dev profile", status: "done", note: "Electron goldens committed" },
  { id: "step-2", title: "Add a shared screenshot and pixel-diff harness", detail: "One runner for Electron CDP and Rune --snap captures", status: "in_progress" },
  { id: "step-3", title: "Vendor Blood at v0.0.26 and build the Windows binary", detail: "No publishing, ignored vendor directory", status: "pending" },
  { id: "step-4", title: "Capture the sidecar HTTP and SSE contract", detail: "Doc plus fixture requests and responses", status: "pending" },
  { id: "step-5", title: "Port the Rune shell against the goldens", detail: "Screen-by-screen parity until the diff is clean", status: "blocked", note: "Waiting on the Blood sidecar slice" },
]

export const PLAN_STATE = {
  phase: "awaiting-approval",
  revision: 1,
  summary: "Port the sidecar to Blood and align the Rune shell with Electron.",
  steps: PLAN_STEPS,
  updatedAt: 1798587000000,
}

export function buildRootFixture({ id, title, model, directory, messages, metadata }) {
  const base = 1798587000000
  return {
    info: {
      id,
      projectID: "global",
      agent: "build",
      model,
      cost: 0.0123,
      tokens: { input: 48000, output: 2150, reasoning: 0, cache: { read: 30000, write: 1200 } },
      time: { created: base, updated: base + 60000, idle: base + 60000 },
      title,
      location: { directory },
      metadata,
    },
    messages: messages.map((m, i) => ({ ...m, time: { created: base + i * 1000, ...(m.time || {}) } })),
    location: { directory },
  }
}

export function userMessage(id, text) {
  return { id, type: "user", text, files: [], agents: [], skills: [] }
}

export function assistantMessage(id, model, content, opts = {}) {
  return {
    id,
    type: "assistant",
    agent: opts.agent ?? "build",
    model,
    content,
    finish: "stop",
    cost: 0.0041,
    tokens: opts.tokens ?? { input: 12000, output: 640, reasoning: 0, cache: { read: 8000, write: 400 } },
    time: { completed: 1798587050000 },
  }
}

export function planTool(planState) {
  return {
    type: "tool",
    id: "call_plan_golden",
    name: "plan",
    executed: true,
    state: {
      status: "completed",
      input: { steps: planState.steps.map((s) => ({ title: s.title, detail: s.detail })) },
      content: [{ type: "text", text: "Plan submitted for approval." }],
      metadata: { plan: planState },
    },
    time: { created: 1798587030000, ran: 1798587031000, completed: 1798587032000 },
  }
}

export function compactionMessage(id, opts = {}) {
  return {
    id,
    type: "compaction",
    status: "completed",
    reason: opts.reason ?? "manual",
    model: opts.model,
    summary: opts.summary ?? "## Session summary\n\n- Ported compaction retry handling so spent free-limit exits rotate out of the WARP pool.\n- Restored the original Compacting/Compacted divider in the timeline.\n- Added the Build / Plan / Auto composer switch with a read-only plan gate.",
    cost: 0.0012,
    tokens: { input: 12400, output: 410, reasoning: 0, cache: { read: 2200, write: 0 } },
  }
}

export async function seedGoldens(api, root) {
  const directory = path.join(root, "documents", "Default Project")
  const model = await resolveModel(api)
  const created = []

  const planId = "ses_goldenplan00000000000001"
  const compactionId = "ses_goldencompact0000000001"
  const childIds = ["ses_goldenchild000000000001", "ses_goldenchild000000000002", "ses_goldenchild000000000003"]

  const planFixture = buildRootFixture({
    id: planId,
    title: "Dark mode toggle for settings",
    model,
    directory,
    metadata: { "axcode.mode": "auto", "axcode.plan": PLAN_STATE },
    messages: [
      userMessage("msg_golden0100001", "Add a dark mode toggle to the settings page, and keep the plan read-only until I approve it."),
      assistantMessage("msg_golden0100002", model, [
        { type: "text", text: "I mapped the change into five ordered steps. Nothing is edited until you approve the plan." },
        planTool(PLAN_STATE),
      ], { tokens: { input: 62000, output: 1450, reasoning: 0, cache: { read: 18000, write: 900 } } }),
    ],
  })
  await api.post("/api/experimental/session/import", planFixture)
  created.push(planId)

  const compactionFixture = buildRootFixture({
    id: compactionId,
    title: "Long session compaction",
    model,
    directory,
    messages: [
      userMessage("msg_golden0200001", "Walk the whole repository and list every place the sidecar protocol is called."),
      assistantMessage("msg_golden0200002", model, [
        { type: "text", text: "The protocol is concentrated in the session handlers, the server machine and the renderer client." },
      ], { tokens: { input: 143000, output: 3200, reasoning: 0, cache: { read: 50000, write: 4000 } } }),
      compactionMessage("msg_golden0200003", { model }),
      userMessage("msg_golden0200004", "Continue from where the summary left off."),
      assistantMessage("msg_golden0200005", model, [
        { type: "text", text: "Continuing with the remaining sidecar routes." },
      ], { tokens: { input: 31000, output: 980, reasoning: 0, cache: { read: 12000, write: 0 } } }),
    ],
  })
  await api.post("/api/experimental/session/import", compactionFixture)
  created.push(compactionId)

  const children = [
    { id: childIds[0], title: "Audit composer mode switch", agent: "explore" },
    { id: childIds[1], title: "Map sidecar route surface", agent: "general" },
    { id: childIds[2], title: "Compare plan card styles", agent: "reviewer" },
  ]
  for (let i = 0; i < children.length; i++) {
    const child = children[i]
    const fixture = buildRootFixture({
      id: child.id,
      title: child.title,
      model,
      directory,
      metadata: { "axcode.mode": "build" },
      messages: [
        userMessage("msg_golden03" + i + "01", "Work on " + child.title + " and report back."),
        assistantMessage("msg_golden03" + i + "02", model, [
          { type: "text", text: "Finished the review and wrote the notes." },
        ], { agent: child.agent, tokens: { input: 8000, output: 500, reasoning: 0, cache: { read: 2000, write: 0 } } }),
      ],
    })
    fixture.info.parentID = planId
    fixture.info.agent = child.agent
    fixture.info.time.created = 1798587000000 + 10000 + i * 1000
    fixture.info.time.updated = 1798587000000 + 40000 + i * 1000
    fixture.info.time.idle = fixture.info.time.updated
    await api.post("/api/experimental/session/import", fixture)
    created.push(child.id)
  }

  return { model, directory, sessions: { planId, compactionId, childIds }, created }
}
