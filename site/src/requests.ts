import "./styles/requests.css"

type Status = "open" | "planned" | "in_progress" | "shipped" | "declined"
type Filter = Status | "all"
type Sort = "top" | "new"

type RequestItem = {
  id: number
  title: string
  body: string
  author: string | null
  status: Status
  pinned: boolean
  votes: number
  voted: boolean
  createdAt: number
  updatedAt: number
}

type Counts = Record<Filter, number>

type BoardResponse = {
  items: RequestItem[]
  total: number
  counts: Counts
}

type VoteResponse = {
  id: number
  votes: number
  voted: boolean
}

const LIMIT = 20
const TITLE_MIN = 6
const TITLE_MAX = 120
const BODY_MIN = 20
const BODY_MAX = 4000
const AUTHOR_MAX = 60
const QUERY_MAX = 120

const STATUS_LABEL: Record<Filter, string> = {
  all: "All",
  open: "Open",
  planned: "Planned",
  in_progress: "In progress",
  shipped: "Shipped",
  declined: "Declined",
}

const DATE_FORMAT = new Intl.DateTimeFormat("en", { month: "short", day: "numeric", year: "numeric" })
const RATE_MESSAGE = "Too many requests. Try again in a moment."
const OFFLINE_MESSAGE = "Could not reach the server. Check the connection and try again."

function need<T extends Element>(selector: string): T {
  const element = document.querySelector<T>(selector)
  if (element === null) throw new Error(`missing element: ${selector}`)
  return element
}

function isFilter(value: string | null | undefined): value is Filter {
  return (
    value === "all" ||
    value === "open" ||
    value === "planned" ||
    value === "in_progress" ||
    value === "shipped" ||
    value === "declined"
  )
}

const form = need<HTMLFormElement>("#req-form")
const titleInput = need<HTMLInputElement>("#req-title")
const bodyInput = need<HTMLTextAreaElement>("#req-body")
const authorInput = need<HTMLInputElement>("#req-author")
const websiteInput = need<HTMLInputElement>("#req-website")
const submitButton = need<HTMLButtonElement>("#req-submit")
const formNotice = need<HTMLDivElement>("#req-form-notice")
const searchInput = need<HTMLInputElement>("#req-q")
const tabList = need<HTMLDivElement>("#req-tabs")
const countStatus = need<HTMLParagraphElement>("#req-count")
const flash = need<HTMLDivElement>("#req-flash")
const errorBox = need<HTMLDivElement>("#req-error")
const results = need<HTMLDivElement>("#req-results")
const loadingLine = need<HTMLParagraphElement>("#req-loading")
const list = need<HTMLDivElement>("#req-list")
const emptyBox = need<HTMLDivElement>("#req-empty")
const moreButton = need<HTMLButtonElement>("#req-more")

const tabButtons = Array.from(tabList.querySelectorAll<HTMLButtonElement>(".req-tab"))
const sortButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".req-sort button"))

let filter: Filter = "all"
let sort: Sort = "top"
let query = ""
let items: RequestItem[] = []
let total = 0
let counts: Counts = { all: 0, open: 0, planned: 0, in_progress: 0, shipped: 0, declined: 0 }
let loading = false
let loaded = false
let errorText = ""
let submitting = false
let loadSeq = 0

const voting = new Set<number>()
let searchTimer: number | undefined
let formTimer: number | undefined
let flashTimer: number | undefined

function syncUrl(): void {
  const params = new URLSearchParams()
  if (filter !== "all") params.set("status", filter)
  if (sort !== "top") params.set("sort", sort)
  if (query !== "") params.set("q", query)
  const search = params.toString()
  history.replaceState(null, "", search === "" ? window.location.pathname : `${window.location.pathname}?${search}`)
}

function readUrl(): void {
  const params = new URLSearchParams(window.location.search)
  const status = params.get("status")
  if (isFilter(status)) filter = status
  const sortParam = params.get("sort")
  if (sortParam === "top" || sortParam === "new") sort = sortParam
  const q = params.get("q")
  if (q !== null) query = q.trim().slice(0, QUERY_MAX)
}

function applyControls(): void {
  for (const button of sortButtons) {
    button.setAttribute("aria-pressed", String(button.dataset.sort === sort))
  }
  for (const button of tabButtons) {
    const active = button.dataset.status === filter
    button.setAttribute("aria-selected", String(active))
    button.tabIndex = active ? 0 : -1
  }
  results.setAttribute("aria-labelledby", `req-tab-${filter}`)
  if (searchInput.value !== query) searchInput.value = query
}

