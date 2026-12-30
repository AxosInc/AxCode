import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { launchElectron, connectPage, stopElectron, newTempRoot } from "../../parity/electron.mjs";
import { runContract } from "../../parity/contract.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const exe = path.join(here, "dist", "axcode-sidecar.exe");
if (!existsSync(exe)) {
  console.error("missing binary: " + exe);
  process.exit(1);
}

const root = newTempRoot("axcode-blood-electron-");
const outDir = path.join(here, "electron-contract");
mkdirSync(outDir, { recursive: true });
const port = 15000 + Math.floor(Math.random() * 500);
const password = "blood-" + Date.now().toString(36);
const stateDir = path.join(root, "state", "axcode");
const dataDir = path.join(root, "blood-data");

const sidecar = spawn(exe, [], {
  env: {
    ...process.env,
    AXCODE_DATA_DIR: dataDir,
    AXCODE_STATE_DIR: stateDir,
    AXCODE_PORT: String(port),
    AXCODE_PASSWORD: password,
  },
  stdio: ["ignore", "pipe", "pipe"],
});
let sideErr = "";
sidecar.stderr.on("data", (d) => { sideErr += d.toString(); });
const sideUrl = "http://127.0.0.1:" + port;
const auth = "Basic " + Buffer.from("opencode:" + password).toString("base64");
const report = { root, sidecarPid: sidecar.pid, sidecarUrl: sideUrl, checks: {}, notes: [] };
let sidecarExit = null;
sidecar.on("exit", (code, signal) => { sidecarExit = { code, signal }; });
sidecar.stdout.on("data", (d) => { sideErr += "[out] " + d.toString(); });

