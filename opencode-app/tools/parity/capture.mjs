import { mkdirSync, rmSync, writeFileSync } from "node:fs"
import path from "node:path"
import { launchElectron, connectPage, stopElectron } from "./electron.mjs"
import { waitForService, createApi, seedGoldens } from "./fixtures.mjs"

const ROOT = path.resolve(import.meta.dir, "../..")
const OUT = path.join(ROOT, "tools/parity/goldens/electron-v1")
const VIEWPORT = { width: 1440, height: 900 }
const port = Number(process.env.AXCODE_PARITY_PORT || 9222)
const keep = process.env.AXCODE_PARITY_KEEP === "1"

async function shot(page, name, manifest) {
  const file = path.join(OUT, name + ".png")
  await page.screenshot({ path: file, animations: "disabled" })
  manifest.screens.push({ name, file: path.relative(ROOT, file).replaceAll("\\", "/"), width: VIEWPORT.width, height: VIEWPORT.height })
  console.log("captured", name)
}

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

async function openSession(page, title) {
  await page.getByRole("button", { name: "Home", exact: true }).click()
  await page.waitForTimeout(800)
  const target = page.getByText(title, { exact: true }).first()
  await target.waitFor({ state: "visible", timeout: 15000 })
  await target.click()
  await page.waitForTimeout(1500)
}

async function main() {
  mkdirSync(OUT, { recursive: true })
  const manifest = {
    name: "electron-v1",
    app: "AxCode unpackaged Electron (packages/desktop) on isolated dev profile",
    viewport: VIEWPORT,
    locale: "en-US",
    capturedAt: new Date().toISOString(),
    screens: [],
  }
  const proc = await launchElectron({ root: path.join(process.env.AXCODE_PARITY_TMP || "C:/Users/Matti/AppData/Local/Temp/axcode", "goldens-" + Date.now()), port, lang: "en-US" })
  let browser
  try {
    const connected = await connectPage(proc, { viewport: VIEWPORT })
    browser = connected.browser
    const page = connected.page
    const service = await waitForService(proc.root)
    await page.reload().catch(() => {})
    await waitForApp(page)
    await ensureComposer(page)
    await shot(page, "new-session", manifest)

    const api = createApi(service)
    const seeded = await seedGoldens(api, proc.root)
    manifest.model = seeded.model
    manifest.sessions = seeded.sessions

    await page.reload()
    await waitForApp(page)

    await page.getByRole("button", { name: "Open settings", exact: true }).click()
    await page.getByRole("tab", { name: "General", exact: true }).click()
    await page.waitForTimeout(1000)
    await shot(page, "settings-general", manifest)
    await page.locator('[data-action="settings-subagent-sidebar"]').click()
    await page.getByRole("option", { name: "Side pane", exact: true }).click()
    await page.waitForTimeout(500)
    await page.getByRole("button", { name: "Back to app", exact: true }).click()
    await page.waitForTimeout(800)

    await openSession(page, "Dark mode toggle for settings")
    await shot(page, "plan-card", manifest)

    const contextButton = page.locator('[aria-label="Toggle session context"]').first()
    await contextButton.click({ button: "right" })
    await page.waitForSelector('[role="menu"]', { timeout: 8000 })
    await page.waitForTimeout(400)
    await shot(page, "context-limit-menu", manifest)
    await page.keyboard.press("Escape")
    await page.waitForTimeout(300)

    await contextButton.click()
    await page.waitForSelector("text=Context Limit", { timeout: 8000 })
    await page.waitForTimeout(600)
    await shot(page, "context-panel", manifest)
    await contextButton.click()
    await page.waitForTimeout(800)
    await shot(page, "subagent-pane", manifest)

    await openSession(page, "Long session compaction")
    await shot(page, "compaction-divider", manifest)

    await shot(page, "session", manifest)

    writeFileSync(path.join(OUT, "manifest.json"), JSON.stringify(manifest, null, 2))
    console.log("manifest written", manifest.screens.length, "screens")
  } finally {
    try { await browser?.close() } catch {}
    await stopElectron(proc)
    if (!keep) { try { rmSync(proc.root, { recursive: true, force: true }) } catch {} }
  }
}

main().catch((error) => { console.error(error); process.exitCode = 1 })