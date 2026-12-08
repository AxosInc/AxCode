export * as PanelSettings from "./settings.js"

import { ConfigPanel } from "@axcode/schema/config/panel"
import { Option, Schema } from "effect"

export const DEFAULT_HOST = "127.0.0.1"
export const DEFAULT_PORT = 4097

/** A bind on one of these answers on every interface, so it needs a PIN. */
const WILDCARD_HOSTS = ["0.0.0.0", "::", "[::]", "*", ""]

export interface Settings {
  readonly enabled: boolean
  readonly host: string
  readonly port: number
  readonly pin?: string
  readonly readOnly: boolean
  readonly directory: string
}

const decode = Schema.decodeUnknownOption(ConfigPanel.Info)

/** Reads `panel` from config, with defaults and the home directory the panel falls back to. */
export function fromConfig(raw: unknown, home: string): Settings {
  const info =
    raw === undefined
      ? new ConfigPanel.Info({})
      : raw instanceof ConfigPanel.Info
        ? raw
        : Option.getOrElse(decode(raw), () => new ConfigPanel.Info({}))
  // A blank PIN is no PIN: it would otherwise pass a truthiness check and guard nothing.
  const pin = info.pin?.trim()
  return {
    enabled: info.enabled ?? false,
    host: info.host?.trim() || DEFAULT_HOST,
    port: info.port ?? DEFAULT_PORT,
    ...(pin === undefined || pin === "" ? {} : { pin }),
    readOnly: info.readOnly ?? false,
    directory: info.directory?.trim() || home,
  }
}

export const isWildcard = (host: string) => WILDCARD_HOSTS.includes(host.trim())

/**
 * Why a listener with these settings must not start, or `undefined` when it may.
 *
 * A wildcard bind publishes the panel to the network, so it refuses to run without a PIN rather than trusting
 * whoever is on the same Wi-Fi. Loopback binds need no PIN: only this machine can reach them.
 */
export function refusal(settings: Settings): string | undefined {
  if (!settings.enabled) return "The panel is off. Set panel.enabled to start it."
  if (settings.port < 1 || settings.port > 65_535) return `Panel port must be between 1 and 65535, got ${settings.port}.`
  // A blank PIN is no PIN here too, so a wildcard bind cannot slip through with an empty string.
  const pin = settings.pin?.trim()
  if (isWildcard(settings.host) && (pin === undefined || pin === ""))
    return "The panel is bound to every interface, which needs a PIN. Set panel.pin or bind 127.0.0.1."
  if (pin !== undefined && pin !== "" && pin.length < 4)
    return "The panel PIN is too short. Use at least 4 characters."
  return undefined
}

/** The address to print and open, with IPv6 brackets. */
export const url = (settings: Settings) =>
  `http://${settings.host.includes(":") ? `[${settings.host}]` : settings.host}:${settings.port}`
