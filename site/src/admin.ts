import "./styles/admin.css"

const STATUSES = ["open", "planned", "in_progress", "shipped", "declined"] as const

type Status = (typeof STATUSES)[number]
type StatusFilter = Status | "all"

const STATUS_LABEL: Record<Status, string> = {
  open: "Open",
  planned: "Planned",
  in_progress: "In progress",
  shipped: "Shipped",
  declined: "Declined",
}

type Counts = { open: number; planned: number; in_progress: number; shipped: number; declined: number; all: number }

type RequestItem = {
  id: number
  title: string
  body: string
  author: string | null
  status: Status
  pinned: boolean
  votes: number
  createdAt: number
  updatedAt: number
}

type AuditItem = {
  id: number
  adminUsername: string
  action: string
  targetType: string
  targetId: string | null
  detail: string | null
  createdAt: number
}

type StatsPayload = { requests: Counts; votes: number; admins: number; lastLoginAt: number | null }
type ListPayload = { items: RequestItem[]; total: number; counts: Counts }
type SessionPayload = { authenticated: boolean; admin?: { username: string }; csrfToken?: string }
type LoginPayload = { admin: { username: string }; csrfToken: string }

type ApiOk<T> = { ok: true; status: number; data: T }
type ApiFail = { ok: false; status: number; error: string; code: string; retryAfter: number | null }
type ApiResult<T> = ApiOk<T> | ApiFail

type FetchOptions = { method?: string; body?: unknown; csrf?: boolean }

let csrfToken: string | null = null
let adminUsername: string | null = null
let statusFilter: StatusFilter = "all"
let query = ""
let currentItems: RequestItem[] = []
let loginPending = false
let listToken = 0
let searchTimer: number | undefined

function must<T extends Element>(selector: string): T {
  const element = document.querySelector<T>(selector)
  if (element === null) throw new Error("missing element: " + selector)
  return element
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className?: string, text?: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag)
  if (className !== undefined) node.className = className
  if (text !== undefined) node.textContent = text
  return node
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
}

function isStatus(value: string): value is Status {
  return (STATUSES as readonly string[]).includes(value)
}

const dateTimeFormatter = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" })
const dateFormatter = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" })

function formatDateTime(value: number): string {
  return Number.isFinite(value) ? dateTimeFormatter.format(new Date(value)) : "—"
}

function formatDate(value: number): string {
  return Number.isFinite(value) ? dateFormatter.format(new Date(value)) : "—"
}

const loginView = must<HTMLElement>("#login-view")
const appView = must<HTMLElement>("#app-view")
const loginForm = must<HTMLFormElement>("#login-form")
const usernameInput = must<HTMLInputElement>("#login-username")
const passwordInput = must<HTMLInputElement>("#login-password")
const loginSubmit = must<HTMLButtonElement>("#login-submit")
const loginError = must<HTMLElement>("#login-error")
const sessionNotice = must<HTMLElement>("#session-notice")
const signedIn = must<HTMLElement>("#signed-in")
const logoutButton = must<HTMLButtonElement>("#logout")
const statsEl = must<HTMLElement>("#stats")
const statsNote = must<HTMLElement>("#stats-note")
const searchInput = must<HTMLInputElement>("#search")
const refreshButton = must<HTMLButtonElement>("#refresh")
const globalError = must<HTMLElement>("#global-error")
const listStatus = must<HTMLElement>("#list-status")
const listMeta = must<HTMLElement>("#list-meta")
const requestList = must<HTMLElement>("#request-list")
const auditList = must<HTMLElement>("#audit-list")
const auditMeta = must<HTMLElement>("#audit-meta")
const filterButtons = Array.from(document.querySelectorAll<HTMLButtonElement>("[data-filter]"))

