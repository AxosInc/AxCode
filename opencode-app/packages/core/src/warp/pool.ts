import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { homedir } from "node:os"
import path from "node:path"
import type { Subprocess } from "bun"
import {
  checkIp,
  endpointCandidates,
  freePort,
  probeSocks,
  register,
  setRegisterPolicy,
  wireproxyConfig,
  type Profile,
} from "./engine"
import { startConnectProxy, type ConnectProxy } from "./connect-proxy"

/**
 * The builtin WARP engine, in-process with the server.
 *
 * One slot is one registered device with its own wireproxy tunnel, its own exit IP, and an HTTP
 * CONNECT shim on top of its SOCKS5 listener. Agents (the primary run and every subagent run) are
 * assigned a slot; only model API calls are sent through that slot, so each agent leaves from its
 * own exit.
 *
 * The pool keeps `WARM` verified, unassigned tunnels ready. When a provider answers 429 / 5xx / a
 * transport timeout, the failing agent is swapped onto a warm slot immediately and the old slot is
 * recycled (fresh device) in the background. Nothing is surfaced to the parent while that happens.
 */

type SlotStatus = "idle" | "starting" | "ready" | "error"

type Slot = {
  id: number
  socksPort: number
  httpPort: number
  status: SlotStatus
  ip: string
  endpoint: string
  profile?: Profile
  child?: Subprocess
  shim?: ConnectProxy
  /** The agent run currently using this slot; undefined means warm. */
  assigned?: string
  lastUsed: number
  attempts: number
  error: string
}

const ENDPOINTS = [
  "162.159.192.1:2408",
  "162.159.195.1:2408",
  "188.114.97.1:4500",
  "162.159.192.1:4500",
  "162.159.193.1:2408",
  "188.114.96.1:2408",
  "162.159.192.1:1701",
  "162.159.192.1:4198",
  "162.159.192.1:854",
  "162.159.193.1:4500",
]

const IP_URLS = ["https://api.ipify.org", "https://ifconfig.me/ip", "https://icanhazip.com"]

/** Verified, unassigned tunnels kept ready for an instant swap. */
const WARM = 4
/** Slots at most: the traffic ceiling plus the warm bench, with headroom for growth. */
const MAX_SLOTS = 32
/** Endpoint attempts per slot before it reports the duplicate it is holding. */
const ATTEMPTS = 8
/** A slot idle this long is returned to the warm bench: its agent run has finished. */
const IDLE_RELEASE_MS = 10 * 60 * 1000
/** How often the bench re-checks for idle slots and warm depth. */
const SWEEP_MS = 60 * 1000

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))
const debug = (...parts: unknown[]) => {
  if (process.env.OPENCODE_WARP_DEBUG === "1") console.error("[warp]", ...parts)
}

const dataDir = () =>
  path.join(
    process.env.OPENCODE_USER_DATA ??
      path.join(process.env.XDG_DATA_HOME ?? path.join(homedir(), ".local", "share"), "axcode"),
  )

const stateFile = () => path.join(dataDir(), "warp-pool.json")

const wireproxyBinary = () => {
  if (process.env.OPENCODE_WARP_WIREPROXY) return process.env.OPENCODE_WARP_WIREPROXY
  const arch = process.arch === "arm64" ? "arm64" : "x64"
  const name =
    process.platform === "win32"
      ? "wireproxy.exe"
      : process.platform === "darwin"
        ? `wireproxy-darwin-${arch}`
        : `wireproxy-linux-${arch}`
  const roots = [
    process.env.OPENCODE_RESOURCES_PATH,
    process.env.OPENCODE_APP_PATH ? path.join(process.env.OPENCODE_APP_PATH, "resources") : undefined,
    path.join(process.cwd(), "packages", "desktop", "resources"),
    path.join(process.cwd(), "resources"),
  ].filter((root): root is string => Boolean(root))
  for (const root of roots) {
    const candidate = path.join(root, "bin", name)
    if (existsSync(candidate)) return candidate
  }
  return path.join(roots[0] ?? "resources", "bin", name)
}

/** The engine is off unless the desktop starts the service with it selected and WARP connected. */
export const enabled = () => process.env.OPENCODE_WARP_POOL === "1"

export type SavedSlot = { id: number; endpoint: string; profile?: Profile; pid?: number }

function loadSaved(): SavedSlot[] {
  try {
    const raw = JSON.parse(readFileSync(stateFile(), "utf8")) as { slots?: SavedSlot[] }
    return Array.isArray(raw.slots) ? raw.slots : []
  } catch {
    return []
  }
}

