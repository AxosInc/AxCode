import { spawn } from "node:child_process"
import { randomBytes, randomInt } from "node:crypto"
import { existsSync, rmSync } from "node:fs"
import { homedir, tmpdir } from "node:os"
import { join } from "node:path"
import { createServer } from "node:net"
import type { ProvisionedAccount } from "./pool.js"
import { DEFAULT_MODEL } from "./catalog.js"

const SUMUS_ORIGIN = "https://sumus.ai"
const CHROME_CDP_TIMEOUT = 180_000
const FIRST_NAMES = ["Aiden", "Briar", "Cade", "Dana", "Ellis", "Finch", "Gale", "Hollis", "Iris", "Jules", "Kai", "Lior", "Mara", "Nova", "Oren", "Piper", "Quinn", "Rowan", "Sage", "Tate", "Uma", "Vale", "Wren", "Zane"]
const LAST_NAMES = ["Ashford", "Beckett", "Calloway", "Drummond", "Ellison", "Fletcher", "Grantham", "Holloway", "Iverson", "Juniper", "Kessler", "Lancaster", "Marlow", "Nightingale", "Oswald", "Pemberton", "Quinlan", "Rothwell", "Sherwood", "Thorne", "Underwood", "Vance", "Whitfield", "York"]
const DEFAULT_DOMAINS = ["axdiscord.com", "chunkypickaxe.com", "axtracker.cc", "grdstn.eu"]

type TempMailConfig = {
  accountId: string
  apiToken: string
  databaseId: string
  discordUserId: string
  domains: string[]
}

type D1Result<T> = { results?: T[]; success?: boolean; error?: string | null }

export async function provisionSumusAccount(): Promise<ProvisionedAccount> {
  const mail = await loadTempMailConfig()
  const identity = await createTempMailIdentity(mail)
  const chrome = await launchChrome()
  try {
    const page = await connectPage(chrome.port)
    await page.send("Page.enable")
    await page.send("Runtime.enable")
    const workspaceId = await signupAndLogin(page, identity.email, mail)
    const app = await createAppAccount(page, workspaceId)
    const cookie = await readCookies(page)
    return {
      email: identity.email,
      apiKey: app.apiKey,
      workspaceId,
      agentId: app.agentId,
      cookie,
      model: DEFAULT_MODEL,
    }
  } finally {
    chrome.close()
  }
}

async function signupAndLogin(page: CdpPage, email: string, mail: TempMailConfig) {
  await page.navigate(SUMUS_ORIGIN + "/app/sign-in")
  await page.sleep(1800)
  await page.evaluate(`(() => {
    const els = [...document.querySelectorAll("button, a, [role=button]")];
    const el = els.find((item) => /continue with email/i.test(item.textContent || ""));
    if (!el) return "missing";
    el.click();
    return "clicked";
  })()`)
  await page.waitFor(async () => {
    const ok = await page.evaluate('Boolean(document.querySelector("input[type=email]"))')
    return ok === true
  }, 30_000, "email input")
  await page.evaluate(`(() => {
    const input = document.querySelector("input[type=email]");
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    setter.call(input, ${JSON.stringify(email)});
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
    return input.value;
  })()`)
  await page.sleep(2500)
  await solveTurnstile(page)
  await page.evaluate(`(() => {
    const buttons = [...document.querySelectorAll("button[type=submit], button")];
    const submit = buttons.find((item) => item.type === "submit" && item.offsetParent !== null)
      || buttons.find((item) => /send code/i.test(item.textContent || "") && item.offsetParent !== null);
    if (!submit) return "missing";
    submit.click();
    return "clicked";
  })()`)
  const code = await waitForEmailCode(email, mail)
  await page.waitFor(async () => {
    const ok = await page.evaluate('document.querySelectorAll("input[inputmode=numeric]").length > 0 || Boolean(document.querySelector("input[autocomplete=one-time-code]"))')
    return ok === true
  }, 30_000, "otp input")
  await page.evaluate(`(() => {
    const input = document.querySelector("input[inputmode=numeric], input[autocomplete=one-time-code]");
    if (input) { input.focus(); input.click(); }
    return Boolean(input);
  })()`)
  for (const digit of code) {
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", text: digit, unmodifiedText: digit, key: digit, code: "Digit" + digit })
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: digit, code: "Digit" + digit })
    await page.sleep(80)
  }
  const workspace = await page.waitFor(async () => {
    const info = await page.evaluate('({ url: location.href, path: location.pathname })')
    const value = info as { url: string; path: string }
    const match = /\/app\/w\/([0-9a-f-]{36})/.exec(value.path)
    if (match) return match[1]
    if (value.path.startsWith("/app") && !value.path.includes("sign-in")) {
      const resolved = await page.evaluate(`fetch("/api/app/workspaces", { headers: { accept: "application/json" } }).then((r) => r.json()).then((j) => j.workspaces?.[0]?.id || j[0]?.id || null).catch(() => null)`)
      if (typeof resolved === "string" && resolved.length > 0) return resolved
    }
    return undefined
  }, 60_000, "workspace redirect")
  return workspace as string
}

