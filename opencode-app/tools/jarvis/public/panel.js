import { createReactorView } from "/ironman.js"

const $ = (selector) => document.querySelector(selector)
const $$ = (selector) => [...document.querySelectorAll(selector)]

const el = {
  reactor: $("#reactor"),
  statusLabel: $("#status-label"),
  statusDetail: $("#status-detail"),
  badgeBackend: $("#badge-backend"),
  badgeLatency: $("#badge-latency"),
  badgeTurn: $("#badge-turn"),
  feed: $("#feed"),
  feedEmpty: $("#feed-empty"),
  feedCount: $("#feed-count"),
  toast: $("#toast"),
  ptt: $("#btn-ptt"),
  pttLabel: $("#ptt-label"),
  stop: $("#btn-stop"),
  mute: $("#btn-mute"),
  reset: $("#btn-reset"),
  refresh: $("#btn-refresh"),
  wake: $("#btn-wake"),
  testVoice: $("#btn-test-voice"),
  textForm: $("#text-form"),
  textInput: $("#text-input"),
  selectMic: $("#select-microphone"),
  selectVoice: $("#select-voice"),
  hint: $("#hardware-hint"),
  backendHint: $("#backend-hint"),
  readoutStt: $("#readout-stt"),
  readoutTts: $("#readout-tts"),
  readoutVoice: $("#readout-voice"),
  readoutMic: $("#readout-mic"),
  readoutState: $("#readout-state"),
  readoutModel: $("#readout-model"),
  readoutSession: $("#readout-session"),
  badgeModel: $("#badge-model"),
  ironCanvas: $("#ironman-canvas"),
  reactorFallback: $("#reactor-fallback"),
  captionBottom: $("#reactor-caption-bottom"),
  selectModel: $("#select-model"),
  selectThinking: $("#select-thinking"),
  refreshCatalog: $("#btn-refresh-catalog"),
  catalogHint: $("#catalog-hint"),
  localSttList: $("#local-stt-list"),
  localTtsList: $("#local-tts-list"),
}

const reactorView = el.ironCanvas ? createReactorView(el.ironCanvas) : null
if (reactorView) el.reactor.classList.add("gl-active")

let state = null
let busyLocal = false
let toastTimer = undefined

function showToast(message, isError = false) {
  el.toast.textContent = message
  el.toast.hidden = false
  el.toast.classList.toggle("toast-err", isError)
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => {
    el.toast.hidden = true
  }, 3200)
}

