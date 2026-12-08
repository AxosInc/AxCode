export * as RemoteConnector from "./connector.js"

/** One message a bot was addressed in. `room` is the chat or channel id the allow list checks. */
export interface Incoming {
  readonly room: string
  readonly id: string
  readonly text: string
  readonly author?: string
}

/**
 * A platform as this server uses it: ask for new messages, send one reply.
 *
 * A connector owns its own cursor, so a slow platform cannot lose the place of another, and nothing outside the
 * connector ever sees the token.
 */
export interface Connector {
  readonly type: "telegram" | "discord"
  /** The most a single message may carry. */
  readonly limit: number
  readonly poll: (signal: AbortSignal) => Promise<readonly Incoming[]>
  readonly send: (room: string, text: string, signal: AbortSignal) => Promise<void>
}

/** Milliseconds to wait after a failure: doubles from a second to a minute. */
export const backoff = (failures: number) => Math.min(60_000, 1_000 * 2 ** Math.max(0, failures - 1))

/** A failure that says which platform and status, never which token. */
export class ConnectorError extends Error {
  constructor(
    readonly platform: string,
    readonly operation: string,
    readonly status: number,
  ) {
    super(`${platform} ${operation} failed: ${status === 0 ? "network error" : `HTTP ${status}`}`)
  }
}

/**
 * `fetch` for a platform, with the token kept out of every error.
 *
 * The URL holds the credential on Telegram, so it is never echoed: a thrown error carries the platform, the operation
 * and a status, and nothing that could be copied out of a log line.
 */
export async function call(input: {
  readonly platform: string
  readonly operation: string
  readonly url: string
  readonly init: RequestInit
  readonly signal: AbortSignal
}) {
  const response = await fetch(input.url, { ...input.init, signal: input.signal }).catch(() => {
    throw new ConnectorError(input.platform, input.operation, 0)
  })
  if (!response.ok) throw new ConnectorError(input.platform, input.operation, response.status)
  return response
}
