import { createServer, connect, type Socket } from "node:net"
import { generateKeyPairSync, randomUUID } from "node:crypto"
import { rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"

/**
 * What Cloudflare hands back when a device registers. Every field is needed to build a tunnel.
 * One profile is one device, and a device is one exit.
 */
export type Profile = {
  privateKey: string
  address: string
  address6?: string
  peerKey: string
  endpoint: string
}

const b64 = (value: string) => Buffer.from(value, "base64url").toString("base64")

/** Family-specific lookups, so an IPv6 answer can never be mistaken for an IPv4 one or the reverse. */
const V4_URL = "https://api.ipify.org"
const V6_URL = "https://api6.ipify.org"

/** A fresh WireGuard key pair. Two slots never share an identity. */
export function keyPair() {
  const { publicKey, privateKey } = generateKeyPairSync("x25519")
  const pub = publicKey.export({ format: "jwk" }).x
  const priv = privateKey.export({ format: "jwk" }).d
  if (!pub || !priv) throw new Error("Could not generate a WireGuard key pair.")
  return { publicKey: b64(pub), privateKey: b64(priv) }
}

const isoNow = () => new Date().toISOString().replace(/\.\d{3}Z$/, ".000Z")
const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

/**
 * Cloudflare rate-limits `/reg` per source address: a short burst passes, then 429 for about a
 * minute. Two levers share the load:
 *
 *  - batches: at most `batchSize` registrations at once, then a quiet `batchDelayMs`.
 *  - donor tunnels: a live slot's SOCKS5 port carries the POST, so it leaves from that slot's WARP
 *    exit and gets its own rate budget instead of stacking onto this machine's.
 */
let batchSize = 4
let batchDelayMs = 500
let batchGateUntil = 0
let batchDone = 0
let active = 0
const waiting: Array<() => void> = []
let coolUntil = 0

export function setRegisterPolicy(size: number, delayMs: number) {
  batchSize = Math.max(1, Math.floor(size))
  batchDelayMs = Math.max(0, Math.floor(delayMs))
}

async function acquire() {
  if (active >= batchSize) await new Promise<void>((resolve) => waiting.push(resolve))
  const wait = Math.max(batchGateUntil - Date.now(), coolUntil - Date.now(), 0)
  if (wait > 0) await sleep(wait)
  // No per-slot stagger any more: a registration is one POST, and tenths of a second matter to a bench
  // that has to be warm before the next request fails. Cloudflare's 429 is the only brake that counts,
  // and it is handled where it arrives.
  active++
}

function release() {
  active--
  batchDone++
  if (batchDone >= batchSize) {
    batchDone = 0
    batchGateUntil = Date.now() + batchDelayMs
  }
  waiting.shift()?.()
}

const REG_URL = "https://api.cloudflareclient.com/v0a2158/reg"
const REG_HEADERS: Record<string, string> = {
  "Content-Type": "application/json",
  "CF-Client-Version": "a-6.10-2158",
  "User-Agent": "okhttp/3.12.1",
  Accept: "application/json",
}

type RawRegistration = {
  config?: {
    interface?: { addresses?: { v4?: string; v6?: string } }
    peers?: { public_key?: string; endpoint?: { host?: string } }[]
  }
}

const curlBinary = () => (process.platform === "win32" ? "curl.exe" : "curl")

/**
 * A live tunnel lent to a registration: its SOCKS5 port carries the POST, and `release` returns it to
 * the pool the moment the POST ends. The pool holds the tunnel out of rotation while the lease is open,
 * so a swap can never take the address out from under a registration halfway through.
 */
export type DonorLease = { port: number; release: () => void }

export type DonorPicker = () => DonorLease | undefined

/** The POST direct from this machine, which is where every registration starts. */
async function postDirect(body: unknown): Promise<{ status: number; retryAfter: number; json: RawRegistration }> {
  const res = await fetch(REG_URL, {
    method: "POST",
    headers: REG_HEADERS,
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(30_000),
  })
  const json = (await res.json().catch(() => ({}))) as RawRegistration
  return { status: res.status, retryAfter: Number(res.headers.get("retry-after") ?? 0), json }
}

/** The same POST through a donor tunnel; undefined when the donor died before answering. */
async function postDonor(
  body: unknown,
  port: number,
): Promise<{ status: number; retryAfter: number; json: RawRegistration } | undefined> {
  // fetch has no SOCKS support, so the tunnelled POST is curl's job. The last stdout line is the status.
  const file = path.join(tmpdir(), `axcode-reg-${randomUUID()}.json`)
  await Bun.write(file, JSON.stringify(body))
  try {
    const child = Bun.spawn(
      [
        curlBinary(),
        "-s",
        "--max-time",
        "30",
        "--socks5-hostname",
        `127.0.0.1:${port}`,
        "-X",
        "POST",
        REG_URL,
        ...Object.entries(REG_HEADERS).flatMap(([name, value]) => ["-H", `${name}: ${value}`]),
        "--data-binary",
        `@${file}`,
        "-w",
        "\\n%{http_code}",
      ],
      { stdout: "pipe", stderr: "ignore", windowsHide: true },
    )
    const out = (await new Response(child.stdout).text()).trimEnd()
    await child.exited
    const lines = out.split("\n")
    const status = Number(lines.pop() ?? 0) || 0
    const json = (JSON.parse(lines.join("\n") || "{}") ?? {}) as RawRegistration
    if (status === 0) return undefined
    return { status, retryAfter: 0, json }
  } catch {
    return undefined
  } finally {
    void rm(file, { force: true })
  }
}

async function postRegistration(body: unknown, donor?: DonorLease) {
  try {
    if (donor) {
      const throughDonor = await postDonor(body, donor.port)
      if (throughDonor) return throughDonor
      // A donor that died between selection and POST is not a registration failure: go direct.
    }
    return await postDirect(body)
  } finally {
    donor?.release()
  }
}

async function registerOnce(donor?: DonorLease): Promise<Profile> {
  const { publicKey, privateKey } = keyPair()
  const body = {
    key: publicKey,
    install_id: "",
    fcm_token: "",
    tos: isoNow(),
    model: "PC",
    serial_number: "",
    locale: "en_US",
    type: process.platform === "win32" ? "Windows" : process.platform === "darwin" ? "macOS" : "Linux",
    warp_enabled: true,
  }
  const { status, retryAfter, json } = await postRegistration(body, donor)
  const address = json.config?.interface?.addresses?.v4 ?? ""
  const address6 = json.config?.interface?.addresses?.v6 ?? ""
  const peerKey = json.config?.peers?.[0]?.public_key ?? ""
  const endpoint = json.config?.peers?.[0]?.endpoint?.host ?? ""
  if (status !== 200 || !address || !peerKey || !endpoint) {
    if (status === 429 && retryAfter > 0) coolUntil = Math.max(coolUntil, Date.now() + retryAfter * 1_000)
    throw new Error(`Cloudflare refused the WARP registration (HTTP ${status}).`)
  }
  return { privateKey, address, address6: address6 || undefined, peerKey, endpoint }
}

/**
 * Registers a WARP device. `donor` picks a live tunnel to carry the retries; the lease it returns is
 * held until the POST ends, so the pool keeps that tunnel out of rotation for exactly as long as it is
 * carrying a registration.
 *
 * The first try always goes direct: one POST, about a third of a second. A donor tunnel carries the
 * retries, so a Cloudflare rate limit on this machine's address costs the second attempt instead of
 * the first. Spawning curl through SOCKS on every registration is what made the bench take minutes.
 */
export function register(donor?: DonorPicker): Promise<Profile> {
  return (async () => {
    await acquire()
    try {
      let lastError = "unknown"
      for (let attempt = 1; attempt <= 3; attempt++) {
        try {
          return await registerOnce(attempt === 1 ? undefined : donor?.())
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error)
          lastError = message
          if (!message.includes("429")) {
            if (attempt >= 2) throw error
            await sleep(250 * attempt)
            continue
          }
          coolUntil = Math.max(coolUntil, Date.now() + 20_000)
          if (attempt >= 3) throw new Error(message)
          await sleep(Math.max(coolUntil - Date.now(), 0))
        }
      }
      throw new Error(lastError)
    } finally {
      release()
    }
  })()
}