async function waitBlood() {
  const file = path.join(stateDir, "service-prod.json");
  for (let i = 0; i < 100; i++) {
    if (existsSync(file)) {
      try {
        const res = await fetch(sideUrl + "/api/info", { headers: { Authorization: auth } });
        if (res.ok) return JSON.parse(readFileSync(file, "utf8"));
      } catch {}
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error("blood sidecar did not start: " + sideErr);
}

async function seedProfile() {
  // The Connection dialog autostarts on a fresh profile and switches mode, which restarts the
  // service and would replace the Blood registration with the bundled TS CLI. Mark setup done first.
  const seedPort = Number(process.env.AXCODE_CONFORMANCE_CDP || 9333) + 30;
  const seed = await launchElectron({ root, port: seedPort, lang: "en-US" });
  try {
    const connected = await connectPage(seed, { viewport: false });
    const value = await connected.page.evaluate(() => {
      localStorage.setItem("opencode.infinite.setup", "1");
      return localStorage.getItem("opencode.infinite.setup");
    });
    // Chromium flushes Local Storage LevelDB every few seconds; closing before the write lands loses it.
    const lsDir = path.join(root, "desktop", "session", "Local Storage", "leveldb");
    for (let i = 0; i < 60; i++) {
      try {
        const files = await import("node:fs").then((fs) => fs.readdirSync(lsDir).filter((f) => f.endsWith(".log")));
        if (files.some((f) => readFileSync(path.join(lsDir, f)).includes("opencode.infinite.setup"))) break;
      } catch {}
      await new Promise((r) => setTimeout(r, 250));
    }
    await connected.browser.close().catch(() => {});
    report.checks.profileSeeded = value === "1";
  } finally {
    await stopElectron(seed);
    await new Promise((r) => setTimeout(r, 800));
  }
}

const demo = async () => {
  let electron;
  try {
    await seedProfile();
    const service = await waitBlood();
    report.serviceFileBefore = service;

    // 1. Contract against Blood standalone
    const standalone = await runContract(service, { outDir: path.join(outDir, "standalone") });
    report.standalone = { checks: standalone.capture.captures.length, failed: standalone.failed.map((f) => f.name) };

    let watching = true;
    const watcher = (async () => {
      while (watching) {
        const t = Date.now();
        const st = await fetch(sideUrl + "/api/info", { headers: { Authorization: auth }, signal: AbortSignal.timeout(700) }).then(r => r.status).catch(e => "ERR:" + e.message);
        report.watch = report.watch || [];
        report.watch.push({ t: Date.now() - t, st, exitAt: sidecarExit });
        await new Promise(r => setTimeout(r, 200));
      }
    })();
    // 2. Launch Electron on the same isolated root; it must adopt the Blood registration
    electron = await launchElectron({ root, port: Number(process.env.AXCODE_CONFORMANCE_CDP || 9333), lang: "en-US" });
    const connected = await connectPage(electron, { viewport: { width: 1440, height: 900 } });
    const page = connected.page;
    const failedRequests = [];
    const consoleErrors = [];
    page.on("response", (res) => {
      if (res.status() >= 400) failedRequests.push(res.request().method() + " " + res.url() + " -> " + res.status());
    });
    page.on("console", (msg) => { if (msg.type() === "error") consoleErrors.push(msg.text()); });
    page.on("requestfailed", (req) => failedRequests.push(req.method() + " " + req.url() + " -> " + (req.failure()?.errorText || "failed")));

    await page.waitForTimeout(4000);
    report.checks.electronLaunched = true;
    watching = false;

    const serviceAfter = JSON.parse(readFileSync(path.join(stateDir, "service-prod.json"), "utf8"));
    report.serviceFileAfter = serviceAfter;
    report.sidecarExit = sidecarExit;
    report.sidecarLog = sideErr.slice(0, 4000);
    const pidAlive = (() => { try { process.kill(sidecar.pid, 0); return true; } catch { return false; } })();
    report.checks.adoptedBlood = serviceAfter.pid === sidecar.pid && pidAlive;
    if (serviceAfter.pid !== sidecar.pid) report.notes.push("Electron replaced the Blood registration with pid " + serviceAfter.pid);
    report.sidecarExitAfter = sidecarExit;
    report.sidecarLogAfter = sideErr.slice(0, 4000);
    const otherFiles = [];
    for (const name of ["service.json", "service-local.json", "service-dev.json"]) {
      if (existsSync(path.join(stateDir, name))) otherFiles.push(name);
    }
    report.serviceFiles = otherFiles;

    // 3. Contract again while Electron is connected to Blood
    if (report.checks.adoptedBlood) {
      const live = await runContract(serviceAfter, { outDir: path.join(outDir, "with-electron") });
      report.withElectron = { checks: live.capture.captures.length, failed: live.failed.map((f) => f.name) };
    }

    // 4. UI probe: can the renderer load, and can it run a turn against Blood?
    const ready = await page.waitForSelector('[aria-label="Open settings"]', { timeout: 15000 }).then(() => true).catch(() => false);
    report.checks.rendererReady = ready;
    report.rendererBodyText = (await page.evaluate(() => document.body.innerText)).slice(0, 1200);

    if (ready) {
      const newBtn = page.getByRole("button", { name: "New session", exact: true });
      if (await newBtn.count()) { await newBtn.first().click().catch(() => {}); await page.waitForTimeout(800); }
      const composer = page.locator("textarea, [contenteditable='true']").first();
      const hasComposer = (await composer.count()) > 0;
      report.checks.composerVisible = hasComposer;
      if (hasComposer) {
        await composer.click().catch(() => {});
        await composer.fill("Reply with exactly: contract-ok").catch(async () => {
          await page.keyboard.type("Reply with exactly: contract-ok", { delay: 15 });
        });
        const submit = page.locator('[data-action="composer-submit"]').first();
        if (await submit.count()) await submit.click().catch(() => {});
        else await page.keyboard.press("Enter");
        const sawReply = await page.waitForFunction(() => document.body.innerText.includes("contract-ok"), null, { timeout: 12000 }).then(() => true).catch(() => false);
        report.checks.uiTurnReply = sawReply;
      }
      await page.screenshot({ path: path.join(outDir, "electron-blood.png") }).catch(() => {});
    }

    report.failedRequests = [...new Set(failedRequests)].slice(0, 60);
    report.consoleErrors = [...new Set(consoleErrors)].slice(0, 30);

    // 5. API-level real turn against Blood (works even if UI can't drive it)
    const session = await fetch(sideUrl + "/api/session", {
      method: "POST",
      headers: { Authorization: auth, "Content-Type": "application/json" },
      body: JSON.stringify({ title: "Blood conformance turn", location: { directory: root } }),
    }).then((r) => r.json());
    const sid = session?.data?.id;
    report.apiTurn = { session: sid };
    if (sid) {
      const created = await fetch(sideUrl + "/api/session/" + sid, {
        method: "POST",
        headers: { Authorization: auth, "Content-Type": "application/json" },
        body: JSON.stringify({}),
      }).catch(() => null);
      const prompt = await fetch(sideUrl + "/api/session/" + sid + "/prompt", {
        method: "POST",
        headers: { Authorization: auth, "Content-Type": "application/json" },
        body: JSON.stringify({ text: "Reply with exactly: contract-ok" }),
      }).then((r) => r.json());
      report.apiTurn.prompt = prompt?.data?.type;
      const messages = await fetch(sideUrl + "/api/session/" + sid + "/message", { headers: { Authorization: auth } }).then((r) => r.json());
      const msgs = messages?.data ?? [];
      report.apiTurn.messageTypes = msgs.map((m) => m.type);
      report.apiTurn.assistantText = msgs.filter((m) => m.type === "assistant").map((m) => JSON.stringify(m.content)).join(" | ");
      report.checks.apiTurnReply = report.apiTurn.assistantText.includes("contract-ok");
      const compact = await fetch(sideUrl + "/api/session/" + sid + "/compact", {
        method: "POST",
        headers: { Authorization: auth, "Content-Type": "application/json" },
        body: JSON.stringify({}),
      }).then((r) => r.json());
      report.apiTurn.compact = compact?.data?.type;
      const after = await fetch(sideUrl + "/api/session/" + sid + "/message", { headers: { Authorization: auth } }).then((r) => r.json());
      report.apiTurn.afterCompactTypes = (after?.data ?? []).map((m) => m.type);
    }
  } catch (error) {
    report.error = String(error?.stack || error);
  } finally {
    try { if (electron) await stopElectron(electron); } catch {}
    try { sidecar.kill(); } catch {}
    await new Promise((r) => setTimeout(r, 500));
    writeFileSync(path.join(outDir, "report.json"), JSON.stringify(report, null, 2));
    console.log(JSON.stringify(report, null, 2));
    if (!process.env.AXCODE_KEEP_ROOT) { try { rmSync(root, { recursive: true, force: true }); } catch {} }
    process.exitCode = report.error ? 1 : 0;
  }
};
demo();