async function request<T>(path: string, options: FetchOptions = {}): Promise<ApiResult<T>> {
  const headers: Record<string, string> = { Accept: "application/json" }
  if (options.body !== undefined) headers["Content-Type"] = "application/json"
  if (options.csrf === true) {
    if (csrfToken === null) return { ok: false, status: 401, error: "Unauthorized", code: "unauthorized", retryAfter: null }
    headers["x-csrf-token"] = csrfToken
  }

  let response: Response
  try {
    response = await fetch(path, {
      method: options.method ?? "GET",
      credentials: "same-origin",
      headers,
      body: options.body === undefined ? undefined : JSON.stringify(options.body),
    })
  } catch {
    return { ok: false, status: 0, error: "Network error", code: "network_error", retryAfter: null }
  }

  if (response.status === 204) return { ok: true, status: 204, data: null as unknown as T }

  let payload: unknown = null
  try {
    payload = await response.json()
  } catch {
    payload = null
  }

  if (!response.ok) {
    const body = isRecord(payload) ? payload : {}
    const retryFromBody = typeof body.retryAfterSeconds === "number" ? body.retryAfterSeconds : null
    const retryFromHeader = Number.parseInt(response.headers.get("retry-after") ?? "", 10)
    return {
      ok: false,
      status: response.status,
      error: typeof body.error === "string" ? body.error : "Request failed",
      code: typeof body.code === "string" ? body.code : "error",
      retryAfter: retryFromBody ?? (Number.isFinite(retryFromHeader) ? retryFromHeader : null),
    }
  }

  return { ok: true, status: response.status, data: payload as T }
}

function loginErrorMessage(fail: ApiFail): string {
  if (fail.status === 401) return "Invalid username or password."
  if (fail.status === 429) {
    const minutes = Math.max(1, Math.ceil((fail.retryAfter ?? 60) / 60))
    return "Too many attempts. Try again in " + minutes + (minutes === 1 ? " minute." : " minutes.")
  }
  if (fail.status === 0) return "Cannot reach the server. Check the connection and try again."
  return "Sign-in failed. Try again."
}

function mutationMessage(fail: ApiFail): string {
  if (fail.status === 0) return "Cannot reach the server. Check the connection and try again."
  if (fail.status === 400) return fail.error
  if (fail.status === 403) return "That action was rejected. Reload the page and sign in again."
  if (fail.status === 404) return "That request no longer exists. Refresh the list."
  if (fail.status === 429) return "Too many requests. Wait a moment and try again."
  return "Something went wrong. Try again."
}

function showGlobalError(message: string): void {
  globalError.textContent = message
  globalError.hidden = false
}

function clearGlobalError(): void {
  globalError.textContent = ""
  globalError.hidden = true
}

function showLoginMessage(message: string | null): void {
  if (message === null) {
    sessionNotice.textContent = ""
    sessionNotice.hidden = true
    return
  }
  sessionNotice.textContent = message
  sessionNotice.hidden = false
}

function showLoginError(message: string): void {
  loginError.textContent = message
  loginError.hidden = false
}

function clearLoginError(): void {
  loginError.textContent = ""
  loginError.hidden = true
}

function setLoginPending(pending: boolean): void {
  loginPending = pending
  loginSubmit.disabled = pending
  loginSubmit.textContent = pending ? "Signing in…" : "Sign in"
}

function showLogin(message: string | null): void {
  appView.hidden = true
  loginView.hidden = false
  passwordInput.value = ""
  showLoginMessage(message)
  usernameInput.focus()
}

function showApp(): void {
  loginView.hidden = true
  appView.hidden = false
  signedIn.textContent = adminUsername ?? ""
  clearLoginError()
  showLoginMessage(null)
}

function clearDashboard(): void {
  currentItems = []
  requestList.replaceChildren()
  auditList.replaceChildren()
  auditMeta.textContent = ""
  statsEl.replaceChildren()
  statsNote.textContent = ""
  listStatus.textContent = ""
  listMeta.textContent = ""
  clearGlobalError()
}

function sessionExpired(): void {
  csrfToken = null
  adminUsername = null
  clearDashboard()
  showLogin("Your session ended. Sign in again.")
}

