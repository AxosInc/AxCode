import { spawn } from "node:child_process"
import { randomBytes, randomInt } from "node:crypto"
import { existsSync, rmSync } from "node:fs"
import { homedir, tmpdir } from "node:os"
import { join } from "node:path"
import { createServer } from "node:net"
import type { ProvisionedAccount } from "./pool.js"

const VIKTOR_ORIGIN = "https://app.viktor.com"
const VIKTOR_API = "https://api.viktor.com"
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

export async function provisionViktorAccount(): Promise<ProvisionedAccount> {
  const mail = await loadTempMailConfig()
  const identity = await createTempMailIdentity(mail)
  const chrome = await launchChrome()
  try {
    const page = await connectPage(chrome.port)
    await page.send("Page.enable")
    await page.send("Runtime.enable")
    await page.send("Emulation.setLocaleOverride", { locale: "en-US" }).catch(() => {})
    const token = await signupAndLogin(page, identity.email, mail)
    const userId = await resolveUserId(token)
    return { email: identity.email, token, userId }
  } finally {
    chrome.close()
  }
}

async function signupAndLogin(page: CdpPage, email: string, mail: TempMailConfig) {
  await page.navigate(VIKTOR_ORIGIN + "/signin?redirect_url=%2F")
  await page.sleep(2500)
  await acceptCookies(page)
  await page.evaluate(`(() => {
    const link = [...document.querySelectorAll("a, button, [role=button]")].find((item) => (item.textContent || "").trim() === "Sign up");
    if (!link) return false;
    link.click();
    return true;
  })()`)
  await page.sleep(2000)
  // The signup flow starts with a multi-slide carousel before the email form appears.
  for (let step = 0; step < 40; step++) {
    await acceptCookies(page)
    const hasEmail = await page.evaluate('document.querySelectorAll("input[type=email]").length > 0')
    if (hasEmail) break
    const clicked = await page.evaluate(`(() => {
      const buttons = [...document.querySelectorAll("button, a, [role=button]")];
      const button = buttons.find((item) => (item.textContent || "").trim() && item.offsetParent !== null && /^(Continue|Weiter|Next|Get started|Start free|Sign up|Continue with email|Send code|Verify|Submit|Accept all|Accept All|Alle akzeptieren)$/i.test((item.textContent || "").trim()));
      if (!button) return false;
      button.click();
      return true;
    })()`)
    if (!clicked) break
    await page.sleep(1200)
  }
  await page.waitFor(async () => {
    const found = await page.evaluate('Boolean(document.querySelector("input[type=email]"))')
    return found === true
  }, 30_000, "Viktor email input")
  await page.evaluate(`(() => {
    const input = document.querySelector("input[type=email]") || document.querySelector("input");
    if (!input) return false;
    input.focus();
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    setter.call(input, ${JSON.stringify(email)});
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
    return input.value === ${JSON.stringify(email)};
  })()`)
  await page.sleep(900)
  await page.evaluate(`(() => {
    const buttons = [...document.querySelectorAll("button[type=submit], button")];
    const button = buttons.find((item) => /^(Continue|Weiter|Sign up|Send code|Continue with email|Anmelden)$/i.test((item.textContent || "").trim()) && item.offsetParent !== null);
    if (!button) return false;
    button.click();
    return true;
  })()`)
  const code = await waitForEmailCode(email, mail)
  await page.waitFor(async () => {
    const count = await page.evaluate('document.querySelectorAll("input").length')
    return typeof count === "number" && count > 0
  }, 30_000, "Viktor code input")
  // Real key events on the focused OTP field so React controls advance between boxes.
  await page.evaluate(`(() => {
    const input = [...document.querySelectorAll("input")].find((item) => item.type === "text" || item.type === "tel" || item.type === "number" || !item.type);
    if (!input) return false;
    input.focus();
    input.click();
    return true;
  })()`)
  await page.sleep(250)
  for (const ch of code) {
    await page.send("Input.dispatchKeyEvent", { type: "keyDown", key: ch, text: ch, unmodifiedText: ch })
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", key: ch })
    await page.sleep(110)
  }
  await page.sleep(900)
  await page.evaluate(`(() => {
    const buttons = [...document.querySelectorAll("button[type=submit], button")];
    const button = buttons.find((item) => /^(Verify|Continue|Weiter|Sign in|Submit|Bestätigen)$/i.test((item.textContent || "").trim()) && item.offsetParent !== null);
    if (button) button.click();
    return Boolean(button);
  })()`)
  const deadline = Date.now() + 60_000
  while (Date.now() < deadline) {
    const token = await readAuthToken(page)
    if (token) return token
    await page.sleep(1000)
  }
  throw new Error("Viktor signup did not produce a session token")
}