function setFormNotice(kind: "error" | "ok", message: string): void {
  window.clearTimeout(formTimer)
  formNotice.className = `req-form__notice notice notice--${kind === "error" ? "error" : "ok"}`
  formNotice.textContent = message
  if (kind === "ok") {
    formTimer = window.setTimeout(() => {
      formNotice.className = "req-form__notice"
      formNotice.textContent = ""
    }, 6000)
  }
}

function clearFormNotice(): void {
  window.clearTimeout(formTimer)
  formNotice.className = "req-form__notice"
  formNotice.textContent = ""
}

function setFlash(message: string): void {
  window.clearTimeout(flashTimer)
  flash.className = "req-flash notice notice--error"
  flash.textContent = message
  flashTimer = window.setTimeout(() => {
    flash.className = "req-flash"
    flash.textContent = ""
  }, 6000)
}

async function errorMessage(res: Response, fallback: string): Promise<string> {
  if (res.status === 429) return RATE_MESSAGE
  const parsed: unknown = await res.json().catch(() => null)
  if (typeof parsed === "object" && parsed !== null) {
    const record = parsed as { error?: unknown }
    if (typeof record.error === "string" && record.error.trim() !== "") return record.error
  }
  return fallback
}

async function submissionError(res: Response): Promise<string> {
  if (res.status === 429) return RATE_MESSAGE
  const parsed: unknown = await res.json().catch(() => null)
  if (typeof parsed === "object" && parsed !== null) {
    const record = parsed as { error?: unknown; code?: unknown }
    if (record.code === "rejected") return "That submission was rejected."
    if (typeof record.error === "string" && record.error.trim() !== "") return record.error
  }
  return "The request could not be posted. Try again."
}

function buildCaret(): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg"
  const svg = document.createElementNS(ns, "svg")
  svg.setAttribute("viewBox", "0 0 12 12")
  svg.setAttribute("width", "14")
  svg.setAttribute("height", "14")
  svg.setAttribute("fill", "none")
  svg.setAttribute("aria-hidden", "true")
  const path = document.createElementNS(ns, "path")
  path.setAttribute("d", "M6 9.6V2.6m0 0L3 5.6m3-3 3 3")
  path.setAttribute("stroke", "currentColor")
  path.setAttribute("stroke-width", "1.6")
  path.setAttribute("stroke-linecap", "round")
  path.setAttribute("stroke-linejoin", "round")
  svg.append(path)
  return svg
}

function updateVoteButton(button: HTMLButtonElement, item: RequestItem): void {
  button.dataset.voted = String(item.voted)
  button.setAttribute("aria-pressed", String(item.voted))
  const count = button.querySelector<HTMLSpanElement>(".req-vote__n")
  if (count !== null) count.textContent = String(item.votes)
  const label = button.querySelector<HTMLSpanElement>(".req-vote__t")
  if (label !== null) label.textContent = item.voted ? " Voted" : " Vote"
}

function renderItem(item: RequestItem): HTMLElement {
  const article = document.createElement("article")
  article.className = "req"
  article.dataset.id = String(item.id)

  const vote = document.createElement("button")
  vote.type = "button"
  vote.className = "req-vote"
  vote.dataset.voted = String(item.voted)
  vote.setAttribute("aria-pressed", String(item.voted))
  vote.disabled = voting.has(item.id)
  vote.append(buildCaret())

  const voteCount = document.createElement("span")
  voteCount.className = "req-vote__n"
  voteCount.textContent = String(item.votes)
  const voteText = document.createElement("span")
  voteText.className = "req-vote__t"
  voteText.textContent = item.voted ? " Voted" : " Vote"
  const voteFor = document.createElement("span")
  voteFor.className = "sr-only"
  voteFor.textContent = ` for ${item.title}`
  vote.append(voteCount, voteText, voteFor)
  vote.addEventListener("click", () => {
    void toggleVote(item, vote)
  })

  const content = document.createElement("div")
  content.className = "req__body"

  const top = document.createElement("div")
  top.className = "req__top"
  const pill = document.createElement("span")
  pill.className = `status status--${item.status}`
  pill.textContent = STATUS_LABEL[item.status]
  top.append(pill)
  if (item.pinned) {
    const pin = document.createElement("span")
    pin.className = "req__pin"
    pin.textContent = "Pinned"
    top.append(pin)
  }

  const heading = document.createElement("h2")
  heading.className = "req__title"
  heading.textContent = item.title

  const body = document.createElement("p")
  body.className = "req__text"
  body.textContent = item.body

  const meta = document.createElement("div")
  meta.className = "req__meta"
  const author = document.createElement("span")
  const handle = item.author === null ? "" : item.author.trim()
  author.textContent = handle === "" ? "Anonymous" : handle
  const dot = document.createElement("span")
  dot.className = "req__dot"
  dot.setAttribute("aria-hidden", "true")
  dot.textContent = "·"
  const time = document.createElement("time")
  const created = new Date(item.createdAt)
  time.dateTime = created.toISOString()
  time.textContent = DATE_FORMAT.format(created)
  meta.append(author, dot, time)

  content.append(top, heading, body, meta)
  article.append(vote, content)
  return article
}