function renderStats(stats: StatsPayload): void {
  const figures: { label: string; value: number }[] = [
    { label: "Open", value: stats.requests.open },
    { label: "Planned", value: stats.requests.planned },
    { label: "In progress", value: stats.requests.in_progress },
    { label: "Shipped", value: stats.requests.shipped },
    { label: "Declined", value: stats.requests.declined },
    { label: "Total votes", value: stats.votes },
  ]

  const cells = figures.map((figure) => {
    const cell = el("div", "admin-stats__cell")
    cell.append(el("dt", "admin-stats__label", figure.label), el("dd", "admin-stats__value", String(figure.value)))
    return cell
  })
  statsEl.replaceChildren(...cells)

  const admins = stats.admins
  const last = stats.lastLoginAt === null ? "no sign-in recorded" : formatDateTime(stats.lastLoginAt)
  statsNote.textContent = admins + (admins === 1 ? " admin" : " admins") + " · last sign-in " + last
}

function renderCounts(counts: Counts): void {
  for (const button of filterButtons) {
    const key = button.dataset.filter
    if (key === undefined) continue
    const badge = button.querySelector<HTMLElement>("[data-count]")
    if (badge === null) continue
    const value = key === "all" ? counts.all : counts[key as Status]
    badge.textContent = String(typeof value === "number" ? value : 0)
  }
}

function statusPill(status: Status): HTMLSpanElement {
  return el("span", "status status--" + status, STATUS_LABEL[status])
}

function labelledField(labelText: string, control: HTMLElement, id: string): HTMLDivElement {
  const wrap = el("div", "field")
  const label = el("label", "field__label", labelText)
  label.htmlFor = id
  control.id = id
  wrap.append(label, control)
  return wrap
}

function buildEditForm(item: RequestItem): HTMLFormElement {
  const form = el("form", "req__edit")
  form.hidden = true
  form.noValidate = true

  const titleInput = el("input", "input")
  titleInput.type = "text"
  titleInput.name = "title"
  titleInput.value = item.title
  titleInput.maxLength = 120
  titleInput.required = true

  const authorInput = el("input", "input")
  authorInput.type = "text"
  authorInput.name = "author"
  authorInput.value = item.author ?? ""
  authorInput.maxLength = 60

  const bodyInput = el("textarea", "input")
  bodyInput.name = "body"
  bodyInput.value = item.body
  bodyInput.rows = 6
  bodyInput.maxLength = 4000
  bodyInput.required = true

  const grid = el("div", "req__edit-grid")
  grid.append(
    labelledField("Title", titleInput, "edit-title-" + item.id),
    labelledField("Author", authorInput, "edit-author-" + item.id),
  )

  const message = el("p", "notice notice--error req__form-msg")
  message.hidden = true
  message.dataset.role = "form-message"
  message.setAttribute("role", "status")
  message.setAttribute("aria-live", "polite")

  const actions = el("div", "req__edit-actions")
  const save = el("button", "btn btn--ink req__btn", "Save")
  save.type = "submit"
  const cancel = el("button", "btn btn--glass req__btn", "Cancel")
  cancel.type = "button"
  cancel.dataset.action = "edit-cancel"
  actions.append(save, cancel)

  form.append(grid, labelledField("Details", bodyInput, "edit-body-" + item.id), message, actions)
  return form
}

