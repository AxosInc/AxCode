export * as ServicePort from "./service-port"

import { Effect } from "effect"
import net from "node:net"

export const scan = 32

export function candidates(preferred: number, count = scan) {
  const start = Math.min(65_535, Math.max(1, Math.trunc(preferred)))
  const ports: number[] = []
  for (let port = start; port <= 65_535 && ports.length < count; port++) ports.push(port)
  return ports
}

export function plan(preferred: number, available: (port: number) => boolean, count = scan) {
  return candidates(preferred, count).find(available) ?? preferred
}

export function available(port: number, hostname?: string) {
  return new Promise<boolean>((resolve) => {
    const server = net.createServer()
    let settled = false
    const settle = (value: boolean) => {
      if (settled) return
      settled = true
      server.removeAllListeners()
      resolve(value)
    }
    server.once("error", () => settle(false))
    server.once("listening", () => server.close(() => settle(true)))
    try {
      server.listen({ port, host: hostname, exclusive: true })
    } catch {
      settle(false)
    }
  })
}

export function select(preferred: number, hostname?: string, count = scan): Effect.Effect<number, never, never> {
  return Effect.gen(function* () {
    for (const port of candidates(preferred, count)) {
      if (yield* Effect.promise(() => available(port, hostname))) return port
    }
    return preferred
  })
}
