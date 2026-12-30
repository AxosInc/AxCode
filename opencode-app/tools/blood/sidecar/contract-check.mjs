import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { runContract } from "../../parity/contract.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const exe = path.join(here, "dist", "axcode-sidecar.exe");
if (!existsSync(exe)) {
  console.error("missing binary: " + exe);
  process.exit(1);
}
const root = mkdtempSync(path.join(os.tmpdir(), "axcode-blood-"));
const port = 15000 + Math.floor(Math.random() * 1000);
const password = "contract-" + Date.now().toString(36);
const child = spawn(exe, [], {
  env: { ...process.env, AXCODE_DATA_DIR: root, AXCODE_PORT: String(port), AXCODE_PASSWORD: password },
  stdio: ["ignore", "pipe", "pipe"],
});
let stderr = "";
child.stderr.on("data", (d) => { stderr += d.toString(); });
try {
  const serviceFile = path.join(root, "state", "service-prod.json");
  let service;
  for (let i = 0; i < 100; i++) {
    if (existsSync(serviceFile)) {
      service = JSON.parse(readFileSync(serviceFile, "utf8"));
      break;
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  if (!service) throw new Error("sidecar did not register service-prod.json: " + stderr);
  let ready = false;
  for (let i = 0; i < 100; i++) {
    try {
      const res = await fetch(service.url + "/api/info", { headers: { Authorization: "Basic " + Buffer.from("opencode:" + service.password).toString("base64") } });
      if (res.status === 200) { ready = true; break; }
    } catch {}
    await new Promise((r) => setTimeout(r, 100));
  }
  if (!ready) throw new Error("sidecar did not answer: " + stderr);
  const outDir = process.argv.includes("--out")
    ? path.resolve(process.argv[process.argv.indexOf("--out") + 1])
    : path.join(here, "contract");
  const { capture, failed } = await runContract(service, { outDir });
  console.log("captured", capture.captures.length, "checks;", failed.length, "failed");
  for (const c of failed) console.log("FAIL", c.name, c.response.status, c.response.contentType, JSON.stringify(c.response.body).slice(0, 240));
  process.exitCode = failed.length ? 1 : 0;
} finally {
  child.kill();
  await new Promise((r) => setTimeout(r, 200));
  try { rmSync(root, { recursive: true, force: true }); } catch {}
}