function buildRow(item: RequestItem): HTMLElement {
  const row = el("article", "req")
  row.dataset.requestId = String(item.id)
  row.dataset.status = item.status
  row.dataset.pinned = String(item.pinned)

  const votes = el("div", "req__votes")
  votes.append(
    el("strong", "req__votes-num", String(item.votes)),
    el("span", "req__votes-label", item.votes === 1 ? "vote" : "votes"),
  )

  const main = el("div", "req__main")
  const top = el("div", "req__top")
  top.append(statusPill(item.status), el("span", "req__id", "#" + item.id))
  if (item.pinned) top.append(el("span", "req__pin", "Pinned"))

  const meta = el("p", "req__meta")
  const parts = [item.author === null || item.author === "" ? "Anonymous" : item.author, formatDate(item.createdAt)]
  if (item.updatedAt !== item.createdAt) parts.push("updated " + formatDate(item.updatedAt))
  meta.textContent = parts.join(" · ")

  main.append(top, el("h3", "req__title", item.title), el("p", "req__body", item.body), meta, buildEditForm(item))

  const controls = el("div", "req__controls")

  const statusWrap = el("div", "req__control")
  const selectLabel = el("label", "sr-only", "Status")
  const selectId = "status-" + item.id
  selectLabel.htmlFor = selectId
  const select = el("select", "input req__select")
  select.id = selectId
  select.dataset.action = "status"
  for (const status of STATUSES) {
    const option = el("option", undefined, STATUS_LABEL[status])
    option.value = status
    select.append(option)
  }
  select.value = item.status
  statusWrap.append(selectLabel, select)

  const pin = el("button", "btn btn--glass req__btn", item.pinned ? "Unpin" : "Pin")
  pin.type = "button"
  pin.dataset.action = "pin"

  const edit = el("button", "btn btn--glass req__btn", "Edit")
  edit.type = "button"
  edit.dataset.action = "edit"

  const remove = el("button", "btn btn--glass req__btn req__btn--stop", "Delete")
  remove.type = "button"
  remove.dataset.action = "delete"

  const confirm = el("div", "req__confirm")
  confirm.hidden = true
  const confirmDelete = el("button", "btn btn--ink req__btn req__btn--stop", "Confirm delete")
  confirmDelete.type = "button"
  confirmDelete.dataset.action = "delete-confirm"
  const cancelDelete = el("button", "btn btn--glass req__btn", "Cancel")
  cancelDelete.type = "button"
  cancelDelete.dataset.action = "delete-cancel"
  confirm.append(confirmDelete, cancelDelete)

  controls.append(statusWrap, pin, edit, remove, confirm)

  const error = el("p", "notice notice--error req__error")
  error.hidden = true
  error.setAttribute("role", "status")
  error.setAttribute("aria-live", "polite")

  row.append(votes, main, controls, error)
  return row
}

function renderRequests(payload: ListPayload): void {
  currentItems = payload.items
  listMeta.textContent = payload.total === 1 ? "1 request" : payload.total + " requests"
  renderCounts(payload.counts)

  if (payload.items.length === 0) {
    listStatus.textContent =
      statusFilter === "all" && query === "" ? "No requests yet." : "Nothing matches this filter."
    requestList.replaceChildren()
    return
  }

  listStatus.textContent = ""
  requestList.replaceChildren(...payload.items.map(buildRow))
}

function renderAudit(items: AuditItem[]): void {
  auditMeta.textContent = items.length === 0 ? "" : items.length + " latest"

  if (items.length === 0) {
    auditList.replaceChildren(el("li", "audit__empty", "No activity yet."))
    return
  }

  const rows = items.map((entry) => {
    const row = el("li", "audit__row")
    const time = el("time", "audit__time", formatDateTime(entry.createdAt))
    if (Number.isFinite(entry.createdAt)) time.dateTime = new Date(entry.createdAt).toISOString()
    const target = entry.targetId === null ? entry.targetType : entry.targetType + " #" + entry.targetId
    row.append(
      time,
      el("span", "audit__admin", entry.adminUsername),
      el("code", "audit__action", entry.action),
      el("span", "audit__target", target),
    )
    if (entry.detail !== null && entry.detail !== "") row.append(el("span", "audit__detail", entry.detail))
    return row
  })
  auditList.replaceChildren(...rows)
}

async function loadRequests(): Promise<void> {
  const params = new URLSearchParams()
  if (statusFilter !== "all") params.set("status", statusFilter)
  if (query !== "") params.set("q", query)
  const search = params.toString()
  const token = ++listToken
  listStatus.textContent = "Loading…"

  const result = await request<ListPayload>("/api/admin/requests" + (search === "" ? "" : "?" + search))
  if (token !== listToken) return

  if (!result.ok) {
    if (result.status === 401) {
      sessionExpired()
      return
    }
    listStatus.textContent = ""
    showGlobalError(mutationMessage(result))
    return
  }

  if (!Array.isArray(result.data.items)) {
    listStatus.textContent = "Could not read the response."
    return
  }

  listStatus.textContent = ""
  renderRequests(result.data)
}

