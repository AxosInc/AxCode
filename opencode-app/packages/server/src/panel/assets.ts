export * as PanelAssets from "./assets.js"

/**
 * The panel's three files, kept as strings so there is no build step and no path to traverse: the listener serves
 * these bytes and nothing from disk.
 */
export const index = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<meta name="robots" content="noindex" />
<title>AxCode panel</title>
<link rel="stylesheet" href="/assets/panel.css" />
</head>
<body>
<main id="app">
  <header class="bar">
    <strong>AxCode panel</strong>
    <span id="status" class="muted"></span>
    <button id="refresh" type="button" class="ghost">Refresh</button>
  </header>

  <form id="login" class="card" hidden>
    <label for="pin">PIN</label>
    <input id="pin" name="pin" type="password" inputmode="numeric" autocomplete="current-password" required />
    <button type="submit">Unlock</button>
    <p id="login-error" class="error" role="alert"></p>
  </form>

  <div id="view" hidden>
    <section class="card">
      <h2>Sessions</h2>
      <ul id="sessions" class="list"></ul>
    </section>

    <section class="card">
      <h2>Automations</h2>
      <ul id="automations" class="list"></ul>
    </section>

    <section class="card">
      <h2>Alerts</h2>
      <ul id="alerts" class="list"></ul>
    </section>

    <form id="prompt" class="card">
      <label for="text">Prompt</label>
      <textarea id="text" rows="3" placeholder="What should the agent do?"></textarea>
      <button type="submit">Send</button>
      <p id="prompt-note" class="muted"></p>
    </form>
  </div>
  <p id="errors" class="error"></p>