async function solveTurnstile(page: CdpPage) {
  const tokenReady = async () => {
    const value = await page.evaluate('(() => { const el = document.querySelector("input[name=cf-turnstile-response]"); return el ? el.value : ""; })()')
    return typeof value === "string" && value.length > 0
  }
  if (await tokenReady()) return
  for (let attempt = 0; attempt < 4; attempt++) {
    const rect = (await page.evaluate(`(() => {
      const frame = document.querySelector("iframe[src*='challenges.cloudflare.com']");
      if (!frame) return null;
      const r = frame.getBoundingClientRect();
      return { x: r.x, y: r.y, width: r.width, height: r.height };
    })()`)) as { x: number; y: number; width: number; height: number } | null
    if (rect) {
      const x = rect.x + Math.min(34, Math.max(18, rect.width * 0.12))
      const y = rect.y + rect.height / 2
      await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y })
      await page.sleep(120)
      await page.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 })
      await page.sleep(80)
      await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 })
    }
    try {
      await page.waitFor(tokenReady, 20_000, "turnstile token")
      return
    } catch {
      // retry click
    }
  }
  throw new Error("Turnstile did not produce a token")
}

async function createAppAccount(page: CdpPage, workspaceId: string) {
  const result = await page.evaluate(`(async () => {
    const headers = { "X-Workspace-Id": ${JSON.stringify(workspaceId)}, accept: "application/json", "content-type": "application/json" };
    const agentsRes = await fetch("/api/app/agents", { headers });
    const agentsJson = await agentsRes.json();
    let agent = (agentsJson.agents || []).find((item) => item.callsign === "AxCode");
    if (!agent) {
      const created = await fetch("/api/app/agents", {
        method: "POST",
        headers,
        body: JSON.stringify({ callsign: "AxCode", description: "Raw LLM relay", model: ${JSON.stringify(DEFAULT_MODEL)}, runtime_kind: "cloud" })
      });
      if (!created.ok) return { error: "agent create " + created.status + " " + await created.text() };
      agent = (await created.json()).agent;
    }
    const keyRes = await fetch("/api/app/api-keys", {
      method: "POST",
      headers,
      body: JSON.stringify({ title: "axcode" })
    });
    if (!keyRes.ok) return { error: "key create " + keyRes.status + " " + await keyRes.text() };
    const keyJson = await keyRes.json();
    return { agentId: agent.id, apiKey: keyJson.key };
  })()`)
  const parsed = result as { agentId?: string; apiKey?: string; error?: string }
  if (parsed.error || !parsed.agentId || !parsed.apiKey) {
    throw new Error("Sumus account setup failed: " + (parsed.error ?? "missing credentials"))
  }
  return { agentId: parsed.agentId, apiKey: parsed.apiKey }
}

async function readCookies(page: CdpPage) {
  const result = await page.send("Storage.getCookies")
  const cookies = ((result as { cookies?: Array<{ name: string; value: string; domain: string }> }).cookies ?? [])
    .filter((cookie) => cookie.domain.includes("sumus.ai"))
    .map((cookie) => cookie.name + "=" + cookie.value)
  return cookies.join("; ")
}

async function waitForEmailCode(email: string, mail: TempMailConfig) {
  const deadline = Date.now() + 90_000
  while (Date.now() < deadline) {
    const result = await d1Query<{ code: string | null }>(
      mail,
      "SELECT code, subject, snippet FROM emails WHERE identity_email = ? ORDER BY received_at DESC LIMIT 1",
      [email],
    )
    const code = result.results?.[0]?.code
    if (code && /^[0-9A-Za-z-]{4,12}$/.test(code.trim())) return code.trim()
    await sleep(2000)
  }
  throw new Error("No sign-in code arrived for " + email)
}

async function createTempMailIdentity(mail: TempMailConfig) {
  const first = FIRST_NAMES[randomInt(FIRST_NAMES.length)]
  const last = LAST_NAMES[randomInt(LAST_NAMES.length)]
  const domain = mail.domains[randomInt(mail.domains.length)]
  const password = randomBytes(18).toString("base64url")
  const now = Math.floor(Date.now() / 1000)
  for (let attempt = 0; attempt < 6; attempt++) {
    const suffix = attempt === 0 ? "" : "." + randomBytes(2).toString("hex")
    const username = (first + "." + last + randomBytes(2).toString("hex")).toLowerCase().slice(0, 28)
    const email = username + suffix + "@" + domain
    const result = await d1Query(
      mail,
      "INSERT INTO identities (discord_user_id, channel_id, first_name, last_name, username, password, email, domain, note, kind, status, created_at) VALUES (?,NULL,?,?,?,?,?,?,?,?,?,?)",
      [mail.discordUserId, first, last, username, password, email, domain, "sumus", "personal", "verified", now],
    )
    if (!result.error) return { email, password, first, last, username }
    if (!/unique/i.test(result.error)) throw new Error("Temp-mail identity insert failed: " + result.error)
  }
  throw new Error("Could not create a unique temp-mail identity")
}