async function loadStats(): Promise<void> {
  const result = await request<StatsPayload>("/api/admin/stats")
  if (!result.ok) {
    if (result.status === 401) {
      sessionExpired()
      return
    }
    showGlobalError(mutationMessage(result))
    return
  }
  renderStats(result.data)
}

async function loadAudit(): Promise<void> {
  const result = await request<{ items: AuditItem[] }>("/api/admin/audit?limit=50")
  if (!result.ok) {
    if (result.status === 401) {
      sessionExpired()
      return
    }
    showGlobalError(mutationMessage(result))
    return
  }
  if (!Array.isArray(result.data.items)) return
  renderAudit(result.data.items)
}

async function refreshAll(): Promise<void> {
  refreshButton.disabled = true
  try {
    await Promise.all([loadStats(), loadRequests(), loadAudit()])
  } finally {
    refreshButton.disabled = false
  }
}

function rowId(row: HTMLElement): number | null {
  const raw = row.dataset.requestId
  if (raw === undefined) return null
  const value = Number.parseInt(raw, 10)
  return Number.isFinite(value) ? value : null
}

function findItem(id: number): RequestItem | undefined {
  return currentItems.find((entry) => entry.id === id)
}

function setRowBusy(row: HTMLElement, busy: boolean): void {
  for (const control of row.querySelectorAll<HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement | HTMLButtonElement>(
    "button, select, input, textarea",
  )) {
    control.disabled = busy
  }
  row.dataset.busy = String(busy)
}

function showRowError(row: HTMLElement, message: string): void {
  const error = row.querySelector<HTMLElement>(".req__error")
  if (error === null) return
  error.textContent = message
  error.hidden = false
}

function clearRowError(row: HTMLElement): void {
  const error = row.querySelector<HTMLElement>(".req__error")
  if (error === null) return
  error.textContent = ""
  error.hidden = true
}

function showFormMessage(form: HTMLFormElement, message: string): void {
  const node = form.querySelector<HTMLElement>('[data-role="form-message"]')
  if (node === null) return
  node.textContent = message
  node.hidden = false
}

function validateEdit(title: string, author: string, body: string): string | null {
  if (title.length < 6 || title.length > 120) return "Title must be between 6 and 120 characters."
  if (author.length > 60) return "Author must be at most 60 characters."
  if (body.length < 20 || body.length > 4000) return "Details must be between 20 and 4000 characters."
  return null
}

async function changeStatus(row: HTMLElement, select: HTMLSelectElement): Promise<void> {
  const id = rowId(row)
  if (id === null) return
  const item = findItem(id)
  if (item === undefined) return
  const next = select.value
  if (!isStatus(next) || next === item.status) return

  setRowBusy(row, true)
  clearRowError(row)
  const result = await request<{ request: RequestItem }>("/api/admin/requests/" + id, {
    method: "PATCH",
    body: { status: next },
    csrf: true,
  })

  if (!result.ok) {
    if (result.status === 401) {
      sessionExpired()
      return
    }
    setRowBusy(row, false)
    select.value = item.status
    showRowError(row, mutationMessage(result))
    return
  }

  await refreshAll()
}

async function togglePin(row: HTMLElement): Promise<void> {
  const id = rowId(row)
  if (id === null) return
  const pinned = row.dataset.pinned !== "true"

  setRowBusy(row, true)
  clearRowError(row)
  const result = await request<{ request: RequestItem }>("/api/admin/requests/" + id, {
    method: "PATCH",
    body: { pinned },
    csrf: true,
  })

  if (!result.ok) {
    if (result.status === 401) {
      sessionExpired()
      return
    }
    setRowBusy(row, false)
    showRowError(row, mutationMessage(result))
    return
  }

  await refreshAll()
}