</main>
<script src="/assets/panel.js" defer></script>
</body>
</html>
`

export const css = `:root {
  color-scheme: light dark;
  --bg: #fbfbfa;
  --fg: #1b1b19;
  --muted: #6b6b66;
  --line: #e3e3df;
  --card: #ffffff;
  --accent: #1b1b19;
}
@media (prefers-color-scheme: dark) {
  :root { --bg: #131312; --fg: #eeece8; --muted: #9a978f; --line: #2b2b28; --card: #1a1a18; --accent: #eeece8; }
}
* { box-sizing: border-box; }
body {
  margin: 0;
  background: var(--bg);
  color: var(--fg);
  font: 15px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif;
}
#app { max-width: 680px; margin: 0 auto; padding: 16px 14px 64px; }
.bar { display: flex; align-items: center; gap: 10px; padding: 6px 0 14px; }
.bar strong { font-size: 15px; letter-spacing: -0.01em; }
.bar .muted { flex: 1; font-size: 12px; }
.card { background: var(--card); border: 1px solid var(--line); border-radius: 12px; padding: 14px; margin-bottom: 12px; }
.card h2 { margin: 0 0 10px; font-size: 12px; font-weight: 600; letter-spacing: 0.04em; text-transform: uppercase; color: var(--muted); }
.list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
.list li { display: flex; align-items: center; gap: 8px; border-bottom: 1px solid var(--line); padding-bottom: 8px; }
.list li:last-child { border-bottom: 0; padding-bottom: 0; }
.list .title { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.list .meta { font-size: 12px; color: var(--muted); }
label { display: block; font-size: 12px; color: var(--muted); margin-bottom: 6px; }
input, textarea {
  width: 100%; padding: 9px 10px; border: 1px solid var(--line); border-radius: 8px;
  background: var(--bg); color: var(--fg); font: inherit;
}
textarea { resize: vertical; }
button {
  padding: 9px 14px; border-radius: 8px; border: 1px solid var(--accent);
  background: var(--accent); color: var(--bg); font: inherit; font-weight: 500;
}
button.ghost { background: transparent; color: var(--fg); border-color: var(--line); }
button:disabled { opacity: 0.5; }
form.card { display: flex; flex-direction: column; gap: 10px; }
.muted { color: var(--muted); font-size: 13px; margin: 0; }
.error { color: #c0392b; font-size: 13px; min-height: 1em; margin: 0; }
@media (prefers-color-scheme: dark) { .error { color: #ff8b7a; } }
`

export const js = `const el = (id) => document.getElementById(id)
const status = el("status")
const view = el("view")
const login = el("login")

let state = undefined
let source

const time = (value) => (value ? new Date(value).toLocaleTimeString() : "")

async function request(path, body) {
  const response = await fetch(path, {
    method: body === undefined ? "GET" : "POST",
    headers: body === undefined ? undefined : { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  const payload = response.headers.get("content-type")?.includes("json") ? await response.json() : undefined
  if (!response.ok) throw new Error(payload?.message ?? response.status + " " + response.statusText)
  return payload
}

function show(signedIn) {
  login.hidden = signedIn
  view.hidden = !signedIn
  document.body.dataset.signedIn = signedIn ? "yes" : "no"
}

function render(next) {
  state = next
  el("errors").textContent = (next.errors ?? []).join(" · ")
  status.textContent =
    (next.readOnly ? "read-only" : "live") + " · " + (next.unacked ?? 0) + " unacknowledged alert(s) · " + time(next.at)

  const sessions = el("sessions")
  sessions.replaceChildren()
  if ((next.sessions ?? []).length === 0) {
    const li = document.createElement("li")
    li.className = "meta"
    li.textContent = "No sessions here yet."
    sessions.append(li)
  }
  for (const session of next.sessions ?? []) {
    const li = document.createElement("li")
    const title = document.createElement("span")
    title.className = "title"
    title.textContent = session.title || session.id
    const meta = document.createElement("span")
    meta.className = "meta"
    meta.textContent = session.running ? "running" : time(session.updated)
    li.append(title, meta)
    sessions.append(li)
  }

  const automations = el("automations")
  automations.replaceChildren()
  if ((next.automations ?? []).length === 0) {
    const li = document.createElement("li")
    li.className = "meta"
    li.textContent = "No automations."
    automations.append(li)
  }
  for (const automation of next.automations ?? []) {
    const li = document.createElement("li")
    const title = document.createElement("span")
    title.className = "title"
    title.textContent = automation.name || automation.id
    const meta = document.createElement("span")
    meta.className = "meta"
    meta.textContent = [automation.enabled ? "scheduled" : "paused", automation.lastOutcome, time(automation.nextRunAt)]
      .filter(Boolean)
      .join(" · ")
    const toggle = document.createElement("button")
    toggle.type = "button"
    toggle.className = "ghost"
    toggle.textContent = automation.enabled ? "Pause" : "Resume"
    toggle.disabled = !!next.readOnly
    toggle.addEventListener("click", () =>
      act({ type: automation.enabled ? "automation.pause" : "automation.resume", id: automation.id }, toggle),
    )
    li.append(title, meta, toggle)
    automations.append(li)
  }

  const alerts = el("alerts")
  alerts.replaceChildren()
  if ((next.alerts ?? []).length === 0) {
    const li = document.createElement("li")
    li.className = "meta"
    li.textContent = "Nothing needs attention."
    alerts.append(li)
  }
  for (const alert of next.alerts ?? []) {
    const li = document.createElement("li")
    const title = document.createElement("span")
    title.className = "title"
    title.textContent = alert.summary
    const meta = document.createElement("span")
    meta.className = "meta"
    meta.textContent = [alert.target, alert.acked ? "acknowledged" : "new", time(alert.at)].filter(Boolean).join(" · ")
    const ack = document.createElement("button")
    ack.type = "button"
    ack.className = "ghost"
    ack.textContent = alert.acked ? "Done" : "Acknowledge"
    ack.disabled = !!next.readOnly || alert.acked
    ack.addEventListener("click", () => act({ type: "heartbeat.ack", id: alert.id }, ack))
    li.append(title, meta, ack)
    alerts.append(li)
  }

  el("prompt").querySelector("button").disabled = !!next.readOnly
  el("text").disabled = !!next.readOnly
}

async function act(action, button) {
  button.disabled = true
  try {
    const result = await request("/panel/action", action)
    if (!result.ok) el("errors").textContent = result.message || "That did not work."
    await load()
  } catch (error) {
    el("errors").textContent = String(error.message ?? error)
  } finally {
    button.disabled = false
  }
}

async function load() {
  try {
    render(await request("/panel/state"))
    show(true)
  } catch (error) {
    if (String(error.message).startsWith("401")) {
      show(false)
      return
    }
    el("errors").textContent = String(error.message ?? error)
  }
}

function stream() {
  if (source) source.close()
  source = new EventSource("/panel/stream")
  source.addEventListener("state", (event) => {
    try {
      render(JSON.parse(event.data))
      show(true)
    } catch {}
  })
  source.addEventListener("error", () => {
    // The browser retries on its own; a lost login shows the PIN form on the next state read.
  })
}

login.addEventListener("submit", async (event) => {
  event.preventDefault()
  el("login-error").textContent = ""
  try {
    await request("/login", { pin: el("pin").value })
    el("pin").value = ""
    await load()
    stream()
  } catch (error) {
    el("login-error").textContent = String(error.message ?? error)
  }
})

el("prompt").addEventListener("submit", async (event) => {
  event.preventDefault()
  const text = el("text").value.trim()
  if (!text) return
  const button = el("prompt").querySelector("button")
  button.disabled = true
  el("prompt-note").textContent = ""
  try {
    const result = await request("/panel/prompt", { text })
    el("text").value = ""
    el("prompt-note").textContent = result.message ?? "Sent."
    await load()
  } catch (error) {
    el("prompt-note").textContent = String(error.message ?? error)
  } finally {
    button.disabled = !!state?.readOnly
  }
})

el("refresh").addEventListener("click", () => load())

load().then(() => {
  if (document.body.dataset.signedIn === "yes") stream()
})
`