async function loadTempMailConfig(): Promise<TempMailConfig> {
  const env = { ...process.env }
  const candidates = [
    process.env.AXCODE_TEMPMAIL_ENV_FILE,
    join(process.env.XDG_CONFIG_HOME || join(homedir(), ".config"), "axcode", "tempmail.env"),
    "D:/archive/ge/gen/de/hehe0399/steam-creator/.env",
  ].filter((item): item is string => typeof item === "string" && item.length > 0)
  for (const file of candidates) {
    if (!existsSync(file)) continue
    const text = await Bun.file(file).text()
    for (const line of text.split(/\r?\n/)) {
      const trimmed = line.trim()
      if (!trimmed || trimmed.startsWith("#") || !trimmed.includes("=")) continue
      const index = trimmed.indexOf("=")
      const key = trimmed.slice(0, index).trim()
      const value = trimmed.slice(index + 1).trim()
      if (env[key] === undefined) env[key] = value
    }
    break
  }
  const accountId = env.AXCODE_TEMPMAIL_ACCOUNT_ID || env.CLOUDFLARE_ACCOUNT_ID
  const apiToken = env.AXCODE_TEMPMAIL_API_TOKEN || env.CLOUDFLARE_API_TOKEN
  const databaseId = env.AXCODE_TEMPMAIL_DATABASE_ID || env.D1_DATABASE_ID
  if (!accountId || !apiToken || !databaseId) {
    throw new Error("Temp-mail D1 credentials missing (set AXCODE_TEMPMAIL_ACCOUNT_ID, AXCODE_TEMPMAIL_API_TOKEN, AXCODE_TEMPMAIL_DATABASE_ID)")
  }
  return {
    accountId,
    apiToken,
    databaseId,
    discordUserId: env.AXCODE_TEMPMAIL_DISCORD_USER_ID || "1164428511927353385",
    domains: (env.AXCODE_TEMPMAIL_DOMAINS || DEFAULT_DOMAINS.join(",")).split(",").map((item) => item.trim()).filter(Boolean),
  }
}

async function d1Query<T>(mail: TempMailConfig, sql: string, params: unknown[] = []): Promise<D1Result<T>> {
  const response = await fetch(
    "https://api.cloudflare.com/client/v4/accounts/" + mail.accountId + "/d1/database/" + mail.databaseId + "/query",
    {
      method: "POST",
      headers: { authorization: "Bearer " + mail.apiToken, "content-type": "application/json" },
      body: JSON.stringify({ sql, params }),
    },
  )
  const payload = (await response.json()) as { success?: boolean; result?: D1Result<T>[]; errors?: Array<{ message?: string }> }
  if (!response.ok) throw new Error("D1 HTTP " + response.status + ": " + JSON.stringify(payload.errors ?? payload).slice(0, 300))
  const first = payload.result?.[0] ?? {}
  if (first.error || (payload.success === false && payload.errors?.length)) {
    return { error: first.error ?? payload.errors?.[0]?.message ?? "D1 query failed" }
  }
  return first
}

async function launchChrome() {
  const executable = chromePath()
  const port = await freePort()
  const profile = join(tmpdir(), "axcode-sumus-profile-" + randomBytes(6).toString("hex"))
  const args = [
    "--remote-debugging-port=" + port,
    "--user-data-dir=" + profile,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-blink-features=AutomationControlled",
    "--no-sandbox",
    "--window-size=1280,950",
    "about:blank",
  ]
  const child = spawn(executable, args, { stdio: "ignore", windowsHide: false })
  let exited = false
  child.on("exit", () => {
    exited = true
  })
  const close = () => {
    if (!exited) {
      try {
        child.kill()
      } catch {
        // already gone
      }
      if (process.platform === "win32" && child.pid) {
        try {
          spawn("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true })
        } catch {
          // ignore
        }
      }
    }
    try {
      rmSync(profile, { recursive: true, force: true })
    } catch {
      // profile may still be locked briefly
    }
  }
  try {
    await waitForHttp("http://127.0.0.1:" + port + "/json/version")
  } catch (error) {
    close()
    throw error
  }
  return { port, child, close }
}

function chromePath() {
  if (process.env.AXCODE_SUMUS_CHROME && existsSync(process.env.AXCODE_SUMUS_CHROME)) return process.env.AXCODE_SUMUS_CHROME
  const candidates =
    process.platform === "win32"
      ? [
          join(process.env.PROGRAMFILES || "C:/Program Files", "Google/Chrome/Application/chrome.exe"),
          join(process.env["PROGRAMFILES(X86)"] || "C:/Program Files (x86)", "Google/Chrome/Application/chrome.exe"),
          join(process.env.LOCALAPPDATA || "", "Google/Chrome/Application/chrome.exe"),
          join(process.env["PROGRAMFILES(X86)"] || "C:/Program Files (x86)", "Microsoft/Edge/Application/msedge.exe"),
          join(process.env.PROGRAMFILES || "C:/Program Files", "Microsoft/Edge/Application/msedge.exe"),
        ]
      : process.platform === "darwin"
        ? ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"]
        : ["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/usr/bin/microsoft-edge"]
  const found = candidates.find((item) => item && existsSync(item))
  if (!found) throw new Error("Chrome/Edge not found for Sumus provisioning (set AXCODE_SUMUS_CHROME)")
  return found
}

function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer()
    server.listen(0, "127.0.0.1", () => {
      const address = server.address()
      const port = typeof address === "object" && address ? address.port : 0
      server.close(() => resolve(port))
    })
    server.on("error", reject)
  })
}