function openEdit(row: HTMLElement): void {
  const form = row.querySelector<HTMLFormElement>(".req__edit")
  if (form === null) return
  for (const other of requestList.querySelectorAll<HTMLFormElement>(".req__edit")) {
    if (other !== form) other.hidden = true
  }

  const id = rowId(row)
  const item = id === null ? undefined : findItem(id)
  const titleField = form.querySelector<HTMLInputElement>('[name="title"]')
  const authorField = form.querySelector<HTMLInputElement>('[name="author"]')
  const bodyField = form.querySelector<HTMLTextAreaElement>('[name="body"]')
  if (item !== undefined) {
    if (titleField !== null) titleField.value = item.title
    if (authorField !== null) authorField.value = item.author ?? ""
    if (bodyField !== null) bodyField.value = item.body
  }
  const message = form.querySelector<HTMLElement>('[data-role="form-message"]')
  if (message !== null) {
    message.textContent = ""
    message.hidden = true
  }

  form.hidden = false
  titleField?.focus()
}

function closeEdit(row: HTMLElement): void {
  const form = row.querySelector<HTMLFormElement>(".req__edit")
  if (form === null) return
  form.hidden = true
  const message = form.querySelector<HTMLElement>('[data-role="form-message"]')
  if (message !== null) {
    message.textContent = ""
    message.hidden = true
  }
}

async function saveEdit(row: HTMLElement, form: HTMLFormElement): Promise<void> {
  const id = rowId(row)
  if (id === null) return
  const item = findItem(id)
  if (item === undefined) return

  const titleField = form.querySelector<HTMLInputElement>('[name="title"]')
  const authorField = form.querySelector<HTMLInputElement>('[name="author"]')
  const bodyField = form.querySelector<HTMLTextAreaElement>('[name="body"]')
  if (titleField === null || authorField === null || bodyField === null) return

  const title = titleField.value.trim()
  const author = authorField.value.trim()
  const body = bodyField.value.trim()

  const problem = validateEdit(title, author, body)
  if (problem !== null) {
    showFormMessage(form, problem)
    return
  }

  const patch: Record<string, string> = {}
  if (title !== item.title) patch.title = title
  if (body !== item.body) patch.body = body
  if (author !== (item.author ?? "")) patch.author = author

  if (Object.keys(patch).length === 0) {
    closeEdit(row)
    return
  }

  setRowBusy(row, true)
  clearRowError(row)
  const result = await request<{ request: RequestItem }>("/api/admin/requests/" + id, {
    method: "PATCH",
    body: patch,
    csrf: true,
  })

  if (!result.ok) {
    if (result.status === 401) {
      sessionExpired()
      return
    }
    setRowBusy(row, false)
    showFormMessage(form, mutationMessage(result))
    return
  }

  await refreshAll()
}

function openDelete(row: HTMLElement): void {
  for (const other of requestList.querySelectorAll<HTMLElement>(".req")) {
    if (other === row) continue
    const otherConfirm = other.querySelector<HTMLElement>(".req__confirm")
    const otherButton = other.querySelector<HTMLButtonElement>('[data-action="delete"]')
    if (otherConfirm !== null) otherConfirm.hidden = true
    if (otherButton !== null) otherButton.hidden = false
  }
  const confirm = row.querySelector<HTMLElement>(".req__confirm")
  const button = row.querySelector<HTMLButtonElement>('[data-action="delete"]')
  if (confirm === null || button === null) return
  confirm.hidden = false
  button.hidden = true
  confirm.querySelector<HTMLButtonElement>('[data-action="delete-confirm"]')?.focus()
}

function closeDelete(row: HTMLElement): void {
  const confirm = row.querySelector<HTMLElement>(".req__confirm")
  const button = row.querySelector<HTMLButtonElement>('[data-action="delete"]')
  if (confirm !== null) confirm.hidden = true
  if (button !== null) {
    button.hidden = false
    button.focus()
  }
}