/**
 * wireproxy's config. SOCKS5 only: the HTTP side is a local CONNECT shim in front of this port, so
 * both protocols share one WARP session instead of opening a second one that could land elsewhere.
 */
export function wireproxyConfig(profile: Profile, socksPort: number, endpoint = profile.endpoint) {
  const address = profile.address6 ? `${profile.address}/32, ${profile.address6}/128` : `${profile.address}/32`
  return `# Generated by OpenCode. Delete to force a new registration.
[Interface]
Address = ${address}
PrivateKey = ${profile.privateKey}
DNS = 1.1.1.1
MTU = 1280

[Peer]
PublicKey = ${profile.peerKey}
Endpoint = ${endpoint}
AllowedIPs = 0.0.0.0/0, ::/0
PersistentKeepalive = 15

[Socks5]
BindAddress = 127.0.0.1:${socksPort}
`
}

/** The endpoint pool with the saved one first, duplicates removed. */
export function endpointCandidates(saved: string, pool: string[]) {
  const seen = new Set<string>()
  const out: string[] = []
  for (const endpoint of [saved, ...pool]) {
    if (!endpoint || seen.has(endpoint)) continue
    seen.add(endpoint)
    out.push(endpoint)
  }
  return out
}

/**
 * True when the tunnel answers a SOCKS5 CONNECT to Cloudflare. This is the handshake a client does,
 * not a plain TCP accept: wireproxy binds its port before the WireGuard peer is up.
 */