async function api(path, body) {
  const response = await fetch(path, {
    method: body === undefined ? "GET" : "POST",
    headers: body === undefined ? undefined : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  let data
  try {
    data = await response.json()
  } catch {
    data = { ok: false, error: "Invalid response from panel server." }
  }
  if (!response.ok && !data.snapshot) {
    const error = new Error(data.error || "HTTP " + response.status)
    error.data = data
    throw error
  }
  return data
}

function settingInputs() {
  return $$("[data-setting]")
}

function setControlValue(input, value) {
  if (input.type === "checkbox") {
    input.checked = Boolean(value)
    return
  }
  if (input.type === "password") {
    input.value = ""
    input.placeholder = value ? "saved — leave blank to keep" : "not set"
    return
  }
  if (input.tagName === "SELECT") {
    const wanted = value === undefined || value === null ? "" : String(value)
    if (wanted && ![...input.options].some((option) => option.value === wanted)) {
      const option = document.createElement("option")
      option.value = wanted
      option.textContent = wanted
      input.append(option)
    }
    input.value = wanted
    return
  }
  input.value = value ?? ""
}

function fillSelect(select, options, value) {
  const current = value ?? select.value
  const placeholder = select.dataset.emptyLabel || ""
  select.replaceChildren()
  if (placeholder) {
    const option = document.createElement("option")
    option.value = ""
    option.textContent = placeholder
    select.append(option)
  }
  for (const item of options) {
    const option = document.createElement("option")
    option.value = item.value
    option.textContent = item.label
    select.append(option)
  }
  if (current && !options.some((item) => item.value === current)) {
    const option = document.createElement("option")
    option.value = current
    option.textContent = current + " (unavailable)"
    select.append(option)
  }
  select.value = current ?? ""
}

function renderHardware(hardware) {
  if (!hardware) return
  const devices = hardware.devices || []
  const micOptions = devices.map((device) => ({
    value: String(device.index),
    label: device.index + " · " + device.name,
  }))
  const currentMic = state?.settings?.microphone ?? ""
  el.selectMic.dataset.emptyLabel = "System default microphone"
  fillSelect(el.selectMic, micOptions, currentMic)

  const voices = hardware.voices || []
  const currentVoice = state?.settings?.sapiVoice ?? ""
  el.selectVoice.dataset.emptyLabel = "System default voice"
  fillSelect(
    el.selectVoice,
    voices.map((voice) => ({ value: voice.name, label: voice.name + " (" + voice.culture + ")" })),
    currentVoice,
  )

  const recognizers = hardware.recognizers || []
  const parts = []
  parts.push(devices.length + " input device" + (devices.length === 1 ? "" : "s"))
  parts.push(voices.length + " voice" + (voices.length === 1 ? "" : "s"))
  parts.push(recognizers.length + " recognizer" + (recognizers.length === 1 ? "" : "s"))
  if (!hardware.loaded) parts.push("loading…")
  if (hardware.error) parts.push("error: " + hardware.error)
  el.hint.textContent = parts.join(" · ")
  el.readoutMic.textContent = currentMic === "" ? "system default" : (devices.find((d) => String(d.index) === currentMic)?.name || currentMic)
}

function modelShortName(ref, catalog) {
  if (!ref) return "default"
  const model = (catalog?.models || []).find((entry) => entry.ref === ref)
  return model ? (model.name || model.id) : ref
}

function renderCatalog(next) {
  const catalog = next.catalog || { models: [], providers: [] }
  const models = catalog.models || []
  const settings = next.settings || {}
  const currentRef = settings.modelRef || ""
  const currentThinking = settings.thinkingLevel || ""

  const options = models.map((model) => ({
    value: model.ref,
    label: (model.providerName || model.providerID || "model") + " / " + (model.name || model.id) + (model.variants?.length ? " [" + model.variants.join("|") + "]" : ""),
  }))
  el.selectModel.dataset.emptyLabel = "Backend default"
  fillSelect(el.selectModel, options, currentRef)

  const selectedModel = models.find((model) => model.ref === currentRef)
  const levels = []
  for (const level of ["low", "medium", "high", "max"]) levels.push(level)
  for (const variant of selectedModel?.variants || []) if (!levels.includes(variant)) levels.push(variant)
  const levelOptions = levels.map((level) => ({ value: level, label: level.toUpperCase() }))
  el.selectThinking.dataset.emptyLabel = "Model default"
  fillSelect(el.selectThinking, levelOptions, currentThinking)

  const parts = []
  if (catalog.loading) parts.push("loading…")
  parts.push((catalog.source || "backend") + ": " + models.length + " model" + (models.length === 1 ? "" : "s"))
  if (selectedModel?.variants?.length) parts.push("variants: " + selectedModel.variants.join(", "))
  if (catalog.error) parts.push("error: " + catalog.error)
  el.catalogHint.textContent = parts.join(" · ")

  const modelLabel = currentRef ? modelShortName(currentRef, catalog) + (currentThinking ? " #" + currentThinking : "") : (currentThinking ? "default #" + currentThinking : "default")
  el.badgeModel.textContent = "MODEL " + modelLabel.toUpperCase()
  el.badgeModel.title = catalog.source ? "Catalog source: " + catalog.source : ""
  el.readoutModel.textContent = modelLabel
}

function localRow(provider, info) {
  const row = document.createElement("div")
  row.className = "local-row"
  const box = document.createElement("div")
  box.className = "local-info"
  const name = document.createElement("span")
  name.className = "local-name"
  name.textContent = provider
  const hint = document.createElement("span")
  hint.className = "local-hint"
  hint.textContent = info?.hint || "Not checked yet"
  box.append(name, hint)
  const state = document.createElement("span")
  state.className = "local-state " + (info?.ready ? "ready" : "missing")
  state.textContent = info?.ready ? "READY" : "SETUP"
  const button = document.createElement("button")
  button.type = "button"
  button.className = "btn"
  button.dataset.prepareLocal = provider
  button.textContent = info?.ready ? "REPAIR" : "PREPARE"
  button.disabled = Boolean(stateBusyPrepare)
  const right = document.createElement("div")
  right.className = "control-row"
  right.append(state, button)
  row.append(box, right)
  return row
}

let stateBusyPrepare = undefined
function renderLocal(next) {
  const local = next.local || {}
  const providers = local.providers || {}
  const progress = next.localProgress
  for (const [container, names] of [[el.localTtsList, ["kokoro", "piper"]], [el.localSttList, ["faster-whisper", "moonshine"]]]) {
    if (!container) continue
    const fragment = document.createDocumentFragment()
    for (const provider of names) fragment.append(localRow(provider, providers[provider]))
    if (progress && names.includes(progress.provider)) {
      const line = document.createElement("p")
      line.className = "local-progress"
      line.textContent = progress.message
      fragment.append(line)
    }
    container.replaceChildren(fragment)
  }
  if (local.error) el.hint.textContent = (el.hint.textContent ? el.hint.textContent + " · " : "") + "local: " + local.error
}

function statusCopy(status) {
  if (status === "listening") return ["LISTENING", "Capturing microphone audio"]
  if (status === "thinking") return ["THINKING", "Waiting for assistant backend"]
  if (status === "speaking") return ["SPEAKING", "Voice output active"]
  return ["IDLE", "Awaiting operator input"]
}

function renderState(next) {
  if (!next) return
  state = next
  const settings = next.settings || {}
  const effective = next.effective || {}

  el.reactor.dataset.status = next.status || "idle"
  el.reactor.setAttribute("aria-label", "Status: " + (next.status || "idle"))
  const [label, detail] = statusCopy(next.status)
  el.statusLabel.textContent = label
  el.statusDetail.textContent = detail

  el.badgeBackend.textContent = "BACKEND " + String(next.backend?.name || "unavailable").toUpperCase()
  el.badgeBackend.className = "badge " + (next.backend?.name === "unavailable" ? "badge-err" : "badge-live")
  el.badgeBackend.title = next.backend?.description || ""
  el.badgeLatency.textContent = "LAT " + (next.metrics?.lastLatencyMs !== undefined ? next.metrics.lastLatencyMs + "ms" : "—")
  el.badgeLatency.className = "badge " + (next.metrics?.lastOk === false ? "badge-err" : "badge-amber")
  el.badgeTurn.textContent = "TURN " + (next.metrics?.turns ?? 0)

  for (const input of settingInputs()) {
    const key = input.dataset.setting
    if (input === document.activeElement && input.type !== "checkbox" && input.tagName !== "SELECT") continue
    if (input.type === "password") {
      setControlValue(input, settings.sidecarPassword)
      continue
    }
    setControlValue(input, settings[key])
  }
  for (const button of $$("[data-input-mode]")) {
    button.setAttribute("aria-pressed", String(button.dataset.inputMode === settings.inputMode))
  }
  renderHardware(next.hardware)
  renderCatalog(next)
  renderLocal(next)
  reactorView?.setStatus(next.status || "idle")

  el.readoutStt.textContent = effective.sttProvider + " · " + effective.sttCulture
  el.readoutTts.textContent = effective.ttsProvider + (effective.ttsProvider === "sapi" ? " · rate " + effective.rate : "")
  el.readoutVoice.textContent = effective.ttsProvider === "kokoro" || effective.ttsProvider === "piper"
    ? (effective.localVoice || "local default")
    : (effective.voice || "system default")
  const session = next.session || {}
  el.readoutSession.textContent = session.id
    ? session.mode + " · " + session.id
    : session.mode === "local-history"
      ? "local history (no server session)"
      : "not started"
  el.readoutSession.title = session.id ? "Session " + session.id + (session.persistent ? " (persisted in state dir)" : "") : ""
  el.readoutState.textContent = next.stateDir || ""

  el.mute.setAttribute("aria-pressed", String(!settings.speak))
  el.mute.textContent = settings.speak ? "MUTE" : "UNMUTED"
  el.wake.setAttribute("aria-pressed", String(Boolean(next.wakeArmed)))
  el.wake.textContent = next.wakeArmed ? "WAKE LISTENER ARMED" : "ARM WAKE LISTENER"

  const listening = next.status === "listening" || next.listening
  el.ptt.classList.toggle("is-listening", Boolean(listening))
  el.ptt.disabled = Boolean(next.busy) || busyLocal
  el.pttLabel.textContent = listening ? "LISTENING…" : settings.inputMode === "text" ? "FOCUS TEXT INPUT" : "PUSH TO TALK"
  el.stop.disabled = next.status !== "speaking"

  const backendLine = next.backend?.description || "unavailable"
  const flags = []
  if (effective.hasLlmKey) flags.push("LLM key set")
  if (effective.sidecarTarget) flags.push("sidecar " + effective.sidecarTarget)
  if (effective.cliFound) flags.push("CLI found")
  if (next.session?.id) flags.push("session " + next.session.id)
  if (next.session?.mode === "local-history") flags.push("local history")
  if (effective.backendError) flags.push("error: " + effective.backendError)
  el.backendHint.textContent = backendLine + (flags.length ? " · " + flags.join(" · ") : "")

  renderFeed(next.transcript || [])
  el.wake.disabled = settings.inputMode !== "wake"
}

let lastFeedSignature = ""
function renderFeed(entries) {
  const signature = entries.map((entry) => entry.id + ":" + entry.role + ":" + entry.text.length).join("|")
  if (signature === lastFeedSignature) return
  lastFeedSignature = signature
  el.feedCount.textContent = entries.length + " entr" + (entries.length === 1 ? "y" : "ies")
  if (!entries.length) {
    el.feed.replaceChildren(el.feedEmpty)
    el.feedEmpty.hidden = false
    return
  }
  const nearBottom = el.feed.scrollHeight - el.feed.scrollTop - el.feed.clientHeight < 80
  const fragment = document.createDocumentFragment()
  for (const entry of entries) {
    const article = document.createElement("article")
    article.className = "entry entry-" + entry.role
    const meta = document.createElement("div")
    meta.className = "entry-meta"
    const role = document.createElement("span")
    role.className = "entry-role"
    role.textContent = entry.role === "jarvis" ? "JARVIS" : entry.role.toUpperCase()
    const time = document.createElement("span")
    const date = new Date(entry.time)
    time.textContent = date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" })
    meta.append(role, time)
    const text = document.createElement("div")
    text.className = "entry-text"
    text.textContent = entry.text
    article.append(meta, text)
    fragment.append(article)
  }
  el.feed.replaceChildren(fragment)
  if (nearBottom) el.feed.scrollTop = el.feed.scrollHeight
}

function applySnapshotResponse(data) {
  if (data?.snapshot) {
    renderState(data.snapshot)
    return true
  }
  if (data?.transcript) {
    renderState(data)
    return true
  }
  return false
}

async function saveSetting(patch) {
  try {
    const data = await api("/api/settings", patch)
    renderState(data)
  } catch (error) {
    showToast(error.message, true)
  }
}

for (const input of settingInputs()) {
  const key = input.dataset.setting
  if (input.type === "checkbox") {
    input.addEventListener("change", () => saveSetting({ [key]: input.checked }))
  } else if (input.tagName === "SELECT") {
    input.addEventListener("change", () => saveSetting({ [key]: input.value }))
  } else {
    input.addEventListener("change", () => {
      const value = input.type === "number" ? Number(input.value) : input.value
      if (key === "sidecarPassword") {
        if (input.value === "") return
        saveSetting({ [key]: input.value })
        return
      }
      saveSetting({ [key]: value })
    })
  }
}

for (const button of $$("[data-input-mode]")) {
  button.addEventListener("click", async () => {
    const mode = button.dataset.inputMode
    await saveSetting({ inputMode: mode })
    if (mode === "wake") {
      try {
        const data = await api("/api/wake", { enabled: true })
        renderState(data)
        showToast("Wake listener armed")
      } catch (error) {
        showToast(error.message, true)
      }
    } else if (state?.wakeArmed) {
      try {
        renderState(await api("/api/wake", { enabled: false }))
      } catch (error) {
        showToast(error.message, true)
      }
    }
    if (mode === "text") el.textInput.focus()
  })
}

el.ptt.addEventListener("click", async () => {
  const mode = state?.settings?.inputMode || "ptt"
  if (mode === "text") {
    el.textInput.focus()
    return
  }
  if (busyLocal || state?.busy) return
  if (mode === "wake") {
    el.textInput.focus()
    showToast("Type the request or say the wake word, then the command")
    if (!state?.wakeArmed) {
      try {
        renderState(await api("/api/wake", { enabled: true }))
      } catch (error) {
        showToast(error.message, true)
      }
    }
    return
  }
  busyLocal = true
  el.ptt.disabled = true
  el.pttLabel.textContent = "LISTENING…"
  try {
    const data = await api("/api/listen", {})
    applySnapshotResponse(data)
    if (data.ok === false && data.error) showToast(data.error, true)
  } catch (error) {
    showToast(error.message, true)
  } finally {
    busyLocal = false
    if (state) renderState(state)
  }
})

el.wake.addEventListener("click", async () => {
  const wanted = !state?.wakeArmed
  try {
    const data = await api("/api/wake", { enabled: wanted })
    renderState(data)
    showToast(wanted ? "Wake listener armed" : "Wake listener stopped")
  } catch (error) {
    showToast(error.message, true)
  }
})

el.textForm.addEventListener("submit", async (event) => {
  event.preventDefault()
  const text = el.textInput.value.trim()
  if (!text || busyLocal || state?.busy) return
  busyLocal = true
  el.textInput.value = ""
  try {
    const data = await api("/api/input", { text })
    applySnapshotResponse(data)
  } catch (error) {
    showToast(error.message, true)
    if (!applySnapshotResponse(error.data || {})) {
      const snapshot = await api("/api/state").catch(() => undefined)
      if (snapshot) renderState(snapshot)
    }
  } finally {
    busyLocal = false
    if (state) renderState(state)
  }
})

el.stop.addEventListener("click", async () => {
  try {
    renderState(await api("/api/stop-speaking", {}))
  } catch (error) {
    showToast(error.message, true)
  }
})

el.mute.addEventListener("click", () => {
  const speak = !(state?.settings?.speak ?? true)
  saveSetting({ speak })
})

el.reset.addEventListener("click", async () => {
  try {
    lastFeedSignature = ""
    renderState(await api("/api/reset", {}))
    showToast("History and transcript cleared")
  } catch (error) {
    showToast(error.message, true)
  }
})

el.refresh.addEventListener("click", async () => {
  try {
    renderState(await api("/api/refresh", {}))
    showToast("Hardware refreshed")
  } catch (error) {
    showToast(error.message, true)
  }
})

el.refreshCatalog?.addEventListener("click", async () => {
  el.refreshCatalog.disabled = true
  try {
    const data = await api("/api/catalog/refresh", {})
    if (data.snapshot) renderState(data.snapshot)
    showToast(data.ok === false ? "Model catalog: " + (data.error || "unavailable") : "Model catalog refreshed")
  } catch (error) {
    showToast(error.message, true)
  } finally {
    el.refreshCatalog.disabled = false
  }
})

for (const container of [el.localTtsList, el.localSttList]) {
  container?.addEventListener("click", async (event) => {
    const button = event.target.closest("[data-prepare-local]")
    if (!button || button.disabled) return
    const provider = button.dataset.prepareLocal
    stateBusyPrepare = provider
    if (state) renderState(state)
    showToast("Preparing " + provider + " — this downloads the model files with progress")
    try {
      const data = await api("/api/local/prepare", { provider })
      renderState(data)
      showToast("Local provider ready: " + provider)
    } catch (error) {
      showToast(error.message, true)
      const snapshot = await api("/api/state").catch(() => undefined)
      if (snapshot) renderState(snapshot)
    } finally {
      stateBusyPrepare = undefined
      if (state) renderState(state)
    }
  })
}

setInterval(() => {
  if (!el.captionBottom) return
  const level = reactorView?.getLevel() ?? 0
  el.captionBottom.textContent = "OUTPUT " + Math.round(Math.max(0, Math.min(1, level)) * 100) + "%"
}, 120)

el.testVoice.addEventListener("click", async () => {
  el.testVoice.disabled = true
  try {
    renderState(await api("/api/speak-test", { text: "Jarvis systems online." }))
    showToast("Voice test complete")
  } catch (error) {
    showToast(error.message, true)
  } finally {
    el.testVoice.disabled = false
  }
})

const CODES = { Space: "Space", Enter: "Enter", Tab: "Tab" }
function matchesPttKey(event) {
  const configured = state?.settings?.pttKey || "Space"
  return event.code === configured || event.key === configured || event.key.toLowerCase() === configured.toLowerCase() || CODES[configured] === event.code
}

let pttDown = false
function isTypingTarget(target) {
  if (!target) return false
  const tag = target.tagName
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable
}

window.addEventListener("keydown", (event) => {
  if (isTypingTarget(event.target)) return
  if (event.key === "Escape") {
    api("/api/cancel", {}).then((data) => renderState(data)).catch(() => {})
    return
  }
  if (!pttDown && matchesPttKey(event) && (state?.settings?.inputMode || "ptt") === "ptt") {
    event.preventDefault()
    pttDown = true
    el.ptt.click()
  }
})

window.addEventListener("keyup", (event) => {
  if (matchesPttKey(event)) pttDown = false
})

function connectEvents() {
  const source = new EventSource("/api/events")
  source.addEventListener("state", (event) => {
    try {
      renderState(JSON.parse(event.data))
    } catch {
      // Ignore malformed frame.
    }
  })
  source.onerror = () => {
    showToast("Panel stream reconnecting…", true)
  }
}

async function boot() {
  try {
    const snapshot = await api("/api/state")
    renderState(snapshot)
  } catch (error) {
    showToast("Could not load panel state: " + error.message, true)
  }
  connectEvents()
}

boot()
