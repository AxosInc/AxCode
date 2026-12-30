import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { launchElectron, stopElectron, newTempRoot } from "./electron.mjs";
import { waitForService } from "./fixtures.mjs";

const root = newTempRoot("axcode-tshape-");
const proc = await launchElectron({ root, port: 9381, lang: "en-US" });
try {
  const service = await waitForService(proc.root);
  console.log("service", JSON.stringify(service));
  const auth = "Basic " + Buffer.from("opencode:" + service.password).toString("base64");
  const get = async (route) => {
    const res = await fetch(service.url + route, { headers: { Authorization: auth } });
    const text = await res.text();
    return { status: res.status, ct: res.headers.get("content-type"), body: text.slice(0, 2600) };
  };
  const projectDir = path.join(root, "documents", "Default Project");
  const q = (dir) => encodeURIComponent("location[directory]=" + dir);
  const routes = [
    "/api/location",
    "/api/location?" + q(""),
    "/api/location?" + q(projectDir),
    "/api/project",
    "/api/experimental/automation",
    "/api/plugin",
    "/api/experimental/warp/configure",
    "/api/integration?" + q(""),
    "/api/vcs?" + q(projectDir),
    "/api/shell?" + q(projectDir),
    "/api/experimental/flag?" + q(projectDir),
    "/api/experimental/usage/limits?" + q(projectDir),
    "/api/mcp?" + q(projectDir),
    "/api/mcp/server?" + q(projectDir),
    "/api/mcp/resource?" + q(projectDir),
    "/api/command?" + q(projectDir),
    "/api/skill?" + q(projectDir),
    "/api/lsp?" + q(projectDir),
    "/api/session?limit=1000",
    "/api/session?archived=true&limit=1000",
    "/api/session?limit=500&order=desc&parentID=null",
    "/api/model?" + q(""),
    "/api/provider?" + q(""),
    "/api/agent?" + q(""),
    "/api/config",
  ];
  const out = [];
  for (const route of routes) {
    try { out.push({ route, ...(await get(route)) }); }
    catch (e) { out.push({ route, error: String(e) }); }
  }
  writeFileSync(path.join("C:/Users/Matti/AppData/Local/Temp/axcode", "ts-shapes.json"), JSON.stringify(out, null, 2));
  for (const o of out) console.log(o.route, o.status, o.ct, (o.body || o.error || "").slice(0, 220).replace(/\n/g, " "));
} finally {
  await stopElectron(proc);
  try { rmSync(proc.root, { recursive: true, force: true }); } catch {}
}