export function probeSocks(port: number, timeoutMs = 2_000): Promise<boolean> {
  return new Promise((resolve) => {
    const socket = connect({ host: "127.0.0.1", port })
    let done = false
    const finish = (ok: boolean) => {
      if (done) return
      done = true
      socket.destroy()
      resolve(ok)
    }
    socket.setTimeout(timeoutMs, () => finish(false))
    socket.once("error", () => finish(false))
    socket.once("close", () => finish(false))
    socket.once("connect", () => socket.write(Buffer.from([0x05, 0x01, 0x00])))
    let stage = 0
    socket.on("data", (chunk) => {
      if (stage === 0) {
        if (chunk.length < 2 || chunk[0] !== 0x05 || chunk[1] !== 0x00) return finish(false)
        stage = 1
        const host = Buffer.from("www.cloudflare.com")
        const request = Buffer.alloc(7 + host.length)
        request[0] = 0x05
        request[1] = 0x01
        request[2] = 0x00
        request[3] = 0x03
        request[4] = host.length
        host.copy(request, 5)
        request.writeUInt16BE(443, 5 + host.length)
        socket.write(request)
        return
      }
      finish(chunk.length >= 2 && chunk[0] === 0x05 && chunk[1] === 0x00)
    })
  })
}

/**
 * One address family as the internet sees it, asked through the slot's SOCKS5 port. First answer wins.
 *
 * `--socks5-hostname` hands the name to the tunnel, so the answer is the address the tunnel actually
 * egressed from and not one this machine resolved.
 */
export async function checkIp(port: number, urls: string[], timeoutSec = 8): Promise<string> {
  const lookups = urls.map(async (url) => {
    const child = Bun.spawn(
      [curlBinary(), "-s", "--max-time", String(timeoutSec), "--socks5-hostname", `127.0.0.1:${port}`, url],
      { stdout: "pipe", stderr: "ignore", windowsHide: true },
    )
    const text = (await new Response(child.stdout).text()).trim()
    await child.exited
    if (/^[0-9a-fA-F.:]+$/.test(text) && text.length >= 3) return text
    throw new Error(`${url} gave nothing`)
  })
  try {
    return await Promise.any(lookups)
  } catch {
    throw new Error("The tunnel did not answer an IP lookup.")
  }
}

/** The v4 and v6 exits of one tunnel, looked up in parallel. Either may be empty. */
export type Exit = { v4: string; v6: string }

/**
 * Both address families at once, each over a family-specific lookup so one cannot answer for the other.
 *
 * This matters because a WARP session's IPv4 is a shared Cloudflare egress while its IPv6 is the
 * session's own address. Keying tunnels on the IPv4 alone makes every slot look identical and
 * rotation hands back the address the spent allowance was already on.
 */
export async function checkExit(port: number, timeoutSec = 8): Promise<Exit> {
  const read = async (url: string) => {
    const child = Bun.spawn(
      [curlBinary(), "-s", "--max-time", String(timeoutSec), "--socks5-hostname", `127.0.0.1:${port}`, url],
      { stdout: "pipe", stderr: "ignore", windowsHide: true },
    )
    const text = (await new Response(child.stdout).text()).trim()
    await child.exited
    return /^[0-9a-fA-F.:]+$/.test(text) && text.length >= 3 ? text : ""
  }
  const [v4, v6] = await Promise.all([read(V4_URL), read(V6_URL)])
  if (!v4 && !v6) throw new Error("The tunnel did not answer an IP lookup.")
  return { v4, v6 }
}

/** A port the OS says is free right now. The gap before the tunnel binds is small; callers retry. */
export function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer()
    server.once("error", reject)
    server.listen(0, "127.0.0.1", () => {
      const address = server.address()
      if (typeof address === "string" || !address) {
        server.close()
        return reject(new Error("Could not reserve a port."))
      }
      const port = address.port
      server.close(() => resolve(port))
    })
  })
}

/**
 * Whether this local port can be bound right now.
 *
 * `freePort` asks the OS for one, which is always free; a port remembered from a previous run is not.
 * An orphaned wireproxy keeps its listener after the process that spawned it died, and a tunnel that
 * cannot bind exits before it writes anything, which reads as "no handshake" forever.
 */
export function portFree(port: number): Promise<boolean> {
  return new Promise((resolve) => {
    const server = createServer()
    server.once("error", () => resolve(false))
    server.listen(port, "127.0.0.1", () => server.close(() => resolve(true)))
  })
}

export type { Socket }
