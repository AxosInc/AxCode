import { mkdirSync, rmSync, writeFileSync } from "node:fs"
import path from "node:path"
import { launchElectron, connectPage, stopElectron } from "./electron.mjs"
import { waitForService, createApi, seedGoldens } from "./fixtures.mjs"

const ROOT = path.resolve(import.meta.dir, "../..")
const DEFAULT_OUT = path.join(ROOT, "tools/parity/goldens/electron-v1")
const DEFAULT_VIEWPORT = { width: 1440, height: 900 }
export const ELECTRON_SCREENS = [
  "new-session",
  "settings-general",
  "plan-card",
  "context-limit-menu",
  "context-panel",
  "subagent-pane",
  "compaction-divider",
  "session",
]

async function waitForApp(page) {
  for (let attempt = 0; attempt < 5; attempt++) {
    try {
      await page.waitForSelector('[aria-label="Open settings"]', { timeout: 12000 })
      await page.waitForTimeout(1200)
      return
    } catch {
      await page.reload().catch(() => {})
      await page.waitForTimeout(800)
    }
  }
  throw new Error("app did not become ready after reload retries")
}

async function ensureComposer(page) {
  if (await page.locator('[data-action="composer-submit"]').count()) return
  const button = page.getByRole("button", { name: "New session", exact: true })
  if (await button.count()) {
    await button.first().click()
    await page.waitForSelector('[data-action="composer-submit"]', { timeout: 15000 })
    await page.waitForTimeout(900)
  }
}

async function disablePets(page) {
  await page.getByRole("button", { name: "Open settings", exact: true }).click()
  await page.getByRole("tab", { name: "Pets", exact: true }).click()
  await page.waitForTimeout(500)
  const root = page.locator('[data-action="settings-pets-enabled"]').first()
  const input = root.locator('[role="switch"], input').first()
  const checked = await input.getAttribute("aria-checked")
  if (checked !== "false") await root.locator('[data-slot="switch-control"]').first().click()
  await page.waitForTimeout(400)
  await page.getByRole("button", { name: "Back to app", exact: true }).click()
  await page.waitForTimeout(600)
}

async function openSession(page, title) {
  await page.getByRole("button", { name: "Home", exact: true }).click()
  await page.waitForTimeout(800)
  const target = page.getByText(title, { exact: true }).first()
  await target.waitFor({ state: "visible", timeout: 15000 })
  await target.click()
  await page.waitForTimeout(1500)
}

export async function captureElectron(options = {}) {
  const outDir = options.outDir ?? DEFAULT_OUT
  const viewport = options.viewport ?? DEFAULT_VIEWPORT
  const wanted = new Set(options.screens ?? ELECTRON_SCREENS)
  const port = Number(options.port || process.env.AXCODE_PARITY_PORT || 9222)
  const keep = options.keep ?? process.env.AXCODE_PARITY_KEEP === "1"
  mkdirSync(outDir, { recursive: true })

  const manifest = {
    name: options.manifestName ?? "electron-v1",
    app: "AxCode unpackaged Electron (packages/desktop) on isolated dev profile",
    viewport,
    locale: "en-US",
    capturedAt: new Date().toISOString(),
    screens: [],
  }

  const shot = async (page, name) => {
    if (!wanted.has(name)) return
    const file = path.join(outDir, name + ".png")
    await page.screenshot({ path: file, animations: "disabled" })
    manifest.screens.push({
      name,
      file,
      width: viewport.width,
      height: viewport.height,
    })
    console.log("captured electron", name)
  }

  const root = options.root ?? path.join(process.env.AXCODE_PARITY_TMP || "C:/Users/Matti/AppData/Local/Temp/axcode", "goldens-" + Date.now())
  const proc = await launchElectron({ root, port, lang: "en-US", logDir: options.logDir })
  let browser
  try {
    const connected = await connectPage(proc, { viewport })
    browser = connected.browser
    const page = connected.page
    const service = await waitForService(proc.root)
    await page.reload().catch(() => {})
    await waitForApp(page)
    await disablePets(page)
    await ensureComposer(page)
    await shot(page, "new-session")

    const api = createApi(service)
    const seeded = await seedGoldens(api, proc.root)
    manifest.model = seeded.model
    manifest.sessions = seeded.sessions

    await page.reload()
    await waitForApp(page)

    await page.getByRole("button", { name: "Open settings", exact: true }).click()
    await page.getByRole("tab", { name: "General", exact: true }).click()
    await page.waitForTimeout(1000)
    await shot(page, "settings-general")
    await page.locator('[data-action="settings-subagent-sidebar"]').click()
    await page.getByRole("option", { name: "Side pane", exact: true }).click()
    await page.waitForTimeout(500)
    await page.getByRole("button", { name: "Back to app", exact: true }).click()
    await page.waitForTimeout(800)

    await openSession(page, "Dark mode toggle for settings")
    await shot(page, "plan-card")

    const contextButton = page.locator('[aria-label="Toggle session context"]').first()
    await contextButton.click({ button: "right" })
    await page.waitForSelector('[role="menu"]', { timeout: 8000 })
    await page.waitForTimeout(400)
    await shot(page, "context-limit-menu")
    await page.keyboard.press("Escape")
    await page.waitForTimeout(300)

    await contextButton.click()
    await page.waitForSelector("text=Context Limit", { timeout: 8000 })
    await page.waitForTimeout(600)
    await shot(page, "context-panel")
    await contextButton.click()
    await page.waitForTimeout(800)
    await shot(page, "subagent-pane")

    await openSession(page, "Long session compaction")
    await shot(page, "compaction-divider")
    await shot(page, "session")

    writeFileSync(path.join(outDir, "manifest.json"), JSON.stringify(manifest, null, 2))
    return manifest
  } finally {
    try { await browser?.close() } catch {}
    await stopElectron(proc)
    if (!keep) { try { rmSync(proc.root, { recursive: true, force: true }) } catch {} }
  }
}

if (import.meta.main) {
  captureElectron({ outDir: DEFAULT_OUT })
    .then((manifest) => console.log("manifest written", manifest.screens.length, "screens"))
    .catch((error) => { console.error(error); process.exitCode = 1 })
}
