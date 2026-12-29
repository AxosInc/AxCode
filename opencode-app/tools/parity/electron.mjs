import { spawn, spawnSync } from "node:child_process"
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { chromium } from "../../node_modules/.bun/node_modules/playwright-core/index.mjs"

const ROOT = path.resolve(import.meta.dir, "../..")
const DESKTOP_DIR = path.join(ROOT, "packages/desktop")
const ELECTRON_EXE = path.join(DESKTOP_DIR, "node_modules/electron/dist/electron.exe")

export function newTempRoot(prefix = "axcode-parity-") {
  return mkdtempSync(path.join(process.env.AXCODE_PARITY_TMP || tmpdir(), prefix))
}

export async function launchElectron(options = {}) {
  const root = options.root ?? newTempRoot()
  const port = options.port ?? 9222
  mkdirSync(root, { recursive: true })
  const logDir = options.logDir ?? path.join(root, "..", path.basename(root) + "-logs")
  mkdirSync(logDir, { recursive: true })
  const outLog = path.join(logDir, "electron-out.log")
  const errLog = path.join(logDir, "electron-err.log")
  const out = spawn(ELECTRON_EXE, [DESKTOP_DIR, "--lang=" + (options.lang ?? "en-US")], {
    env: {
      ...process.env,
      AXCODE_DEV_PROFILE: "1",
      AXCODE_DEV_PROFILE_DIR: root,
      OPENCODE_DESKTOP_REMOTE_DEBUGGING_PORT: String(port),
      OPENCODE_CHANNEL: "local",
    },
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: false,
  })
  out.stdout.on("data", (d) => writeFileSync(outLog, d, { flag: "a" }))
  out.stderr.on("data", (d) => writeFileSync(errLog, d, { flag: "a" }))
  const proc = { child: out, pid: out.pid, root, port, outLog, errLog }
  await waitForCdp(port, options.timeoutMs ?? 60000, proc)
  return proc
}

async function waitForCdp(port, timeoutMs, proc) {
  const started = Date.now()
  while (Date.now() - started < timeoutMs) {
    if (proc.child.exitCode !== null) throw new Error("electron exited early: " + proc.child.exitCode)
    try {
      const r = await fetch("http://127.0.0.1:" + port + "/json/list")
      if (r.ok) {
        const list = await r.json()
        if (list.some((t) => t.type === "page" && t.url.startsWith("oc://"))) return
      }
    } catch {}
    await new Promise((r) => setTimeout(r, 500))
  }
  throw new Error("timed out waiting for Electron CDP on " + port)
}

export async function connectPage(proc, options = {}) {
  const browser = await chromium.connectOverCDP("http://127.0.0.1:" + proc.port, { noDefaults: true, timeout: 60000 })
  const ctx = browser.contexts()[0]
  const page = ctx.pages().find((p) => p.url().startsWith("oc://")) ?? ctx.pages()[0]
  if (!page) throw new Error("no Electron page found")
  if (options.viewport !== false) await page.setViewportSize(options.viewport ?? { width: 1440, height: 900 })
  return { browser, page }
}

export async function stopElectron(proc) {
  if (!proc?.pid) return
  try { spawnSync("taskkill", ["/PID", String(proc.pid), "/T", "/F"], { stdio: "ignore" }) } catch {}
  await new Promise((r) => setTimeout(r, 1500))
}

export function cleanupRoot(proc) {
  if (!proc?.root) return
  try { rmSync(proc.root, { recursive: true, force: true }) } catch {}
}