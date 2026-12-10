import { appendFileSync, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs"
import { homedir } from "node:os"
import path from "node:path"
import type { Subprocess } from "bun"
import {
  checkExit,
  endpointCandidates,
  freePort,
  probeSocks,
  register,
  setRegisterPolicy,
  wireproxyConfig,
  type Exit,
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
  /** The address this slot is identified by: its IPv4, which follows the endpoint, else its IPv6. */
  ip: string
  /** The exits as the internet returned them. Kept apart for the panel and for the dedupe rule. */
  v4: string
  v6: string
  endpoint: string
  profile?: Profile
  child?: Subprocess
  shim?: ConnectProxy
  /** The agent run currently using this slot; undefined means warm. */
  assigned?: string
  lastUsed: number
  /** When this tunnel last became ready, so the panel can show its age. */
  since: number
  attempts: number
  /** What the current attempt is doing, so a slot that is still starting says why. */
  progress: string
  error: string
  /** Bumped whenever a start begins, so an attempt that was overtaken stops touching the slot. */
  run: number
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

/** Verified, unassigned tunnels kept ready for an instant swap. */
const WARM = 4
/** Slots at most: the traffic ceiling plus the warm bench, with headroom for growth. */
const MAX_SLOTS = 32
/** Endpoint attempts per slot before it reports the duplicate it is holding. */
const ATTEMPTS = 8
/** Rounds per endpoint: a cold endpoint's first handshake often times out, the second completes. */
const ENDPOINT_ROUNDS = 2
/** A fresh WARP device can spend fifteen seconds on its first handshake; four failed tunnels that were coming up. */
const HANDSHAKE_MS = 15_000
/** How long an agent's first call waits for a tunnel before it goes out on its own address instead. */
const ASSIGN_WAIT_MS = 8_000
/**
 * How long that wait is stretched while the pool is still building its first tunnels. Dropping to the
 * machine's own address there spends the account's own exit on a call the pool was asked to carry, so
 * the first call after a switch waits for the tunnel it can see coming.
 */
const COLD_WAIT_MS = 30_000
/** A slot idle this long is returned to the warm bench: its agent run has finished. */
const IDLE_RELEASE_MS = 10 * 60 * 1000
/** How often the bench re-checks for idle slots and warm depth. */
const SWEEP_MS = 60 * 1000
/** How many pool events the panel can see, newest last. */
const EVENTS = 200

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))
const debug = (...parts: unknown[]) => {
  if (process.env.OPENCODE_WARP_DEBUG === "1") console.error("[warp]", ...parts)
}