class Pool {
  private slots = new Map<number, Slot>()
  private claims = new Map<number, string>()
  private assignments = new Map<string, number>()
  private busy = new Set<number>()
  private nextId = 0
  private active = false
  private stopping = false
  private warming = false
  private lock: Promise<unknown> = Promise.resolve()
  private sweepTimer?: ReturnType<typeof setInterval>

  get all(): Slot[] {
    return [...this.slots.values()].sort((a, b) => a.id - b.id)
  }

  /** Runs `work` one at a time, so two finishing starts cannot take the same exit. */
  private serial<T>(work: () => Promise<T>): Promise<T> {
    const next = this.lock.then(work, work)
    this.lock = next.catch(() => undefined)
    return next
  }

  activate() {
    if (this.active) return
    this.active = true
    mkdirSync(dataDir(), { recursive: true })
    setRegisterPolicy(4, 10_000)
    const saved = loadSaved()
    this.killStale(saved)
    for (const entry of saved) {
      const slot = this.makeSlot(entry.id)
      slot.profile = entry.profile
      slot.endpoint = entry.endpoint
      this.slots.set(slot.id, slot)
      this.nextId = Math.max(this.nextId, slot.id + 1)
    }
    debug(`activated with ${saved.length} saved profiles, bin ${wireproxyBinary()}`)
    // One line at startup, so a log can tell a pool build from one that still uses the machine's own
    // address when a free-tier limit lands on an agent.
    console.info(`[warp] pool active: ${WARM} warm slots, ${saved.length} saved profiles`)
    this.ensureWarm()
    this.sweepTimer = setInterval(() => {
      this.releaseIdle()
      this.ensureWarm()
    }, SWEEP_MS)
    this.sweepTimer.unref?.()
    process.once("exit", () => this.killAll())
  }

  private makeSlot(id: number): Slot {
    return {
      id,
      socksPort: 0,
      httpPort: 0,
      status: "idle",
      ip: "",
      endpoint: "",
      lastUsed: 0,
      attempts: 0,
      error: "",
    }
  }

  private persist() {
    const slots = this.all.map(({ id, endpoint, profile, child }) => ({ id, endpoint, profile, pid: child?.pid }))
    try {
      writeFileSync(stateFile(), JSON.stringify({ slots }, null, 2))
    } catch (error) {
      debug("persist failed", error)
    }
  }

  /** A crashed previous service leaves its tunnel children behind; their PIDs are in the state file. */
  private killStale(saved: SavedSlot[]) {
    for (const entry of saved) {
      if (!entry.pid) continue
      if (process.platform === "win32") {
        Bun.spawn(["taskkill.exe", "/PID", String(entry.pid), "/T", "/F"], {
          stdout: "ignore",
          stderr: "ignore",
          windowsHide: true,
        }).exited.catch(() => undefined)
      } else {
        try {
          process.kill(entry.pid, "SIGKILL")
        } catch {
          // Already gone, or not ours: nothing to clean.
        }
      }
    }
  }

  private otherIps(slot: Slot) {
    const ips = new Set<string>()
    for (const other of this.all) {
      if (other.id === slot.id) continue
      if ((other.status === "ready" || other.status === "starting") && other.ip) ips.add(other.ip)
    }
    for (const [id, ip] of this.claims) if (id !== slot.id && ip) ips.add(ip)
    return ips
  }

  private donorFor(slot: Slot): number | undefined {
    const ready = this.all.filter((other) => other.id !== slot.id && other.status === "ready" && other.ip)
    if (!ready.length) return undefined
    return ready[slot.id % ready.length].socksPort
  }

