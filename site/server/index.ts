import { createServer } from "./app"

const app = await createServer()

process.stdout.write(`[server] listening on http://127.0.0.1:${app.port} (host from HOST, port from PORT)\n`)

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
