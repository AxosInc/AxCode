import { appendFileSync, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs"
import { homedir } from "node:os"
import path from "node:path"
import type { Subprocess } from "bun"
import {
  checkExit,
  endpointCandidates,
  freePort,
  portFree,
  probeSocks,
  register,
  setRegisterPolicy,
  wireproxyConfig,
  type DonorLease,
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
  /** When the bench may try this slot again after a failure. */
  retryAt: number
  /** Consecutive failed starts, reset by a ready one; the stored device is dropped after two. */
  fails: number
  /** This tunnel egresses from an address another live slot already holds. Usable, worth less. */
  duplicate: boolean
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
const WARM = 6
/**
 * Exits a swap must have behind it, counted by address rather than slot.
 *
 * WARP's free egress is a small shared set per network, so four tunnels can easily be two addresses.
 * The bench depth is what an agent swaps onto; this is what a *different* address behind it is worth,
 * and a bench that only ever held one address would swap an agent onto the exit it just spent.
 */
const DISTINCT_WARM = 2
/** Slots at most: the traffic ceiling plus the warm bench, with headroom for growth. */
const MAX_SLOTS = 48
/**
 * Tunnels that may carry a registration at once.
 *
 * A donor's address is what buys a fresh device when Cloudflare rate-limits this machine, so the pool
 * holds two warm tunnels still for it. Every other tunnel stays free to move an agent, which is why a
 * registration and a swap never compete for the same one.
 */
const DONORS = 2
/** Rounds per endpoint: a cold endpoint's first handshake often times out, the second completes. */
const ENDPOINT_ROUNDS = 2
/** How long one tunnel attempt waits for a real CONNECT. Ten seconds, as asked: a dead endpoint is told apart faster. */
const HANDSHAKE_MS = 10_000
/** One device's whole endpoint pass: past this the device is the problem, not the endpoints. */
const PASS_MS = 20_000
/**
 * How long a slot that just failed waits before the bench tries it again.
 *
 * Without this the bench picks the lowest-numbered broken slot every pass, spends its whole budget on
 * it, gives up, and leaves the bench empty: the panel then reads "no warm slot yet" forever while the
 * chat keeps resending on a spent address.
 */
const FAIL_BACKOFF_MS = 20_000
/** How long an endpoint that refused a CONNECT is tried last. */
const DEAD_ENDPOINT_MS = 2 * 60 * 1000
/** After the egress runs out of new addresses, how long the bench stops registering more devices. */
const GROW_PAUSE_MS = 5 * 60 * 1000
/** How long a swap waits for the bench to produce a tunnel before it lets the resend keep its exit. */
const ROTATE_WAIT_MS = 10_000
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
/** A free-allowance exit is assumed spent this long; the provider's reset window is around an hour. */
const FREE_LIMIT_BURN_MS = 60 * 60 * 1000
/** An exit that failed for a non-limit reason stays out of rotation for a short cooldown. */
const EXIT_COOLDOWN_MS = 2 * 60 * 1000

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
  /** Exits known to be spent or cooling down, by IP, with the time they may be used again. */
  private burned = new Map<string, number>()

  get all(): Slot[] {
    return [...this.slots.values()].sort((a, b) => a.id - b.id)
  }

  /** Runs `work` one at a time, so two finishing starts cannot take the same exit. */
  private serial<T>(work: () => Promise<T>): Promise<T> {
    const next = this.lock.then(work, work)
    this.lock = next.catch(() => undefined)
    return next
  }

  /** Whether this exit is spent/cooling and must not sit on the warm bench or be handed to an agent. */
  private isBurned(ip: string) {
    const until = this.burned.get(ip)
    if (until === undefined) return false
    if (until <= Date.now()) {
      this.burned.delete(ip)
      return false
    }
    return true
  }

  /** Keeps an exit out of rotation for `ms`; called when a limit lands so warm slots stop carrying it. */
  private burn(ip: string, ms: number) {
    if (!ip) return
    const until = Date.now() + ms
    if ((this.burned.get(ip) ?? 0) < until) this.burned.set(ip, until)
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
    // Cloudflare counts registrations per source address, and the first try is always direct, so a
    // batch is a short burst rather than a queue: six at a time, half a second apart. A 429 falls back
    // to a donor tunnel, which spends that tunnel's budget instead.
    setRegisterPolicy(6, 500)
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
      retryAt: 0,
      fails: 0,
      duplicate: false,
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

  /** Slots lent to a registration right now, by slot id, with how many registrations each carries. */
  private donors = new Map<number, number>()

  /** A tunnel carrying a registration stays where it is: no swap, no rebuild, no manual rotate. */
  private leased(slot: Slot) {
    return this.donors.has(slot.id)
  }

  /**
   * One warm tunnel for a registration POST, held out of rotation until the POST ends.
   *
   * Only an unassigned tunnel is lent: an agent's own exit must never move mid-request. Two are lent at
   * once, because Cloudflare's own rate limit is the only thing a donor buys and a third would just
   * empty the bench a swap needs.
   */
  private donorLease(slot: Slot): DonorLease | undefined {
    if (this.donors.size >= DONORS) return undefined
    const ready = this.all.filter(
      (other) =>
        other.id !== slot.id && other.status === "ready" && other.ip && !other.assigned && !this.leased(other),
    )
    if (!ready.length) return undefined
    const donor = ready[slot.id % ready.length]!
    this.donors.set(donor.id, 1)
    return {
      port: donor.socksPort,
      release: () => {
        this.donors.delete(donor.id)
      },
    }
  }

  private async allocPorts(slot: Slot) {
    // A saved port is only reusable if nothing holds it. An orphaned wireproxy from a previous run
    // keeps its listener alive, and the new tunnel then cannot bind: it exits before writing a log
    // line, the slot retries the same port on every sweep, and the pool reads as permanently broken.
    if (slot.socksPort && slot.httpPort && (await portFree(slot.socksPort)) && (await portFree(slot.httpPort)))
      return
    slot.socksPort = 0
    slot.httpPort = 0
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
    // Append per chunk instead of a stream writer: on Windows a writer that is never flushed left the
    // slot logs at zero bytes, which is the one artefact that explains a tunnel that never came up.
    const pump = async (stream: ReadableStream<Uint8Array> | null) => {
      if (!stream) return
      for await (const chunk of stream) {
        try {
          appendFileSync(log, chunk)
        } catch {
          // A log that cannot be written must never stop a tunnel.
        }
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

  /**
   * Why a tunnel that never answered looks the way it does, read from wireproxy's own log.
   *
   * The three cases are told apart by what the tunnel wrote before it gave up: nothing means it never
   * got as far as binding its port, initiations without responses mean the endpoint is not answering,
   * and a completed handshake means the device is being throttled rather than the network being wrong.
   */
  private diagnose(slot: Slot, endpoint: string) {
    let log = ""
    try {
      log = readFileSync(path.join(dataDir(), `warp-slot-${slot.id}.log`), "utf8")
    } catch {
      log = ""
    }
    if (!log.trim()) return `no tunnel output on ${endpoint}: its local port could not be bound`
    if (log.includes("Received handshake response"))
      return `${endpoint} handshook but carried no traffic: the device is being throttled`
    if (log.includes("Sending handshake initiation")) return `${endpoint} never answered the WireGuard handshake`
    return `${endpoint} started the tunnel and stayed silent`
  }

  /**
   * Whether this attempt's tunnel ever exchanged a WireGuard packet, read from wireproxy's own log.
   *
   * An endpoint that never answers at all and a device Cloudflare dropped look identical from the
   * SOCKS side; this is the one place they can be told apart, and it decides whether the endpoint is
   * marked dead for everyone or only this device is replaced.
   */
  private exchanged(slot: Slot) {
    try {
      const log = readFileSync(path.join(dataDir(), `warp-slot-${slot.id}.log`), "utf8")
      return log.includes("Received handshake response") || log.includes("Sending keepalive packet")
    } catch {
      return false
    }
  }

  private async ensureHttp(slot: Slot) {
    if (slot.shim) return
    slot.shim = await startConnectProxy(slot.httpPort, slot.socksPort)
  }

  /**
   * Endpoint order for one slot: addresses no live slot holds first, then the rest, with endpoints that
   * just failed a handshake last.
   *
   * An endpoint that refuses a CONNECT costs a full {@link HANDSHAKE_MS} before the slot gives up, so
   * the one thing this order must not do is spend a slot's whole attempt budget on dead endpoints in
   * the order they happen to be listed.
   */
  private rank(pool: string[], slot: Slot) {
    const taken = this.otherIps(slot)
    const used = new Set(
      this.all
        .filter((other) => other.id !== slot.id && other.endpoint && other.status !== "idle" && other.status !== "error")
        .map((other) => other.endpoint),
    )
    const fresh = (endpoint: string) => !used.has(endpoint)
    const alive = (endpoint: string) => (this.dead.get(endpoint) ?? 0) <= Date.now()
    return [
      ...pool.filter((endpoint) => alive(endpoint) && fresh(endpoint) && !taken.has(this.cachedIp(endpoint) ?? "")),
      ...pool.filter((endpoint) => alive(endpoint) && fresh(endpoint)),
      ...pool.filter((endpoint) => alive(endpoint) && !taken.has(this.cachedIp(endpoint) ?? "")),
      ...pool.filter(alive),
      ...pool.filter((endpoint) => !alive(endpoint)),
    ]
  }

  /** One attempt: spawn the tunnel, wait for a real CONNECT, read both exits. Leaves `slot.error` set. */
  private async handshake(slot: Slot, profile: Profile, endpoint: string, run: number): Promise<Exit | undefined> {
    try {
      this.spawnWireproxy(slot, wireproxyConfig(profile, slot.socksPort, endpoint), run)
      if (!(await this.waitUp(slot, run))) {
        // Why, not just that: the log says whether the tunnel never bound, the endpoint never answered,
        // or the device was throttled. The panel shows this line, so a retry is never blind.
        slot.error = `No handshake within ${Math.round(HANDSHAKE_MS / 1000)}s: ${this.diagnose(slot, endpoint)}.`
        return undefined
      }
      return await checkExit(slot.socksPort)
    } catch (error) {
      slot.error = error instanceof Error ? error.message : String(error)
      return undefined
    }
  }

  /**
   * Brings one slot up. Reuses the stored device unless `rotate` asks for a fresh one.
   *
   * `avoid` is the endpoint this slot was last on, tried last so a rebuilt tunnel lands on a different
   * address: the exit follows the endpoint, and a rebuild that reconnects to the same one changes
   * nothing for the allowance that just ran out.
   */
  private async startSlot(slot: Slot, avoid?: string): Promise<boolean> {
    if (this.busy.has(slot.id)) return slot.status === "ready"
    this.busy.add(slot.id)
    // Bumping the run is what stops an attempt that was overtaken: every await after this checks it.
    const run = ++slot.run
    const live = () => slot.run === run && !this.stopping
    try {
      await this.stopSlot(slot)
      this.claims.delete(slot.id)
      this.donors.delete(slot.id)
      slot.ip = ""
      slot.v4 = ""
      slot.v6 = ""
      slot.error = ""
      slot.attempts = 0
      slot.status = "starting"
      slot.progress = "reserving ports"
      await this.allocPorts(slot)
      let problem = ""
      const reused = slot.profile !== undefined

      // Two passes: the saved device first, then a fresh registration. A device Cloudflare stopped
      // answering fails on every endpoint, and waiting for the next sweep to notice costs minutes that
      // a registration costs a third of a second to save.
      for (let pass = 0; pass < 2; pass++) {
        if (!live()) return false
        if (pass === 1) slot.profile = undefined
        let profile = slot.profile
        const ranked = this.rank(endpointCandidates(profile?.endpoint ?? "", ENDPOINTS), slot)
        const order = avoid
          ? [...ranked.filter((one) => one !== avoid), ...ranked.filter((one) => one === avoid)]
          : ranked
        const deadline = Date.now() + PASS_MS
        slot.attempts = 0
        let stop = false

        for (const endpoint of order) {
          for (let round = 0; round < ENDPOINT_ROUNDS; round++) {
            if (!live()) return false
            if (Date.now() > deadline) {
              problem = problem || `No handshake on any endpoint within ${Math.round(PASS_MS / 1000)}s.`
              stop = true
              break
            }
            slot.attempts++
            slot.endpoint = endpoint
            slot.progress = `attempt ${slot.attempts} · ${endpoint}`
            if (!profile) {
              try {
                profile = await register(() => this.donorLease(slot))
              } catch (error) {
                problem = error instanceof Error ? error.message : String(error)
                slot.error = problem
                stop = true
                break
              }
              if (!live()) return false
              slot.profile = profile
              this.persist()
            }

            const started = Date.now()
            const exit = await this.handshake(slot, profile, endpoint, run)
            if (!exit) {
              problem = slot.error || "The tunnel never came up."
              // Only an endpoint that never exchanged a WireGuard packet is refusing: blaming it when
              // the device is at fault poisons endpoints that work for every other slot. A tunnel that
              // did exchange one is being rate-limited or is slow, so that endpoint gets the second round.
              // A tunnel another slot is already carrying traffic through proves the endpoint answers,
              // so this one's silence is its device's problem and the endpoint keeps its place.
              const talked = this.exchanged(slot)
              const carried = this.all.some(
                (other) => other.id !== slot.id && other.endpoint === endpoint && other.status === "ready",
              )
              if (!talked && !carried) this.dead.set(endpoint, Date.now() + DEAD_ENDPOINT_MS)
              await this.stopSlot(slot)
              if (!live()) return false
              if (!talked) break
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
            this.dead.delete(endpoint)
            // An exit that just ran out of allowance is not a warm slot: testing it only discovers the
            // same limit again. Skip it and let the next endpoint/device produce an unspent address.
            if (this.isBurned(identity)) {
              problem = `the new exit ${identity} is still rate-limited`
              slot.error = problem
              await this.stopSlot(slot)
              continue
            }
            // A shared exit still carries traffic, and refusing it starved the bench: WARP's free
            // egress is a handful of addresses per network, so the sixth tunnel always duplicates one
            // of the first five. Keep the tunnel, mark it, and let the swap prefer a different address.
            const duplicate = this.otherIps(slot).has(identity)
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
            slot.duplicate = duplicate
            slot.fails = 0
            slot.retryAt = 0
            this.persist()
            this.record(
              "ready",
              `slot ${slot.id} ${identity} in ${Date.now() - started}ms${duplicate ? " (shared exit)" : ""}`,
            )
            return true
          }
          if (stop) break
        }
        // No saved device to replace means the second pass would repeat this one exactly.
        if (!reused) break
      }

      await this.stopSlot(slot)
      slot.status = "error"
      slot.progress = ""
      slot.error = problem || "The WARP tunnel never came up."
      slot.fails++
      slot.retryAt = Date.now() + FAIL_BACKOFF_MS
      this.record("failed", `slot ${slot.id}: ${slot.error}`)
      return false
    } catch (error) {
      await this.stopSlot(slot)
      slot.status = "error"
      slot.progress = ""
      slot.error = error instanceof Error ? error.message : String(error)
      slot.fails++
      slot.retryAt = Date.now() + FAIL_BACKOFF_MS
      this.record("failed", `slot ${slot.id}: ${slot.error}`)
      return false
    } finally {
      this.busy.delete(slot.id)
    }
  }

  private cachedIps = new Map<string, { ip: string; at: number }>()

  /** Endpoints that just failed a handshake, and when the pool may try them again. */
  private dead = new Map<string, number>()

  /** No new devices are registered before this, once the egress answered only addresses the bench holds. */
  private growPauseUntil = 0

  private cachedIp(endpoint: string) {
    const entry = this.cachedIps.get(endpoint)
    if (!entry || Date.now() - entry.at > 30 * 60 * 1000) return undefined
    return entry.ip
  }

  private rememberIp(endpoint: string, ip: string) {
    this.cachedIps.set(endpoint, { ip, at: Date.now() })
  }

  /** A ready slot nobody owns, and nobody is carrying a registration on. */
  private takeWarm(avoid?: string): Slot | undefined {
    const warm = this.all.filter(
      (slot) => slot.status === "ready" && !slot.assigned && slot.ip && !this.leased(slot) && !this.isBurned(slot.ip),
    )
    // A swap onto the address the agent just spent is not a swap: try a different one first.
    warm.sort(
      (a, b) => Number(a.ip === avoid) - Number(b.ip === avoid) || a.lastUsed - b.lastUsed,
    )
    return warm[0]
  }

  private warmSlots() {
    return this.all.filter(
      (slot) => slot.status === "ready" && !slot.assigned && slot.ip && !this.leased(slot) && !this.isBurned(slot.ip),
    )
  }

  private distinctWarm() {
    return new Set(this.warmSlots().map((slot) => slot.ip)).size
  }

  /** The bench is deep enough when it holds WARM tunnels covering DISTINCT_WARM addresses. */
  private benchFull() {
    return this.warmSlots().length >= WARM && this.distinctWarm() >= DISTINCT_WARM
  }

  /** A new slot record to build, or undefined at the ceiling. */
  private addSlot(): Slot | undefined {
    // The bench is a bench, not a farm: a pool that keeps growing for every agent spends the whole
    // Cloudflare registration budget on tunnels nobody is waiting for. Past this the pool shares
    // exits the way `stale` does, which is all a small WARP egress can offer anyway.
    const ceiling = Math.min(MAX_SLOTS, Math.max(WARM + 2, Math.min(this.assignments.size + WARM, WARM * 3)))
    if (this.slots.size >= ceiling) return undefined
    const slot = this.makeSlot(this.nextId++)
    this.slots.set(slot.id, slot)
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

  /** Keeps the bench stocked, growing the pool only as far as it needs to. */
  private ensureWarm() {
    if (this.warming || this.stopping || !this.active) return
    this.warming = true
    void (async () => {
      try {
        // A warm slot whose exit was marked spent (a limit landed on that address) is recycled in the
        // background at once, so the bench only ever holds addresses that still have allowance.
        for (const slot of this.all) {
          if (
            slot.status === "ready" &&
            !slot.assigned &&
            slot.ip &&
            !this.leased(slot) &&
            !this.busy.has(slot.id) &&
            this.isBurned(slot.ip)
          ) {
            this.record("recycle", `slot ${slot.id}: exit ${slot.ip} is spent, refreshing the bench`)
            void this.recycle(slot)
          }
        }
        let failures = 0
        let duplicates = 0
        const touched = new Set<number>()
        // Three tunnels at a time, and a pass never touches a slot twice: a bench of four is warm about
        // a second and a half after activation instead of six, and one dead slot can no longer eat the
        // whole pass before the others are even tried.
        while (!this.stopping && failures < 6) {
          if (this.benchFull()) break
          // Three builds in a row that all landed on an address the bench already holds means the
          // egress has no new address to give right now: stop registering for a while.
          if (duplicates >= 3) {
            this.growPauseUntil = Date.now() + GROW_PAUSE_MS
            break
          }
          const batch: { slot: Slot; fresh: boolean }[] = []
          while (batch.length < 3) {
            const now = Date.now()
            const idle = this.all.find(
              (slot) =>
                !slot.assigned &&
                slot.status !== "ready" &&
                !this.busy.has(slot.id) &&
                !touched.has(slot.id) &&
                slot.retryAt <= now,
            )
            const fresh = !idle && now >= this.growPauseUntil
            const slot = idle ?? (fresh ? this.addSlot() : undefined)
            if (!slot) break
            touched.add(slot.id)
            batch.push({ slot, fresh })
          }
          if (!batch.length) break
          const results = await Promise.allSettled(batch.map((entry) => this.startSlot(entry.slot)))
          for (let index = 0; index < batch.length; index++) {
            const entry = batch[index]!
            const result = results[index]!
            if (result.status !== "fulfilled" || !result.value) {
              failures++
              // A record that just failed has no saved device worth keeping: drop it, not just the tunnel.
              if (entry.fresh) this.slots.delete(entry.slot.id)
              continue
            }
            failures = 0
            duplicates = entry.slot.duplicate ? duplicates + 1 : 0
            if (!entry.slot.duplicate) this.growPauseUntil = 0
          }
        }
      } finally {
        this.warming = false
      }
    })()
  }

  /** Fresh device, same ports: puts a spent slot back on the warm bench with a new address. */
  private async recycle(slot: Slot) {
    if (this.stopping) return
    slot.assigned = undefined
    slot.status = "starting"
    // A new device is what produces a new exit: moving the same device to another endpoint answered
    // the same address every time it was measured. The endpoint it just used still goes last, so a
    // rebuild at least does not reconnect to the tunnel that just ran out.
    for (let tries = 0; tries < 4 && !this.stopping; tries++) {
      slot.profile = undefined
      if (await this.startSlot(slot, slot.endpoint)) {
        this.ensureWarm()
        return
      }
      await sleep(1_000 * (tries + 1))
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
  private stale(key: string, avoid?: string) {
    const oldest = this.all
      .filter(
        (slot) =>
          slot.status === "ready" &&
          slot.assigned &&
          slot.assigned !== key &&
          !this.leased(slot) &&
          !this.isBurned(slot.ip),
      )
      .sort((a, b) => Number(a.ip === avoid) - Number(b.ip === avoid) || a.lastUsed - b.lastUsed)[0]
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
   * Swaps a failing agent onto a warm tunnel. Waits a little for the bench when it is empty, because
   * a swap is only worth anything if it lands before the resend. The wait is bounded and happens
   * outside the pool lock, so a registration storm cannot leave other agents queued behind it.
   */
  async rotateFor(key: string, reason = "retry"): Promise<boolean> {
    if (!enabled()) return false
    this.activate()
    const currentId = this.assignments.get(key)
    const current = currentId === undefined ? undefined : this.slots.get(currentId)
    const swap = () =>
      this.serial(async () => {
        // The failing exit is marked before picking a replacement, so a warm slot that happens to share
        // the same address cannot be chosen as if it were a fresh one.
        if (current?.ip) {
          const limit = reason.toLowerCase().includes("limit")
          this.burn(current.ip, limit ? FREE_LIMIT_BURN_MS : EXIT_COOLDOWN_MS)
        }
        // Warm bench first, preferring an address the agent did not just spend. At the ceiling there
        // is no bench, so take the agent that used its exit longest ago: sharing is what a five-address
        // WARP egress does when eight agents want one each. The other agent re-claims on its next call.
        const replacement = this.takeWarm(current?.ip) ?? this.stale(key, current?.ip) ?? this.takeWarm()
        if (!replacement) {
          this.ensureWarm()
          return false
        }
        this.assignments.set(key, replacement.id)
        replacement.assigned = key
        replacement.lastUsed = Date.now()
        this.record(
          "rotate",
          `${key}: slot ${current?.id ?? "none"} ${current?.ip || "direct"} -> slot ${replacement.id} ${replacement.ip} (${reason})`,
        )
        if (current?.ip) this.spentFor(key).add(current.ip)
        if (current && current !== replacement) {
          current.assigned = undefined
          void this.recycle(current)
        }
        this.ensureWarm()
        return true
      })

    if (await swap()) return true
    const deadline = Date.now() + ROTATE_WAIT_MS
    while (Date.now() < deadline && !this.stopping) {
      await sleep(250)
      if (await swap()) return true
    }
    // No bench at all, which happens under a burst: eight agents hit the limit faster than tunnels can
    // be built. Rebuilding this agent's own slot in place needs no free slot and no bench, and it answers
    // in about two seconds, so the resend still leaves from a different address.
    if (current && (await this.rebuildFor(key, current))) return true
    this.record("rotate", `${key}: no warm slot yet, the resend keeps its exit (${reason})`)
    this.ensureWarm()
    return false
  }

  /** Fresh device on the agent's own slot, waited for. The swap of last resort. */
  private async rebuildFor(key: string, slot: Slot): Promise<boolean> {
    const spent = slot.ip
    if (spent) this.burn(spent, FREE_LIMIT_BURN_MS)
    slot.profile = undefined
    if (!(await this.startSlot(slot, slot.endpoint))) return false
    if (slot.status !== "ready") return false
    if (spent) this.spentFor(key).add(spent)
    this.assignments.set(key, slot.id)
    slot.assigned = key
    slot.lastUsed = Date.now()
    this.record("rotate", `${key}: slot ${slot.id} ${spent || "direct"} -> ${slot.ip} (rebuilt in place)`)
    this.ensureWarm()
    return true
  }

  /** The addresses an agent has already been charged on, for telling "no exit left" from "not yet". */
  private spent = new Map<string, Set<string>>()

  private spentFor(key: string) {
    const set = this.spent.get(key)
    if (set) return set
    const created = new Set<string>()
    this.spent.set(key, created)
    return created
  }

  /** Every address the pool can offer this agent has already been spent on it: rotating cannot clear the limit. */
  exhausted(key: string) {
    const spent = this.spent.get(key)
    if (!spent?.size) return false
    // A rebuild in flight is an address about to exist again; calling that exhausted ends a turn that
    // would have cleared on the next attempt.
    if (this.all.some((slot) => slot.status === "starting")) return false
    const addresses = new Set(
      this.all
        .filter((slot) => slot.status === "ready" && slot.ip && !this.isBurned(slot.ip))
        .map((slot) => slot.ip),
    )
    if (!addresses.size) return this.all.some((slot) => slot.status === "ready" && slot.ip)
    for (const address of addresses) if (!spent.has(address)) return false
    return true
  }

  /** A fetch that sends each model call through the agent's slot. Resolved per call, not per request. */
  route(key: string): typeof globalThis.fetch | undefined {
    if (!enabled()) return undefined
    const routed: typeof globalThis.fetch = async (input, init) => {
      const proxy = await this.proxyFor(key).catch(() => undefined)
      const options = proxy ? ({ ...init, proxy } as RequestInit & { proxy: string }) : init
      const response = await fetch(input, options)
      // An address that still answers is not spent: forget the agent's spent list so the next limit
      // has every exit to try again rather than giving up on the last rotation's leftovers.
      if (response.ok) this.spent.delete(key)
      return response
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
      duplicate: slot.duplicate,
    }))
  }

  /** Everything the panel needs in one answer: the switch, the bench, and what happened lately. */
  diagnostics() {
    return {
      enabled: enabled(),
      active: this.active,
      warm: WARM,
      distinctWarm: DISTINCT_WARM,
      standing: this.warmSlots().length,
      distinct: this.distinctWarm(),
      busy: this.warming,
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
    const bench = this.all.filter((slot) => !slot.assigned && slot.status === "ready" && !this.leased(slot))
    void (async () => {
      for (const key of agents) await this.rotateFor(key, "manual")
      for (const slot of bench) await this.serial(() => this.startSlot(slot, slot.endpoint))
      this.ensureWarm()
    })()
  }

  /** A manual rotate aimed at one row: its agent moves, or a warm tunnel is rebuilt in place. */
  async rotateSlot(id: number) {
    if (!enabled()) return
    this.activate()
    const slot = this.slots.get(id)
    if (!slot) return
    if (this.leased(slot)) {
      this.record("manual", `slot ${id} is carrying a registration: left alone`)
      return
    }
    if (slot.assigned) {
      void this.rotateFor(slot.assigned, "manual")
      return
    }
    this.record("manual", `rebuild slot ${id} (${slot.ip || "no exit"})`)
    void this.serial(() => this.startSlot(slot, slot.endpoint))
  }

  /** Rebuild one tunnel in place without moving its agent. Answers at once; the rebuild runs on. */
  async restartSlot(id: number) {
    if (!enabled()) return
    this.activate()
    const slot = this.slots.get(id)
    if (!slot) return
    if (this.leased(slot)) {
      this.record("manual", `slot ${id} is carrying a registration: left alone`)
      return
    }
    this.record("manual", `restart slot ${id} (${slot.ip || "no exit"})`)
    void this.serial(() => this.startSlot(slot, slot.endpoint))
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
    this.donors.clear()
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
export const exhausted = (key: string) => pool.exhausted(key)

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