function buildEmpty(): HTMLElement {
  const wrap = document.createElement("div")
  wrap.className = "req-empty__inner"
  const filtered = filter !== "all" || query !== ""
  const message = document.createElement("p")
  message.textContent = filtered ? "No requests match." : "No requests yet. Post the first one."
  wrap.append(message)
  if (filtered) {
    const clear = document.createElement("button")
    clear.type = "button"
    clear.className = "btn btn--glass"
    clear.textContent = "Clear filters"
    clear.addEventListener("click", () => {
      filter = "all"
      sort = "top"
      query = ""
      searchInput.value = ""
      syncUrl()
      applyControls()
      void loadRequests(true)
    })
    wrap.append(clear)
  }
  return wrap
}

function renderCounts(): void {
  for (const button of tabButtons) {
    const value = button.dataset.status
    const target = button.querySelector<HTMLSpanElement>(".req-tab__n")
    if (target === null) continue
    target.textContent = String(isFilter(value) ? counts[value] : 0)
  }
  countStatus.textContent = loaded ? `${total} ${total === 1 ? "request" : "requests"}` : ""
}

function render(): void {
  list.replaceChildren(...items.map(renderItem))
  if (items.length === 0 && !loading && errorText === "") emptyBox.replaceChildren(buildEmpty())
  else emptyBox.replaceChildren()
  loadingLine.hidden = !(loading && items.length === 0)
  moreButton.hidden = items.length === 0 || items.length >= total
  renderCounts()
}

function showError(message: string): void {
  errorText = message
  const text = document.createElement("span")
  text.textContent = message
  const retry = document.createElement("button")
  retry.type = "button"
  retry.className = "req-retry"
  retry.textContent = "Retry"
  retry.addEventListener("click", () => {
    void loadRequests(items.length === 0)
  })
  errorBox.className = "req-error notice notice--error"
  errorBox.replaceChildren(text, retry)
  render()
}

function clearError(): void {
  if (errorText === "") return
  errorText = ""
  errorBox.className = "req-error"
  errorBox.replaceChildren()
}

async function loadRequests(reset: boolean): Promise<void> {
  const seq = ++loadSeq
  loading = true
  clearError()
  if (reset) {
    items = []
    total = 0
  }
  render()
  moreButton.disabled = true

  const params = new URLSearchParams({
    status: filter,
    sort,
    limit: String(LIMIT),
    offset: String(reset ? 0 : items.length),
  })
  if (query !== "") params.set("q", query)

  try {
    const res = await fetch(`/api/requests?${params.toString()}`, {
      headers: { Accept: "application/json" },
      credentials: "same-origin",
    })
    if (seq !== loadSeq) return
    if (!res.ok) {
      showError(await errorMessage(res, "The board could not be loaded. Try again."))
      return
    }
    const data = (await res.json()) as BoardResponse
    if (seq !== loadSeq) return
    items = reset ? data.items : [...items, ...data.items]
    total = data.total
    counts = data.counts
    loaded = true
  } catch {
    if (seq === loadSeq) showError(OFFLINE_MESSAGE)
  } finally {
    if (seq === loadSeq) {
      loading = false
      moreButton.disabled = false
      render()
    }
  }
}