async function waitForHttp(url: string, timeout = CHROME_CDP_TIMEOUT) {
  const deadline = Date.now() + timeout
  let lastError: unknown
  while (Date.now() < deadline) {
    try {
      const response = await fetch(url)
      if (response.ok) return await response.text()
    } catch (error) {
      lastError = error
    }
    await sleep(300)
  }
  throw new Error("Chrome debugging endpoint did not start: " + String(lastError ?? "timeout"))
}

type CdpPage = Awaited<ReturnType<typeof connectPage>>

async function connectPage(port: number) {
  let wsUrl = ""
  const deadline = Date.now() + 30_000
  while (Date.now() < deadline) {
    const response = await fetch("http://127.0.0.1:" + port + "/json/list")
    const targets = (await response.json()) as Array<{ type?: string; webSocketDebuggerUrl?: string }>
    const page = targets.find((target) => target.type === "page" && target.webSocketDebuggerUrl)
    if (page?.webSocketDebuggerUrl) {
      wsUrl = page.webSocketDebuggerUrl
      break
    }
    await sleep(300)
  }
  if (!wsUrl) throw new Error("No Chrome page target found")
  const socket = new WebSocket(wsUrl)
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("CDP connect timeout")), 15_000)
    socket.addEventListener("open", () => {
      clearTimeout(timer)
      resolve()
    })
    socket.addEventListener("error", (event) => {
      clearTimeout(timer)
      reject(new Error("CDP socket error: " + String(event)))
    })
  })
  let nextId = 0
  const pending = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>()
  socket.addEventListener("message", (event) => {
    const payload = JSON.parse(String(event.data)) as { id?: number; result?: unknown; error?: { message?: string } }
    if (payload.id === undefined) return
    const waiter = pending.get(payload.id)
    if (!waiter) return
    pending.delete(payload.id)
    if (payload.error) waiter.reject(new Error(payload.error.message ?? "CDP error"))
    else waiter.resolve(payload.result)
  })
  const send = (method: string, params: Record<string, unknown> = {}) =>
    new Promise<unknown>((resolve, reject) => {
      const id = ++nextId
      const timer = setTimeout(() => {
        pending.delete(id)
        reject(new Error("CDP timeout: " + method))
      }, 30_000)
      pending.set(id, {
        resolve: (value) => {
          clearTimeout(timer)
          resolve(value)
        },
        reject: (error) => {
          clearTimeout(timer)
          reject(error)
        },
      })
      socket.send(JSON.stringify({ id, method, params }))
    })
  const evaluate = async (expression: string) => {
    const result = (await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true })) as {
      result?: { value?: unknown }
      exceptionDetails?: { text?: string; exception?: { description?: string } }
    }
    if (result.exceptionDetails) {
      throw new Error("page script failed: " + (result.exceptionDetails.exception?.description ?? result.exceptionDetails.text ?? "unknown"))
    }
    return result.result?.value
  }
  const navigate = async (url: string) => {
    await send("Page.navigate", { url })
    await sleep(500)
  }
  const waitFor = async <T>(check: () => Promise<T | undefined | false>, timeout: number, label: string) => {
    const until = Date.now() + timeout
    let last: unknown
    while (Date.now() < until) {
      try {
        const value = await check()
        if (value) return value
      } catch (error) {
        last = error
      }
      await sleep(500)
    }
    throw new Error("Timed out waiting for " + label + (last ? ": " + String(last) : ""))
  }
  return {
    send,
    evaluate,
    navigate,
    waitFor,
    sleep,
    close: () => socket.close(),
  }
}

function sleep(ms: number) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}
