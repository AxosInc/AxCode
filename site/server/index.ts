import { networkInterfaces } from "node:os"
import { createServer } from "./app"

const app = await createServer()

function lanAddresses(): string[] {
  const addresses: string[] = []
  for (const entries of Object.values(networkInterfaces())) {
    for (const entry of entries ?? []) {
      if (entry.family === "IPv4" && !entry.internal && !entry.address.startsWith("169.254.")) addresses.push(entry.address)
    }
  }
  return addresses
}

const hosts = app.host === "0.0.0.0" || app.host === "::" ? ["127.0.0.1", ...lanAddresses()] : [app.host]
process.stdout.write(`[server] listening on ${hosts.map((host) => `http://${host}:${app.port}`).join(", ")} (host ${app.host}, port from PORT)\n`)

let closing = false

function shutdown(signal: string): void {
  if (closing) return
  closing = true
  process.stdout.write(`[server] ${signal} received, closing database\n`)
  app.stop()
  process.exit(0)
}

process.on("SIGINT", () => shutdown("SIGINT"))
process.on("SIGTERM", () => shutdown("SIGTERM"))