async function deleteRequest(row: HTMLElement): Promise<void> {
  const id = rowId(row)
  if (id === null) return

  setRowBusy(row, true)
  clearRowError(row)
  const result = await request<null>("/api/admin/requests/" + id, { method: "DELETE", csrf: true })

  if (!result.ok) {
    if (result.status === 401) {
      sessionExpired()
      return
    }
    setRowBusy(row, false)
    showRowError(row, mutationMessage(result))
    return
  }

  await refreshAll()
}

requestList.addEventListener("click", (event) => {
  const target = event.target
  if (!(target instanceof HTMLElement)) return
  const actionEl = target.closest<HTMLElement>("[data-action]")
  if (actionEl === null) return
  const row = actionEl.closest<HTMLElement>(".req")
  if (row === null) return

  switch (actionEl.dataset.action) {
    case "pin":
      void togglePin(row)
      break
    case "edit":
      openEdit(row)
      break
    case "edit-cancel":
      closeEdit(row)
      break
    case "delete":
      openDelete(row)
      break
    case "delete-confirm":
      void deleteRequest(row)
      break
    case "delete-cancel":
      closeDelete(row)
      break
    default:
      break
  }
})

requestList.addEventListener("change", (event) => {
  const target = event.target
  if (!(target instanceof HTMLSelectElement) || target.dataset.action !== "status") return
  const row = target.closest<HTMLElement>(".req")
  if (row === null) return
  void changeStatus(row, target)
})

requestList.addEventListener("submit", (event) => {
  const form = event.target
  if (!(form instanceof HTMLFormElement)) return
  event.preventDefault()
  const row = form.closest<HTMLElement>(".req")
  if (row === null) return
  void saveEdit(row, form)
})

for (const button of filterButtons) {
  button.addEventListener("click", () => {
    const key = button.dataset.filter
    if (key === undefined) return
    const next: StatusFilter = key === "all" ? "all" : isStatus(key) ? key : "all"
    if (next === statusFilter) return
    statusFilter = next
    for (const other of filterButtons) other.setAttribute("aria-pressed", String(other === button))
    void loadRequests()
  })
}

searchInput.addEventListener("input", () => {
  if (searchTimer !== undefined) window.clearTimeout(searchTimer)
  searchTimer = window.setTimeout(() => {
    searchTimer = undefined
    query = searchInput.value.trim()
    void loadRequests()
  }, 250)
})

refreshButton.addEventListener("click", () => {
  clearGlobalError()
  void refreshAll()
})

loginForm.addEventListener("submit", (event) => {
  event.preventDefault()
  if (loginPending) return

  const username = usernameInput.value.trim()
  const password = passwordInput.value
  if (username === "" || password === "") {
    showLoginError("Enter a username and password.")
    return
  }

  clearLoginError()
  setLoginPending(true)
  void (async () => {
    const result = await request<LoginPayload>("/api/auth/login", {
      method: "POST",
      body: { username, password },
    })
    setLoginPending(false)

    if (!result.ok) {
      showLoginError(loginErrorMessage(result))
      passwordInput.value = ""
      passwordInput.focus()
      return
    }

    csrfToken = result.data.csrfToken
    adminUsername = result.data.admin.username
    passwordInput.value = ""
    clearGlobalError()
    showApp()
    await refreshAll()
  })()
})

logoutButton.addEventListener("click", () => {
  logoutButton.disabled = true
  void (async () => {
    await request<null>("/api/auth/logout", { method: "POST", csrf: true })
    logoutButton.disabled = false
    csrfToken = null
    adminUsername = null
    clearDashboard()
    showLogin(null)
  })()
})

async function init(): Promise<void> {
  const result = await request<SessionPayload>("/api/auth/session")
  if (result.ok && result.data.authenticated && typeof result.data.csrfToken === "string") {
    csrfToken = result.data.csrfToken
    adminUsername = result.data.admin?.username ?? "admin"
    showApp()
    await refreshAll()
    return
  }
  showLogin(null)
}

void init()
