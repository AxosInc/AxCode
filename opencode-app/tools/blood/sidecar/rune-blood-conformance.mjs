import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";

const HERE = import.meta.dir;
const APP_ROOT = path.resolve(HERE, "../../..");
const BLOOD_EXE = process.env.AXCODE_BLOOD_BIN || path.join(HERE, "dist/axcode-sidecar.exe");
const RUNE_CANDIDATES = [
  process.env.AXCODE_RUNE_BIN,
  process.env.CARGO_TARGET_DIR && path.join(process.env.CARGO_TARGET_DIR, "dev-fast/opencode-desktop.exe"),
  "C:/Temp/oc-rs-t/dev-fast/opencode-desktop.exe",
  path.join(APP_ROOT, "rune/target/dev-fast/opencode-desktop.exe"),
].filter(Boolean);
const RUNE_EXE = RUNE_CANDIDATES.find((p) => existsSync(p));
if (!existsSync(BLOOD_EXE)) throw new Error("Blood sidecar binary missing: " + BLOOD_EXE);
if (!RUNE_EXE) throw new Error("Rune binary missing. Tried: " + RUNE_CANDIDATES.join(", "));

const root = path.join(os.tmpdir(), "axcode-rune-blood-" + Date.now());
for (const d of ["home", "appdata", "localappdata", "xdg-data", "xdg-config", "xdg-cache", "xdg-state", "blood", "blood-state", "rune-root"]) {
  mkdirSync(path.join(root, d), { recursive: true });
}
const port = 15500 + Math.floor(Math.random() * 400);
const password = "bloodtest-" + Date.now().toString(36);
const stateDir = path.join(root, "blood-state");
const side = spawn(BLOOD_EXE, [], {
  env: { ...process.env, AXCODE_PORT: String(port), AXCODE_PASSWORD: password, AXCODE_DATA_DIR: path.join(root, "blood"), AXCODE_STATE_DIR: stateDir },
  stdio: ["ignore", "pipe", "pipe"],
});
let sideLog = "";
side.stdout.on("data", (d) => (sideLog += d));
side.stderr.on("data", (d) => (sideLog += d));
const url = "http://127.0.0.1:" + port;
const auth = "Basic " + Buffer.from("opencode:" + password).toString("base64");
async function api(p, opts = {}) {
  const r = await fetch(url + p, { ...opts, headers: { Authorization: auth, "Content-Type": "application/json", ...(opts.headers || {}) } });
  const text = await r.text();
  let json = null;
  try { json = text ? JSON.parse(text) : null; } catch {}
  return { status: r.status, text, json };
}
const checks = {};
const notes = [];
try {
  let up = false;
  for (let i = 0; i < 100; i++) {
    try { const r = await fetch(url + "/api/info", { headers: { Authorization: auth } }); if (r.ok) { up = true; break; } } catch {}
    await new Promise((r) => setTimeout(r, 100));
  }
  checks.bloodHealth = up;
  if (!up) throw new Error("Blood sidecar never became healthy: " + sideLog);

  const env = { ...process.env };
  delete env.AXCODE_DEV_PROFILE;
  delete env.AXCODE_DEV_PROFILE_DIR;
  env.HOME = path.join(root, "home");
  env.USERPROFILE = path.join(root, "home");
  env.APPDATA = path.join(root, "appdata");
  env.LOCALAPPDATA = path.join(root, "localappdata");
  env.XDG_DATA_HOME = path.join(root, "xdg-data");
  env.XDG_CONFIG_HOME = path.join(root, "xdg-config");
  env.XDG_CACHE_HOME = path.join(root, "xdg-cache");
  env.XDG_STATE_HOME = path.join(root, "xdg-state");
  env.RUNE_DIRS_ROOT = path.join(root, "rune-root");
  env.AXCODE_SIDECAR_BACKEND = "blood";
  env.AXCODE_STATE_DIR = stateDir;

  const createScript = path.join(root, "create.json");
  writeFileSync(createScript, JSON.stringify({ events: [
    { t: 0.5, type: "tap", key: "new" },
    { t: 1.5, type: "tap", key: "prompt" },
    { t: 1.8, type: "type", text: "Hello Blood from Rune", every: 0.02 },
    { t: 2.6, type: "key", name: "Enter" },
    { t: 6.0, type: "move", x: 700, y: 300 },
  ] }));
  const rune = (name, args) => {
    const snap = path.join(root, name + ".png");
    const tree = path.join(root, name + ".json");
    const res = spawnSync(RUNE_EXE, [...args, "--snap", snap, "--tree", tree, "--size", "1440x900", "--theme", "light"], { cwd: path.join(APP_ROOT, "rune"), env, encoding: "utf8", timeout: 90000 });
    let texts = "";
    let keys = "";
    if (existsSync(tree)) {
      const t = JSON.parse(readFileSync(tree, "utf8"));
      const els = t.elements || [];
      texts = els.map((e) => e.text || e.label || "").filter(Boolean).join(" | ");
      keys = els.map((e) => e.key || "").filter(Boolean).join(" ");
    }
    return { status: res.status, snap, tree, texts, keys, stderr: res.stderr || "" };
  };

  const r1 = rune("turn", ["--live", "--harness-writes", "--script", createScript, "--at", "8"]);
  checks.runeTurnExit = r1.status === 0;
  checks.uiTurnReply = r1.texts.includes("contract-ok");
  checks.uiUserMessage = r1.texts.includes("Hello Blood from Rune");

  const list = await api("/api/session");
  const session = list.json?.data?.[0];
  const sid = session?.id;
  checks.sessionCreated = Boolean(sid) && list.status === 200;
  const msgs = sid ? await api("/api/session/" + sid + "/message") : { json: null };
  const rows = msgs.json?.data || [];
  checks.userMessageStored = rows.some((m) => m.type === "user" && m.text === "Hello Blood from Rune");
  checks.assistantStored = rows.some((m) => m.type === "assistant" && (m.content || []).some((p) => p.type === "text" && p.text === "contract-ok"));

  const compact = sid ? await api("/api/session/" + sid + "/compact", { method: "POST", body: JSON.stringify({ id: "msg_compact_test" }) }) : { status: 0 };
  checks.compactAccepted = compact.status === 200;
  const events = await fetch(url + "/api/event", { headers: { Authorization: auth, Accept: "text/event-stream" } });
  const stream = await events.text();
  checks.compactionEvents = stream.includes("session.compaction.started") && stream.includes("session.compaction.ended");
  checks.turnEvents = stream.includes("session.step.started") && stream.includes("session.text.delta") && stream.includes("session.step.ended") && stream.includes("session.execution.succeeded");

  const r2 = sid ? rune("compact", ["--live", "--harness-writes", "--session", sid, "--at", "7"]) : { status: 1, texts: "", keys: "", stderr: "" };
  checks.runeCompactExit = r2.status === 0;
  checks.uiCompactionShown = r2.texts.includes("Compacted");
  checks.uiCompactionOnce = (r2.texts.match(/Compacted/g) || []).length === 1;

  const childId = "ses_child_test";
  const child = sid ? await api("/api/session", { method: "POST", body: JSON.stringify({ id: childId, parentID: sid, title: "Explore child", agent: "explore", metadata: { "axcode.subagent.allow": ["read", "grep"] } }) }) : { status: 0, json: null };
  checks.childCreated = child.status === 200 && child.json?.data?.parentID === sid && child.json?.data?.agent === "explore";
  const r3 = sid ? rune("subagent", ["--live", "--harness-writes", "--session", childId, "--at", "7"]) : { status: 1, texts: "", keys: "", stderr: "" };
  checks.runeSubagentExit = r3.status === 0;
  checks.uiSubagentPage = r3.keys.includes("subagent-bar") && r3.texts.includes("Explore child") && (r3.texts.includes("Main session") || r3.texts.includes("Back to"));

  const allOk = Object.values(checks).every(Boolean);
  const report = { ok: allOk, root, sessionID: sid, checks, notes, snapshots: { turn: r1.snap, compact: r2.snap, subagent: r3.snap }, eventsInStream: (stream.match(/event: message/g) || []).length };
  writeFileSync(path.join(root, "report.json"), JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
  process.exitCode = allOk ? 0 : 1;
} catch (err) {
  console.error(String(err?.stack || err));
  console.error("blood log:", sideLog.slice(0, 1200));
  process.exitCode = 1;
} finally {
  try { side.kill(); } catch {}
}