async function acceptCookies(page: CdpPage) {
  await page.evaluate(`(() => {
    const buttons = [...document.querySelectorAll("button, a, [role=button]")];
    const button = buttons.find((item) => {
      const text = (item.textContent || "").trim();
      return text && item.offsetParent !== null && /^(Accept all|Accept All|Accept all cookies|Allow all|Alle akzeptieren|Alle Cookies akzeptieren|Zustimmen)$/i.test(text);
    });
    if (!button) return false;
    button.click();
    return true;
  })()`).catch(() => {})
}

async function readAuthToken(page: CdpPage) {
  let result: unknown
  try {
    result = await page.send("Network.getAllCookies")
  } catch {
    result = await page.send("Storage.getCookies")
  }
  const cookies = (result as { cookies?: Array<{ name: string; value: string; domain: string }> }).cookies ?? []
  const cookie = cookies.find(
    (item) => item.domain.includes("viktor.com") && item.name.startsWith("token_") && item.value.length > 20,
  )
  return cookie?.value
}

async function resolveUserId(token: string) {
  const response = await fetch(VIKTOR_API + "/api/coworker/workspace-info", {
    headers: { authorization: "Bearer " + token, accept: "application/json", origin: VIKTOR_ORIGIN, referer: VIKTOR_ORIGIN + "/" },
  })
  if (response.ok) {
    const payload = (await response.json()) as { user_id?: string }
    if (payload.user_id) return payload.user_id
  }
  const parts = token.split(".")
  if (parts.length >= 2) {
    const raw = Buffer.from(parts[1]!.replace(/-/g, "+").replace(/_/g, "/"), "base64").toString("utf8")
    const payload = JSON.parse(raw) as { user_id?: string; sub?: string }
    if (payload.user_id || payload.sub) return payload.user_id ?? payload.sub!
  }
  throw new Error("Could not resolve Viktor user id from session token")
}

async function waitForEmailCode(email: string, mail: TempMailConfig) {
  const deadline = Date.now() + 90_000
  while (Date.now() < deadline) {
    const result = await d1Query<{ code: string | null; subject: string | null; snippet: string | null }>(
      mail,
      "SELECT code, subject, snippet FROM emails WHERE identity_email = ? ORDER BY received_at DESC LIMIT 1",
      [email],
    )
    const row = result.results?.[0]
    const direct = row?.code?.trim()
    if (direct && /^[0-9A-Za-z]{4,12}$/.test(direct)) return direct
    const text = (row?.subject ?? "") + " " + (row?.snippet ?? "")
    const match = /\b([A-Z0-9]{6})\b/.exec(text)
    if (match?.[1]) return match[1]
    await sleep(1500)
  }
  throw new Error("No Viktor sign-in code arrived for " + email)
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
      [mail.discordUserId, first, last, username, password, email, domain, "viktor", "personal", "verified", now],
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
  const profile = join(tmpdir(), "axcode-viktor-profile-" + randomBytes(6).toString("hex"))
  const args = [
    "--remote-debugging-port=" + port,
    "--user-data-dir=" + profile,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-blink-features=AutomationControlled",
    "--no-sandbox",
    "--lang=en-US",
    "--accept-lang=en-US",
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
  if (process.env.AXCODE_VIKTOR_CHROME && existsSync(process.env.AXCODE_VIKTOR_CHROME)) return process.env.AXCODE_VIKTOR_CHROME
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
  if (!found) throw new Error("Chrome/Edge not found for Viktor provisioning (set AXCODE_VIKTOR_CHROME)")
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