/** One thing the pool did, at the time it did it. `kind` is a short tag the panel groups on. */
export type Event = {
  at: number
  kind: "activate" | "ready" | "rotate" | "recycle" | "failed" | "manual" | "release" | "limit" | "shutdown"
  detail: string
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

/**
 * The runtime switch, set by the desktop when the saved mode or engine changes.
 *
 * The environment is only read once, by `serve` at start, and a running service keeps the value it
 * booted with. That is why the panel could say "Off" while the bar said WARP: the mode changed after
 * the service was already up. Undefined means "follow the environment", which is the cold start.
 */
let runtime: boolean | undefined

/** The engine is on when the desktop started the service with it, or switched it on since. */
export const enabled = () => runtime ?? process.env.OPENCODE_WARP_POOL === "1"

export type SavedSlot = { id: number; endpoint: string; profile?: Profile; pid?: number }

function loadSaved(): SavedSlot[] {
  try {
    const raw = JSON.parse(readFileSync(stateFile(), "utf8")) as { slots?: SavedSlot[] }
    return Array.isArray(raw.slots) ? raw.slots : []
  } catch {
    return []
  }
}

/** The exit hook is installed once, however many times the pool is switched on and off. */
let exitHooked = false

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
  /** What the pool has done lately, for the settings panel. Bounded: the panel shows a window, not a database. */
  private events: Event[] = []

  get all(): Slot[] {
    return [...this.slots.values()].sort((a, b) => a.id - b.id)
  }

  /** Runs `work` one at a time, so two finishing starts cannot take the same exit. */
  private serial<T>(work: () => Promise<T>): Promise<T> {
    const next = this.lock.then(work, work)
    this.lock = next.catch(() => undefined)
    return next
  }

  /** The one place the pool says what it is doing: the panel reads this, and the log keeps a line. */
  private record(kind: Event["kind"], detail: string) {
    this.events.push({ at: Date.now(), kind, detail })
    if (this.events.length > EVENTS) this.events.splice(0, this.events.length - EVENTS)
    // The background service's stdout is discarded and its stderr is only a failure ring, so a pool
    // event written to stdout never reached anyone. A file next to the slot logs is where it lands.
    const line = `${new Date().toISOString()} ${kind}: ${detail}\n`
    try {
      const file = path.join(dataDir(), "warp-pool.log")
      mkdirSync(dataDir(), { recursive: true })
      if (existsSync(file) && statSync(file).size > 2_000_000) writeFileSync(file, "")
      appendFileSync(file, line)
    } catch {
      // A log that cannot be written must never stop a tunnel.
    }
    console.error(`[warp] ${kind}: ${detail}`)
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
    this.record("activate", `${WARM} warm slots, ${saved.length} saved profiles`)
    this.ensureWarm()
    this.sweepTimer = setInterval(() => {
      this.releaseIdle()
      this.ensureWarm()
    }, SWEEP_MS)
    this.sweepTimer.unref?.()
    if (!exitHooked) {
      exitHooked = true
      process.once("exit", () => this.killAll())
    }
  }

  private makeSlot(id: number): Slot {
    return {
      id,
      socksPort: 0,
      httpPort: 0,
      status: "idle",
      ip: "",
      v4: "",
      v6: "",
      endpoint: "",
      lastUsed: 0,
      since: 0,
      attempts: 0,
      progress: "",
      error: "",
      run: 0,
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

  private spawnWireproxy(slot: Slot, config: string, run: number) {
    if (slot.run !== run) return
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
    // A tunnel that dies after it answered still reads "ready", and its shim keeps accepting
    // connections nothing can carry: the request then hangs instead of failing. Take the slot out of
    // service the moment its process ends.
    void child.exited.then(() => {
      if (this.stopping || slot.run !== run || slot.child !== child) return
      if (slot.status !== "ready") return
      slot.child = undefined
      this.claims.delete(slot.id)
      const shim = slot.shim
      slot.shim = undefined
      void shim?.close().catch(() => undefined)
      slot.status = "error"
      slot.progress = ""
      slot.error = `The tunnel exited (${child.exitCode ?? "killed"}).`
      this.record("failed", `slot ${slot.id}: ${slot.error}`)
      if (!slot.assigned) void this.recycle(slot)
    })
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

  /**
   * Waits for the tunnel to answer a real SOCKS5 CONNECT.
   *
   * A fresh WARP device can take fifteen seconds to complete its first handshake, and a cold endpoint
   * takes longer than that; the old four-second window failed tunnels that were about to come up.
   */
  private async waitUp(slot: Slot, run: number, timeoutMs = HANDSHAKE_MS) {
    const deadline = Date.now() + timeoutMs
    while (Date.now() < deadline) {
      if (this.stopping || slot.run !== run) return false
      if (!slot.child) return false
      if (slot.child.exitCode !== null) {
        const tail = this.tailLog(slot)
        throw new Error(`The tunnel exited at once: ${tail || "no output"}`)
      }
      if (await probeSocks(slot.socksPort, 600)) return true
      await sleep(250)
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

  /**
   * Endpoint order for one slot: addresses no live slot holds and none this pool has already seen
   * come back from this endpoint first. A slot's IPv4 follows its endpoint, so a fresh endpoint is
   * the only way to land on an address the provider has not already counted.
   */
  private rank(pool: string[], slot: Slot) {
    const taken = this.otherIps(slot)
    const used = new Set(
      this.all
        .filter((other) => other.id !== slot.id && other.endpoint && other.status !== "idle" && other.status !== "error")
        .map((other) => other.endpoint),
    )
    const fresh = (endpoint: string) => !used.has(endpoint)
    return [
      ...pool.filter((endpoint) => {
        const ip = this.cachedIp(endpoint)
        return ip && !taken.has(ip) && fresh(endpoint)
      }),
      ...pool.filter((endpoint) => fresh(endpoint) && !this.cachedIp(endpoint)),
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
  }

  /** One attempt: spawn the tunnel, wait for a real CONNECT, read both exits. Leaves `slot.error` set. */
  private async handshake(slot: Slot, profile: Profile, endpoint: string, run: number): Promise<Exit | undefined> {
    try {
      this.spawnWireproxy(slot, wireproxyConfig(profile, slot.socksPort, endpoint), run)
      if (!(await this.waitUp(slot, run))) {
        slot.error = `No handshake within ${Math.round(HANDSHAKE_MS / 1000)}s on ${endpoint}.`
        return undefined
      }
      return await checkExit(slot.socksPort)
    } catch (error) {
      slot.error = error instanceof Error ? error.message : String(error)
      return undefined
    }
  }

  /** Brings one slot up. Reuses the stored device unless `rotate` asks for a fresh one. */
  private async startSlot(slot: Slot, rotate: boolean): Promise<boolean> {
    if (this.busy.has(slot.id)) return slot.status === "ready"
    this.busy.add(slot.id)
    // Bumping the run is what stops an attempt that was overtaken: every await after this checks it.
    const run = ++slot.run
    const live = () => slot.run === run && !this.stopping
    try {
      await this.stopSlot(slot)
      this.claims.delete(slot.id)
      slot.ip = ""
      slot.v4 = ""
      slot.v6 = ""
      slot.error = ""
      slot.attempts = 0
      slot.status = "starting"
      slot.progress = "reserving ports"
      await this.allocPorts(slot)
      const pool = endpointCandidates(slot.profile?.endpoint ?? "", ENDPOINTS)
      let profile = rotate ? undefined : slot.profile
      let lastExit: Exit = { v4: "", v6: "" }
      let lastEndpoint = ""
      let problem = ""

      for (const endpoint of this.rank(pool, slot)) {
        for (let round = 0; round < ENDPOINT_ROUNDS; round++) {
          if (!live() || slot.attempts >= ATTEMPTS) break
          slot.attempts++
          slot.endpoint = endpoint
          slot.progress = `attempt ${slot.attempts}/${ATTEMPTS} · ${endpoint}`
          if (!profile) {
            try {
              profile = await register(() => this.donorFor(slot))
            } catch (error) {
              problem = error instanceof Error ? error.message : String(error)
              slot.error = problem
              if (!live()) return false
              await sleep(2_000)
              continue
            }
            if (!live()) return false
            slot.profile = profile
            this.persist()
          }

          const started = Date.now()
          const exit = await this.handshake(slot, profile, endpoint, run)
          if (!exit) {
            problem = slot.error || "The tunnel never came up."
            await this.stopSlot(slot)
            if (!live()) return false
            continue
          }
          // The exit a provider's allowance follows is the IPv4, and a WARP session's IPv4 follows
          // the endpoint it connected to: two slots on one endpoint leave from one address. So the
          // IPv4 is the key, read from one lookup so it cannot answer differently per request.
          const identity = exit.v4 || exit.v6
          if (!identity) {
            problem = "The tunnel did not answer an IP lookup."
            slot.error = problem
            await this.stopSlot(slot)
            continue
          }
          this.rememberIp(endpoint, identity)
          lastExit = exit
          lastEndpoint = endpoint
          if (this.otherIps(slot).has(identity)) {
            problem = `Every endpoint answered a neighbour's exit (${identity}).`
            slot.error = problem
            await this.stopSlot(slot)
            continue
          }
          this.claims.set(slot.id, identity)
          await this.ensureHttp(slot)
          slot.status = "ready"
          slot.ip = identity
          slot.v4 = exit.v4
          slot.v6 = exit.v6
          slot.since = Date.now()
          slot.progress = ""
          slot.error = ""
          slot.profile = profile
          this.persist()
          this.record("ready", `slot ${slot.id} ${identity} in ${Date.now() - started}ms`)
          return true
        }
        if (slot.attempts >= ATTEMPTS) break
      }

      // Every endpoint landed on a neighbour's exit. Keep the last tunnel that did answer and say
      // so: a shared exit still beats no tunnel, and the panel shows the duplicate.
      if (live() && lastEndpoint && (lastExit.v4 || lastExit.v6) && profile) {
        const exit = await this.handshake(slot, profile, lastEndpoint, run)
        if (exit) {
          const identity = exit.v4 || exit.v6
          this.claims.set(slot.id, identity)
          await this.ensureHttp(slot)
          slot.ip = identity
          slot.v4 = exit.v4
          slot.v6 = exit.v6
          slot.since = Date.now()
          slot.status = "ready"
          slot.progress = ""
          slot.error = ""
          this.record("ready", `slot ${slot.id} ${identity} (shared exit: every endpoint answered it)`)
          return true
        }
      }

      await this.stopSlot(slot)
      slot.status = "error"
      slot.progress = ""
      slot.error = problem || "The WARP tunnel never came up."
      this.record("failed", `slot ${slot.id}: ${slot.error}`)
      return false
    } catch (error) {
      await this.stopSlot(slot)
      slot.status = "error"
      slot.progress = ""
      slot.error = error instanceof Error ? error.message : String(error)
      this.record("failed", `slot ${slot.id}: ${slot.error}`)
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
    // The bench is a bench, not a farm: a pool that keeps growing for every agent spends the
    // whole Cloudflare registration budget on tunnels nobody is waiting for.
    if (this.slots.size >= Math.min(MAX_SLOTS, Math.max(WARM, this.assignments.size + WARM))) return undefined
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
        // Three cold builds in a row that fail is a registration problem, not a slot problem: stop
        // and try again on the next sweep instead of spending the whole Cloudflare budget.
        let failures = 0
        for (let tries = 0; tries < 24 && !this.stopping; tries++) {
          const warm = this.all.filter((slot) => slot.status === "ready" && !slot.assigned)
          if (warm.length >= WARM) break
          // A slot another pass is already building is not this pass's work: starting it again
          // returned immediately as a "failure" and drove the pool to its stop condition.
          const idle = this.all.find((slot) => !slot.assigned && slot.status !== "ready" && !this.busy.has(slot.id))
          if (idle) {
            if (await this.startSlot(idle, false)) failures = 0
            else failures++
          } else {
            if (await this.createSlot()) failures = 0
            else failures++
          }
          if (failures >= 3) break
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

  /**
   * Assigns (or keeps) a slot for `key`.
   *
   * Each poll claims inside the lock and returns at once, so agents waiting on a cold pool wait
   * beside each other instead of in a queue: the first tunnel that comes up goes to whichever agent
   * asks next. Waiting inside the lock is what left five subagents on "working" behind one swap.
   */
  private async assign(key: string): Promise<Slot | undefined> {
    if (this.stopping) return undefined
    this.activate()
    const started = Date.now()
    const deadline = started + ASSIGN_WAIT_MS
    const cold = started + COLD_WAIT_MS

    while (!this.stopping) {
      const slot = await this.serial(async () => this.claim(key))
      if (slot) return slot
      // Only a slot that is visibly building earns the longer wait; a pool whose builds all failed
      // answers at once, so the request goes out instead of sitting here for half a minute.
      const limit = this.all.some((other) => other.status === "starting") ? cold : deadline
      if (Date.now() >= limit) return undefined
      await sleep(250)
    }

    return undefined
  }

  /** One claim: the agent's own ready slot, a warm one, or the stalest ready slot owned elsewhere. */
  private claim(key: string): Slot | undefined {
    const currentId = this.assignments.get(key)
    const current = currentId === undefined ? undefined : this.slots.get(currentId)
    if (current && current.status === "ready") {
      current.lastUsed = Date.now()
      return current
    }
    if (current) this.assignments.delete(key)

    const slot = this.takeWarm() ?? this.stale(key)
    if (!slot) {
      // A cold build can spend minutes on registration, so the caller waits outside the lock.
      this.ensureWarm()
      return undefined
    }
    slot.assigned = key
    slot.lastUsed = Date.now()
    this.assignments.set(key, slot.id)
    this.ensureWarm()
    return slot
  }

  /** The least recently used ready slot another agent owns, when the pool is at its ceiling. */
  private stale(key: string) {
    const oldest = this.all
      .filter((slot) => slot.status === "ready" && slot.assigned && slot.assigned !== key)
      .sort((a, b) => a.lastUsed - b.lastUsed)[0]
    if (!oldest) return undefined
    this.assignments.delete(oldest.assigned!)
    oldest.assigned = undefined
    return oldest
  }

  /** The proxy URL for an agent's model calls, or undefined when the pool is not in play. */
  async proxyFor(key: string): Promise<string | undefined> {
    if (!enabled()) return undefined
    const slot = await this.assign(key)
    // A slot that is not ready would answer nothing and hold the request until the provider gives
    // up, which is the shape of a subagent stuck on "working". Direct is the better failure.
    if (!slot || slot.status !== "ready") return undefined
    return `http://127.0.0.1:${slot.httpPort}`
  }

  /**
   * Swaps a failing agent onto a warm tunnel. Never waits on a registration: the swap is only worth
   * anything if the resend happens now, and a bench build in the background fills it for the next
   * failure. This used to hold the pool's lock through a registration storm, which left every other
   * agent queued behind it and stuck on "working".
   */
  async rotateFor(key: string, reason = "retry"): Promise<boolean> {
    if (!enabled()) return false
    this.activate()
    return this.serial(async () => {
      const replacement = this.takeWarm()
      if (!replacement) {
        this.record("rotate", `${key}: no warm slot yet, the resend keeps its exit (${reason})`)
        this.ensureWarm()
        return false
      }
      const currentId = this.assignments.get(key)
      const current = currentId === undefined ? undefined : this.slots.get(currentId)
      this.assignments.set(key, replacement.id)
      replacement.assigned = key
      replacement.lastUsed = Date.now()
      this.record(
        "rotate",
        `${key}: slot ${current?.id ?? "none"} ${current?.ip || "direct"} -> slot ${replacement.id} ${replacement.ip} (${reason})`,
      )
      if (current && current !== replacement) {
        current.assigned = undefined
        void this.recycle(current)
      }
      this.ensureWarm()
      return true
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

  /** Diagnostic snapshot; the settings panel renders it and the log shows the same shape. */
  snapshot() {
    return this.all.map((slot) => ({
      id: slot.id,
      status: slot.status,
      ip: slot.ip,
      v4: slot.v4,
      v6: slot.v6,
      assigned: slot.assigned ?? null,
      socks: slot.socksPort,
      http: slot.httpPort,
      endpoint: slot.endpoint,
      since: slot.since,
      attempts: slot.attempts,
      progress: slot.progress,
      error: slot.error,
    }))
  }

  /** Everything the panel needs in one answer: the switch, the bench, and what happened lately. */
  diagnostics() {
    const ready = this.all.filter((slot) => slot.status === "ready")
    return {
      enabled: enabled(),
      active: this.active,
      warm: WARM,
      busy: this.warming,
      standing: ready.filter((slot) => !slot.assigned).length,
      slots: this.snapshot(),
      events: [...this.events],
    }
  }

  /**
   * A manual "new address for everyone": every agent moves and the bench is rebuilt fresh.
   *
   * It answers at once and works in the background. Rebuilding six tunnels takes minutes, and a
   * request that answered only when the last tunnel was up timed out in the client at sixty
   * seconds, which read as a broken button.
   */
  async rotateAll() {
    if (!enabled()) return
    this.activate()
    this.record("manual", `rotate all: ${this.assignments.size} agent(s), ${this.all.length} slot(s)`)
    const agents = [...this.assignments.keys()]
    const bench = this.all.filter((slot) => !slot.assigned && slot.status === "ready")
    void (async () => {
      for (const key of agents) await this.rotateFor(key, "manual")
      for (const slot of bench) await this.serial(() => this.startSlot(slot, true))
      this.ensureWarm()
    })()
  }

  /** A manual rotate aimed at one row: its agent moves, or a warm tunnel is rebuilt in place. */
  async rotateSlot(id: number) {
    if (!enabled()) return
    this.activate()
    const slot = this.slots.get(id)
    if (!slot) return
    if (slot.assigned) {
      void this.rotateFor(slot.assigned, "manual")
      return
    }
    this.record("manual", `rebuild slot ${id} (${slot.ip || "no exit"})`)
    void this.serial(() => this.startSlot(slot, true))
  }

  /** Rebuild one tunnel in place without moving its agent. Answers at once; the rebuild runs on. */
  async restartSlot(id: number) {
    if (!enabled()) return
    this.activate()
    const slot = this.slots.get(id)
    if (!slot) return
    this.record("manual", `restart slot ${id} (${slot.ip || "no exit"})`)
    void this.serial(() => this.startSlot(slot, true))
  }

  /** Something outside the pool that the panel should show, such as a free-tier limit landing. */
  note(kind: Event["kind"], detail: string) {
    this.record(kind, detail)
  }

  private killAll() {
    this.stopping = true
    for (const slot of this.all) {
      slot.child?.kill()
      slot.child = undefined
    }
  }

  /**
   * Puts every tunnel down without ending the service, so a switch away from WARP stops spending
   * Cloudflare registrations on a pool nothing routes through. Saved profiles stay in
   * `warp-pool.json`; the bench is rebuilt from them when the pool comes back.
   */
  async deactivate() {
    if (!this.active) return
    this.active = false
    if (this.sweepTimer) clearInterval(this.sweepTimer)
    this.sweepTimer = undefined
    const agents = this.assignments.size
    this.assignments.clear()
    // Overtake the attempts in flight: every await inside a start checks its run number.
    for (const slot of this.all) slot.run++
    await Promise.allSettled(this.all.map((slot) => this.stopSlot(slot)))
    this.slots.clear()
    this.persist()
    this.record("shutdown", `pool off: ${agents} agent(s) released`)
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
export const rotateFor = (key: string, reason?: string) => pool.rotateFor(key, reason)
export const rotateAll = () => pool.rotateAll()
export const rotateSlot = (id: number) => pool.rotateSlot(id)
export const restartSlot = (id: number) => pool.restartSlot(id)
export const route = (key: string) => pool.route(key)
export const activate = () => pool.activate()

/**
 * Turns the pool on or off for the running service and answers with the state that results.
 *
 * On: the tunnels start building at once, so the panel shows real exits and the first prompt has a
 * warm one. Off: every tunnel is put down. This is what makes a mode change take effect without a
 * service restart.
 */
export async function setEnabled(on: boolean) {
  runtime = on
  if (on) pool.activate()
  else await pool.deactivate()
  return pool.diagnostics()
}
export const snapshot = () => pool.snapshot()
export const diagnostics = () => pool.diagnostics()
export const note = (kind: Event["kind"], detail: string) => pool.note(kind, detail)
export const shutdown = () => pool.shutdown()