async function toggleVote(item: RequestItem, button: HTMLButtonElement): Promise<void> {
  if (voting.has(item.id)) return
  voting.add(item.id)
  button.disabled = true
  try {
    const res = await fetch(`/api/requests/${item.id}/vote`, {
      method: item.voted ? "DELETE" : "PUT",
      headers: { Accept: "application/json" },
      credentials: "same-origin",
    })
    if (!res.ok) {
      setFlash(await errorMessage(res, "That vote did not go through. Try again."))
      return
    }
    const data = (await res.json()) as VoteResponse
    item.votes = data.votes
    item.voted = data.voted
    updateVoteButton(button, item)
  } catch {
    setFlash(OFFLINE_MESSAGE)
  } finally {
    voting.delete(item.id)
    button.disabled = false
  }
}

async function submitRequest(): Promise<void> {
  if (submitting) return
  const title = titleInput.value.trim()
  const body = bodyInput.value.trim()
  const author = authorInput.value.trim()

  if (title.length < TITLE_MIN) {
    setFormNotice("error", `Give the request a title of at least ${TITLE_MIN} characters.`)
    titleInput.focus()
    return
  }
  if (title.length > TITLE_MAX) {
    setFormNotice("error", `Keep the title under ${TITLE_MAX} characters.`)
    titleInput.focus()
    return
  }
  if (body.length < BODY_MIN) {
    setFormNotice("error", `Add at least ${BODY_MIN} characters of detail.`)
    bodyInput.focus()
    return
  }
  if (body.length > BODY_MAX) {
    setFormNotice("error", `Keep the details under ${BODY_MAX} characters.`)
    bodyInput.focus()
    return
  }
  if (author.length > AUTHOR_MAX) {
    setFormNotice("error", `Keep the name under ${AUTHOR_MAX} characters.`)
    authorInput.focus()
    return
  }

  submitting = true
  submitButton.disabled = true
  submitButton.textContent = "Posting…"
  clearFormNotice()

  const payload: { title: string; body: string; website: string; author?: string } = {
    title,
    body,
    website: websiteInput.value,
  }
  if (author !== "") payload.author = author

  try {
    const res = await fetch("/api/requests", {
      method: "POST",
      headers: { "Content-Type": "application/json", Accept: "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(payload),
    })
    if (!res.ok) {
      setFormNotice("error", await submissionError(res))
      return
    }
    form.reset()
    sort = "new"
    filter = "all"
    query = ""
    searchInput.value = ""
    syncUrl()
    applyControls()
    setFormNotice("ok", "Posted. It is on the board.")
    void loadRequests(true)
  } catch {
    setFormNotice("error", OFFLINE_MESSAGE)
  } finally {
    submitting = false
    submitButton.disabled = false
    submitButton.textContent = "Post request"
  }
}

form.addEventListener("submit", (event) => {
  event.preventDefault()
  void submitRequest()
})

for (const button of sortButtons) {
  button.addEventListener("click", () => {
    const value = button.dataset.sort
    if (value !== "top" && value !== "new") return
    if (sort === value) return
    sort = value
    syncUrl()
    applyControls()
    void loadRequests(true)
  })
}

for (const button of tabButtons) {
  button.addEventListener("click", () => {
    const value = button.dataset.status
    if (!isFilter(value)) return
    if (filter === value) return
    filter = value
    syncUrl()
    applyControls()
    void loadRequests(true)
  })
}

tabList.addEventListener("keydown", (event: KeyboardEvent) => {
  const key = event.key
  if (key !== "ArrowLeft" && key !== "ArrowRight" && key !== "Home" && key !== "End") return
  if (tabButtons.length === 0) return
  event.preventDefault()
  const current = tabButtons.findIndex((button) => button === document.activeElement)
  const start = current === -1 ? 0 : current
  let next = start
  if (key === "ArrowLeft") next = (start - 1 + tabButtons.length) % tabButtons.length
  else if (key === "ArrowRight") next = (start + 1) % tabButtons.length
  else if (key === "Home") next = 0
  else next = tabButtons.length - 1
  const target = tabButtons[next]
  if (!target) return
  target.focus()
  target.click()
})

searchInput.addEventListener("input", () => {
  window.clearTimeout(searchTimer)
  searchTimer = window.setTimeout(() => {
    const raw = searchInput.value.trim()
    const next = raw.length >= 2 ? raw.slice(0, QUERY_MAX) : ""
    if (next === query) return
    query = next
    syncUrl()
    void loadRequests(true)
  }, 250)
})

moreButton.addEventListener("click", () => {
  if (loading) return
  void loadRequests(false)
})

readUrl()
applyControls()
void loadRequests(true)
