import { mkdirSync, rmSync } from "node:fs"
import path from "node:path"
import { launchElectron, stopElectron, newTempRoot } from "./electron.mjs"
import { waitForService } from "./fixtures.mjs"
import { runContract } from "./contract.mjs"

const ROOT = path.resolve(import.meta.dir, "../..")
const DEFAULT_OUT = path.join(ROOT, "tools/parity/contract/ts-sidecar")
const outDir = process.argv.includes("--out") ? path.resolve(process.argv[process.argv.indexOf("--out") + 1]) : DEFAULT_OUT
const root = newTempRoot("axcode-contract-")
mkdirSync(outDir, { recursive: true })

const proc = await launchElectron({ root, port: Number(process.env.AXCODE_PARITY_PORT || 9222), lang: "en-US" })
try {
  const service = await waitForService(proc.root)
  const { capture, failed } = await runContract(service, { outDir })
  console.log("captured", capture.captures.length, "checks;", failed.length, "failed")
  for (const c of failed) console.log("FAIL", c.name, c.response.status, c.response.contentType)
} finally {
  await stopElectron(proc)
  try { rmSync(proc.root, { recursive: true, force: true }) } catch {}
}
