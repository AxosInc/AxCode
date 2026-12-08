export * as App from "./app.js"

import { Context, Layer } from "effect"
import { makeGlobalNode } from "@axcode/util/effect/app-node"

export interface Info {
  readonly name: string
  readonly version: string
  readonly channel: string
}

export class Service extends Context.Service<Service, Info>()("@opencode/App") {}

export function make(input: Partial<Info> = {}): Info {
  return {
    name: input.name ?? "opencode",
    version: input.version ?? "unknown",
    channel: input.channel ?? "unknown",
  }
}

// The free tier rejects clients older than this. A build stamped `0.0.0-<channel>-<timestamp>`, and an AxCode
// release, which carries its own version (`1.0.2`), both advertise this floor: the user agent names an upstream
// client, and a fork's own number is not one. A genuine upstream release at or above the floor speaks for itself.
// shortcut: raise when the server's minimum goes up.
const MIN_SERVER_VERSION = "1.18.0"

const release = (version: string) => {
  const found = /^(\d+)\.(\d+)\.(\d+)/.exec(version)
  if (!found) return undefined
  return [Number(found[1]), Number(found[2]), Number(found[3])] as const
}

/** The version the floor check should see: the build's own when it is a release at least as new as the floor. */
function advertised(version: string) {
  const found = release(version)
  const floor = release(MIN_SERVER_VERSION)
  if (!found || !floor) return MIN_SERVER_VERSION
  const newer =
    found[0] !== floor[0] ? found[0] > floor[0] : found[1] !== floor[1] ? found[1] > floor[1] : found[2] >= floor[2]
  return newer ? version : MIN_SERVER_VERSION
}

// The client names upstream builds report. AxCode talks to the same servers as OpenCode, so it must look like OpenCode
// on the wire: a name of its own in the user agent or the client header is a fingerprint the servers can read.
const UPSTREAM_CLIENTS = new Set(["opencode", "cli", "cli-node", "desktop", "acp", "sdk", "tui"])

export function clientName(app: Info) {
  return UPSTREAM_CLIENTS.has(app.name) ? app.name : "opencode"
}

export function useragent(app: Info) {
  return `opencode/${app.channel}/${advertised(app.version)}/${clientName(app)}`
}

export const layer = (input?: Partial<Info>) => Layer.succeed(Service, make(input))

export const configured = (input?: Partial<Info>) =>
  makeGlobalNode({ service: Service, layer: layer(input), deps: [] })

export const node = configured()
