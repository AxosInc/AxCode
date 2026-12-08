export * as PanelServer from "./server.js"

import { Effect } from "effect"
import { create } from "./routes.js"
import { refusal, url, type Settings } from "./settings.js"

/** What the last start attempt did, so `GET /api/panel` reports the truth instead of the intent. */
export interface State {
  readonly running: boolean
  readonly url?: string
  readonly error?: string
}

let state: State = { running: false }
/**
 * The PIN the running listener checks. It is separate from the started settings so rotating the PIN closes every
 * cookie immediately instead of waiting for a restart.
 */
let pin: string | undefined

export const current = () => state
export const currentPin = () => pin

/** Rotates the PIN for the live listener, if one is running. */
export const setPin = (value: string | undefined) => {
  pin = value?.trim() === "" ? undefined : value?.trim()
}

export interface Input {
  readonly settings: Settings
  /** This server's own API, which the panel reads and acts through. */
  readonly upstream: string
  readonly authorization: string
  /** Signing key for panel cookies. The server password is used, so a restart signs everyone out. */
  readonly secret: string
}

/**
 * Starts the panel listener.
 *
 * It is a separate port on purpose: the API keeps its own Basic credential and origin rules, while the panel is a
 * PIN-guarded page for a phone. A bind on every interface without a PIN is refused here as well as in the settings
 * check, so no caller can start one by accident.
 */
export const start = Effect.fn("PanelServer.start")(function* (input: Input) {
  const problem = refusal(input.settings)
  if (problem !== undefined) {
    state = { running: false, error: problem }
    return yield* Effect.succeed(undefined)
  }
  setPin(input.settings.pin)
  const handler = create({ ...input, pin: currentPin })
  const server = yield* Effect.try({
    try: () =>
      Bun.serve({
        hostname: input.settings.host,
        port: input.settings.port,
        fetch: handler,
        // The panel is a LAN page with a handful of requests; keep connections short-lived.
        idleTimeout: 30,
      }),
    catch: (error) => (error instanceof Error ? error : new Error(String(error))),
  }).pipe(
    Effect.catch((error) =>
      Effect.sync(() => {
        state = {
          running: false,
          error: `Panel could not bind ${input.settings.host}:${input.settings.port}: ${error.message}`,
        }
        return undefined
      }),
    ),
  )
  if (server === undefined) return undefined
  state = { running: true, url: url(input.settings) }
  return {
    url: state.url!,
    shutdown: Effect.sync(() => {
      void server.stop(true)
      state = { running: false }
    }),
  }
})

/** Clears the recorded state, so a stopped listener is not reported as running. */
export const reset = () => {
  state = { running: false }
  pin = undefined
}
