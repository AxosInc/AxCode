import { expect, test } from "bun:test"
import { Effect } from "effect"
import { ServicePort } from "../src/services/service-port"

test("service port selection keeps the preferred port when it is free", () => {
  expect(ServicePort.plan(13_421, () => true)).toBe(13_421)
})

test("service port selection moves upward past busy ports deterministically", () => {
  const busy = new Set([13_421, 13_422])
  const free = (port: number) => !busy.has(port)
  expect(ServicePort.plan(13_421, free)).toBe(13_423)
  expect(ServicePort.plan(13_421, free)).toBe(13_423)
})

test("service port selection stays inside the valid port range", () => {
  expect(ServicePort.candidates(65_534, 8)).toEqual([65_534, 65_535])
  expect(ServicePort.candidates(0, 3)).toEqual([1, 2, 3])
  expect(ServicePort.plan(65_535, () => false, 8)).toBe(65_535)
})

test("service port selection skips a port held by a live listener", async () => {
  const held = Bun.listen({ hostname: "127.0.0.1", port: 0, socket: { data() {} } })
  try {
    const preferred = held.port
    const selected = await Effect.runPromise(ServicePort.select(preferred, "127.0.0.1", 4))
    expect(selected).toBeGreaterThan(preferred)
    expect(selected).toBeLessThanOrEqual(preferred + 4)
  } finally {
    await held.stop(true)
  }
})