  private within<T>(work: Promise<T>, ms: number): Promise<T> {
    let timer: ReturnType<typeof setTimeout> | undefined
    const deadline = new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject(new Error("Attempt deadline")), ms)
    })
    return Promise.race([work, deadline]).finally(() => {
      if (timer) clearTimeout(timer)
    })
  }

  private async allocPorts(slot: Slot) {
    if (slot.socksPort && slot.httpPort) return
    for (let tries = 0; tries < 20; tries++) {
      const socks = await freePort()
      const http = await freePort()
      if (socks === http) continue
      const taken = this.all.some(
        (other) => other.id !== slot.id && (other.socksPort === socks || other.httpPort === socks || other.socksPort === http || other.httpPort === http),
      )
      if (taken) continue
      slot.socksPort = socks
      slot.httpPort = http
      return
    }
    throw new Error("Could not reserve two local ports for a WARP slot.")
  }

  private spawnWireproxy(slot: Slot, config: string) {
    const conf = path.join(dataDir(), `warp-slot-${slot.id}.conf`)
    const log = path.join(dataDir(), `warp-slot-${slot.id}.log`)
    mkdirSync(dataDir(), { recursive: true })
    writeFileSync(conf, config)
    writeFileSync(log, "")
    const exe = wireproxyBinary()
    if (!existsSync(exe)) throw new Error(`The WARP tunnel (wireproxy) is missing: ${exe}`)
    const child = Bun.spawn([exe, "-c", conf], {
      stdout: "pipe",
      stderr: "pipe",
      windowsHide: true,
    })
    const writer = Bun.file(log).writer()
    const pump = async (stream: ReadableStream<Uint8Array> | null) => {
      if (!stream) return
      for await (const chunk of stream) {
        writer.write(chunk)
        await writer.flush()
      }
    }
    void pump(child.stdout)
    void pump(child.stderr)
    slot.child = child
  }

  private async stopSlot(slot: Slot) {
    const child = slot.child
    slot.child = undefined
    if (child) {
      const pid = child.pid
      child.kill()
      if (process.platform === "win32" && pid) {
        Bun.spawn(["taskkill.exe", "/PID", String(pid), "/T", "/F"], {
          stdout: "ignore",
          stderr: "ignore",
          windowsHide: true,
        }).exited.catch(() => undefined)
      }
    }
    if (slot.shim) {
      const shim = slot.shim
      slot.shim = undefined
      await shim.close().catch(() => undefined)
    }
    if (child) await sleep(120)
  }

  private async waitUp(slot: Slot, timeoutMs = 4_000) {
    const deadline = Date.now() + timeoutMs
    while (Date.now() < deadline) {
      if (this.stopping) return false
      if (!slot.child) return false
      if (slot.child.exitCode !== null) {
        const tail = this.tailLog(slot)
        throw new Error(`wireproxy stopped as soon as it started: ${tail || "no output"}`)
      }
      if (await probeSocks(slot.socksPort, 400)) return true
      await sleep(200)
    }
    return false
  }

  private tailLog(slot: Slot) {
    try {
      return readFileSync(path.join(dataDir(), `warp-slot-${slot.id}.log`), "utf8")
        .split("\n")
        .filter(Boolean)
        .slice(-3)
        .join(" / ")
    } catch {
      return ""
    }
  }

  private async ensureHttp(slot: Slot) {
    if (slot.shim) return
    slot.shim = await startConnectProxy(slot.httpPort, slot.socksPort)
  }

  /** Brings one slot up. Reuses the stored device unless `rotate` asks for a fresh one. */
  private async startSlot(slot: Slot, rotate: boolean): Promise<boolean> {
    if (this.busy.has(slot.id)) return slot.status === "ready"
    this.busy.add(slot.id)
    try {
      await this.stopSlot(slot)
      this.claims.delete(slot.id)
      slot.ip = ""
      slot.error = ""
      await this.allocPorts(slot)
      const pool = endpointCandidates(slot.profile?.endpoint ?? "", ENDPOINTS)
      let profile = rotate ? undefined : slot.profile
      let registered = false
      let attempt = 0
      let lastIp = ""
      let lastEndpoint = ""

      while (attempt < ATTEMPTS) {
        if (this.stopping) return false
        const taken = this.otherIps(slot)
        const ranked = [
          ...pool.filter((endpoint) => {
            const ip = this.cachedIp(endpoint)
            return ip && !taken.has(ip)
          }),
          ...pool.filter((endpoint) => !this.cachedIp(endpoint)),
          ...pool.filter((endpoint) => {
            const ip = this.cachedIp(endpoint)
            return ip && taken.has(ip)
          }),
        ]
        for (const endpoint of ranked) {
          if (attempt >= ATTEMPTS || this.stopping) break
          attempt++
          const started = Date.now()
          lastEndpoint = endpoint
          if (!profile) {
            profile = await register(() => this.donorFor(slot))
            registered = true
            slot.profile = profile
            this.persist()
          }
          slot.status = "starting"
          slot.attempts = attempt
          slot.endpoint = endpoint
          const ip = await this.within(
            (async () => {
              this.spawnWireproxy(slot, wireproxyConfig(profile!, slot.socksPort, endpoint))
              if (!(await this.waitUp(slot))) throw new Error("No handshake.")
              return await checkIp(slot.socksPort, IP_URLS)
            })(),
            5_000,
          ).catch(() => "")
          if (!ip) {
            await this.stopSlot(slot)
            continue
          }
          lastIp = ip
          this.rememberIp(endpoint, ip)
          if (!this.otherIps(slot).has(ip)) {
            this.claims.set(slot.id, ip)
            await this.ensureHttp(slot)
            slot.status = "ready"
            slot.ip = ip
            slot.error = ""
            slot.profile = profile
            this.persist()
            debug(`slot ${slot.id} ready ${ip} in ${Date.now() - started}ms`)
            return true
          }
          await this.stopSlot(slot)
        }
        if (registered) break
        profile = await register(() => this.donorFor(slot))
        registered = true
        slot.profile = profile
        this.persist()
      }

      // Every endpoint landed on a neighbour's exit. Keep the last working tunnel and say so.
      if (lastIp && lastEndpoint) {
        const active = slot.profile ?? (await register(() => this.donorFor(slot)))
        this.spawnWireproxy(slot, wireproxyConfig(active, slot.socksPort, lastEndpoint))
        if (await this.waitUp(slot)) {
          slot.ip = lastIp
          slot.status = "ready"
          slot.error = ""
          await this.ensureHttp(slot)
        }
        return true
      }
      slot.status = "error"
      slot.error = "The WARP tunnel never came up."
      return false
    } catch (error) {
      await this.stopSlot(slot)
      slot.status = "error"
      slot.error = error instanceof Error ? error.message : String(error)
      debug(`slot ${slot.id} failed: ${slot.error}`)
      return false
    } finally {
      this.busy.delete(slot.id)
    }
  }

  private cachedIps = new Map<string, { ip: string; at: number }>()

  private cachedIp(endpoint: string) {
    const entry = this.cachedIps.get(endpoint)
    if (!entry || Date.now() - entry.at > 30 * 60 * 1000) return undefined
    return entry.ip
  }

  private rememberIp(endpoint: string, ip: string) {
    this.cachedIps.set(endpoint, { ip, at: Date.now() })
  }

  /** A ready slot nobody owns. */
  private takeWarm(): Slot | undefined {
    const warm = this.all.filter((slot) => slot.status === "ready" && !slot.assigned && slot.ip)
    warm.sort((a, b) => a.lastUsed - b.lastUsed)
    return warm[0]
  }

  private async createSlot(): Promise<Slot | undefined> {
    if (this.slots.size >= MAX_SLOTS) return undefined
    const slot = this.makeSlot(this.nextId++)
    this.slots.set(slot.id, slot)
    const ok = await this.startSlot(slot, false)
    if (!ok) {
      this.slots.delete(slot.id)
      return undefined
    }
    return slot
  }

  /** Returns finished agents' tunnels to the bench. No re-registration: the exit is still good. */
  private releaseIdle() {
    if (!this.active || this.stopping) return
    const now = Date.now()
    for (const [key, id] of this.assignments) {
      const slot = this.slots.get(id)
      if (!slot || slot.status !== "ready") continue
      if (now - slot.lastUsed < IDLE_RELEASE_MS) continue
      // A live agent refreshes lastUsed on every model call, so a stale one has finished.
      this.assignments.delete(key)
      slot.assigned = undefined
      debug(`released idle slot ${slot.id} from ${key}`)
    }
  }

  /** Keeps `WARM` ready tunnels on the bench, growing the pool only as far as it needs to. */
  private ensureWarm() {
    if (this.warming || this.stopping || !this.active) return
    this.warming = true
    void (async () => {
      try {
        for (let tries = 0; tries < 24 && !this.stopping; tries++) {
          const warm = this.all.filter((slot) => slot.status === "ready" && !slot.assigned)
          if (warm.length >= WARM) break
          const idle = this.all.find((slot) => !slot.assigned && slot.status !== "ready")
          if (idle) {
            await this.startSlot(idle, false)
            continue
          }
          const created = await this.createSlot()
          if (!created) break
        }
      } finally {
        this.warming = false
      }
    })()
  }

  /** Fresh device, same ports: puts a spent slot back on the warm bench. */
  private async recycle(slot: Slot) {
    if (this.stopping) return
    slot.assigned = undefined
    slot.status = "starting"
    for (let tries = 0; tries < 6 && !this.stopping; tries++) {
      slot.profile = undefined
      slot.endpoint = ""
      if (await this.startSlot(slot, true)) {
        this.ensureWarm()
        return
      }
      await sleep(2_000 * (tries + 1))
    }
    this.ensureWarm()
  }

  /** Assign (or keep) a slot for `key`. Serialized so two calls cannot take the same exit. */
  private assign(key: string): Promise<Slot | undefined> {
    return this.serial(async () => {
      if (this.stopping) return undefined
      this.activate()
      const currentId = this.assignments.get(key)
      const current = currentId === undefined ? undefined : this.slots.get(currentId)
      if (current && current.status === "ready") {
        current.lastUsed = Date.now()
        return current
      }
      if (current) this.assignments.delete(key)

      let slot = this.takeWarm()
      if (!slot) slot = await this.createSlot()
      if (!slot) {
        // At the ceiling: take the least recently used slot from another agent.
        const oldest = this.all
          .filter((candidate) => candidate.assigned && candidate.assigned !== key)
          .sort((a, b) => a.lastUsed - b.lastUsed)[0]
        if (oldest) {
          this.assignments.delete(oldest.assigned!)
          oldest.assigned = undefined
          if (await this.startSlot(oldest, true)) slot = oldest
        }
      }
      if (!slot) return undefined
      slot.assigned = key
      slot.lastUsed = Date.now()
      this.assignments.set(key, slot.id)
      this.ensureWarm()
      return slot
    })
  }

  /** The proxy URL for an agent's model calls, or undefined when the pool is not in play. */
  async proxyFor(key: string): Promise<string | undefined> {
    if (!enabled()) return undefined
    const slot = await this.assign(key)
    return slot ? `http://127.0.0.1:${slot.httpPort}` : undefined
  }

  /**
   * Swaps a failing agent onto a warm tunnel. Warm is instant; if the bench is empty one is built.
   * The stale tunnel is recycled in the background, so the next failure has another swap ready.
   */
  async rotateFor(key: string): Promise<void> {
    if (!enabled()) return
    this.activate()
    await this.serial(async () => {
      const currentId = this.assignments.get(key)
      const current = currentId === undefined ? undefined : this.slots.get(currentId)
      let replacement = this.takeWarm()
      if (!replacement) replacement = await this.createSlot()
      if (!replacement) {
        // Registration is rate-limited; wait out the storm rather than give up on the agent.
        for (let tries = 0; tries < 12 && !this.stopping && !replacement; tries++) {
          await sleep(2_000 + tries * 1_000)
          replacement = this.takeWarm() ?? (await this.createSlot())
        }
      }
      if (replacement) {
        this.assignments.set(key, replacement.id)
        replacement.assigned = key
        replacement.lastUsed = Date.now()
        debug(`rotated ${key} to slot ${replacement.id} (${replacement.ip})`)
      }
      if (current && current !== replacement) {
        current.assigned = undefined
        void this.recycle(current)
      }
      this.ensureWarm()
    })
  }

  /** A fetch that sends each model call through the agent's slot. Resolved per call, not per request. */
  route(key: string): typeof globalThis.fetch | undefined {
    if (!enabled()) return undefined
    const routed: typeof globalThis.fetch = async (input, init) => {
      const proxy = await this.proxyFor(key).catch(() => undefined)
      const options = proxy ? ({ ...init, proxy } as RequestInit & { proxy: string }) : init
      return fetch(input, options)
    }
    routed.preconnect = (url, options) => globalThis.fetch.preconnect(url, options)
    return routed
  }

  /** Diagnostic snapshot; the server logs it once at startup and on change. */
  snapshot() {
    return this.all.map((slot) => ({
      id: slot.id,
      ip: slot.ip,
      status: slot.status,
      assigned: slot.assigned ?? null,
      socks: slot.socksPort,
      http: slot.httpPort,
    }))
  }

  private killAll() {
    this.stopping = true
    for (const slot of this.all) {
      slot.child?.kill()
      slot.child = undefined
    }
  }

  async shutdown() {
    this.stopping = true
    if (this.sweepTimer) clearInterval(this.sweepTimer)
    this.sweepTimer = undefined
    await Promise.allSettled(this.all.map((slot) => this.stopSlot(slot)))
    this.persist()
  }
}

const pool = new Pool()

export const proxyFor = (key: string) => pool.proxyFor(key)
export const rotateFor = (key: string) => pool.rotateFor(key)
export const route = (key: string) => pool.route(key)
export const activate = () => pool.activate()
export const snapshot = () => pool.snapshot()
export const shutdown = () => pool.shutdown()
