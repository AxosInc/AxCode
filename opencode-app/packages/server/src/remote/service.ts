export * as RemoteService from "./service.js"

import { ConfigRemote } from "@axcode/schema/config/remote"
import { Remote } from "@axcode/schema/remote"
import { Cause, Duration, Effect, Exit, Option, Schema, Scope } from "effect"
import { authorize } from "./allowlist.js"
import type { Connector, Incoming } from "./connector.js"
import { backoff } from "./connector.js"
import { create as createDiscord } from "./discord.js"
import { clip } from "./format.js"
import { help, parse } from "./router.js"
import { create as createTelegram } from "./telegram.js"

const DEFAULT_PREFIX = "!"
const DEFAULT_POLL = "5 seconds"
const MIN_POLL_MILLIS = 1_000
/** What a reply is trimmed to before it is handed to a connector, leaving room for the platform's own limits. */
const REPLY_LIMIT = 3_800

export interface Settings {
  readonly enabled: boolean
  readonly prefix: string
  readonly poll: string
  readonly pollMillis: number
  readonly bots: readonly ConfigRemote.Bot[]
}

interface BotState {
  readonly running: boolean
  readonly lastAt?: number
  readonly error?: string
}

/** Keyed by position, so two bots of the same platform keep separate state. */
const state = new Map<string, BotState>()
const key = (index: number, type: string) => `${type}:${index}`

const decode = Schema.decodeUnknownOption(ConfigRemote.Info)

/** Reads `remote` from config, with defaults. A blank prefix or a poll under a second is replaced, not honoured. */
export function fromConfig(raw: unknown): Settings {
  const info =
    raw === undefined
      ? new ConfigRemote.Info({})
      : raw instanceof ConfigRemote.Info
        ? raw
        : Option.getOrElse(decode(raw), () => new ConfigRemote.Info({}))
  const poll = info.poll?.trim() || DEFAULT_POLL
  const millis = parsePoll(poll)
  const prefix = info.prefix?.trim() || DEFAULT_PREFIX
  return {
    enabled: info.enabled ?? false,
    prefix,
    poll,
    pollMillis: millis,
    bots: info.bots ?? [],
  }
}

/** The status the API reports. Tokens are absent by construction, not by filtering. */export function status(settings: Settings): Remote.Status {
  const bots = settings.bots
    .map((bot, index): Remote.BotStatus => {
      const current = state.get(key(index, bot.type))
      return {
        type: bot.type,
        enabled: bot.enabled !== false,
        allow: bot.allow ?? [],
        running: current?.running ?? false,
        ...(current?.lastAt === undefined ? {} : { lastAt: current.lastAt }),
        ...(current?.error === undefined ? {} : { error: current.error }),
      }
    })
    .filter((bot) => bot.enabled)
  return {
    enabled: settings.enabled,
    running: [...state.values()].some((entry) => entry.running),
    prefix: settings.prefix,
    poll: settings.poll,
    bots,
  }
}

export const reset = () => state.clear()

/**
 * The inputs the running loops were started with, kept so a token written from the settings card can be applied
 * without restarting the server. `undefined` until the process starts the bots.
 */
let live: Omit<Input, "settings"> & { scope: Scope.Scope } | undefined
/** Bumped by every start, so loops from a previous start exit at their next boundary. */
let generation = 0

/** Re-reads settings into the running loops. A no-op when the bots were not started in this process. */
export const restart = (settings: Settings) =>
  live === undefined ? Effect.void : start({ ...live, settings }, live.scope)

const UNITS: Record<string, number> = {
  ms: 1,
  millisecond: 1,
  milliseconds: 1,
  s: 1_000,
  second: 1_000,
  seconds: 1_000,
  m: 60_000,
  minute: 60_000,
  minutes: 60_000,
  h: 3_600_000,
  hour: 3_600_000,
  hours: 3_600_000,
}

/** `"30 seconds"`, `"5s"`, `"1 minute"` — anything else falls back to the minimum rather than polling flat out. */
function parsePoll(value: string) {
  const match = /^(\d+(?:\.\d+)?)\s*([a-z]+)$/iu.exec(value.trim())
  if (match === null) return MIN_POLL_MILLIS
  const unit = UNITS[match[2]!.toLowerCase()]
  if (unit === undefined) return MIN_POLL_MILLIS
  return Math.max(MIN_POLL_MILLIS, Math.round(Number(match[1]) * unit))
}
export interface Input {
  readonly settings: Settings
  /** This server's own API, which the bots act through so the command table lives in one place. */
  readonly upstream: string
  readonly authorization: string
  /** The `remote` flag. Off means no poll loop starts, whatever the config says. */
  readonly flagged: boolean
}

/**
 * Starts one poll loop per configured bot.
 *
 * A bot with no token or `enabled: false` is skipped. Nothing here throws: a platform that refuses the token is
 * recorded in status and retried with a backoff, because a bot that is temporarily unreachable must not take the
 * server with it.
 */
export const start = Effect.fn("RemoteService.start")(function* (input: Input, scope: Scope.Scope) {
  state.clear()
  live = { upstream: input.upstream, authorization: input.authorization, flagged: input.flagged, scope }
  const current = ++generation
  if (!input.settings.enabled) return
  if (!input.flagged) {
    yield* Effect.logDebug("the remote config is set but the remote flag is off")
    return
  }
  for (const [index, bot] of input.settings.bots.entries()) {
    if (bot.enabled === false || bot.token.trim() === "") continue
    const connector = connectorFor(bot, input.settings.pollMillis)
    if (connector === undefined) continue
    yield* Effect.forkIn(
      loop({
        bot,
        connector,
        index,
        settings: input.settings,
        upstream: input.upstream,
        authorization: input.authorization,
        generation: current,
      }),
      scope,
    )
  }
})

function connectorFor(bot: ConfigRemote.Bot, pollMillis: number): Connector | undefined {
  if (bot.type === "telegram") return createTelegram({ token: bot.token, intervalMillis: pollMillis })
  if (bot.type === "discord") return createDiscord({ token: bot.token, channels: bot.allow ?? [] })
  return undefined
}

const loop = Effect.fnUntraced(function* (input: {
  readonly bot: ConfigRemote.Bot
  readonly connector: Connector
  readonly index: number
  readonly settings: Settings
  readonly upstream: string
  readonly authorization: string
  /** The start that forked this loop; a later start retires it. */
  readonly generation: number
}) {
  const id = key(input.index, input.bot.type)
  state.set(id, { running: true })
  let failures = 0
  while (true) {
    if (input.generation !== generation) return
    const polled = yield* Effect.exit(
      Effect.tryPromise({
        try: (signal) => input.connector.poll(signal),
        catch: (error) => (error instanceof Error ? error : new Error(String(error))),
      }),
    )
    if (Exit.isFailure(polled)) {
      if (Cause.hasInterruptsOnly(polled.cause)) return
      failures += 1
      const message = Cause.squash(polled.cause)
      state.set(id, { running: true, ...(state.get(id)?.lastAt === undefined ? {} : { lastAt: state.get(id)!.lastAt }), error: text(message) })
      yield* Effect.logWarning("remote poll failed", { bot: input.bot.type, failures, error: text(message) })
      yield* Effect.sleep(Duration.millis(backoff(failures)))
      continue
    }
    failures = 0
    if (state.get(id)?.error !== undefined) state.set(id, { running: true })
    for (const message of polled.value)
      yield* handle({ ...input, message, id }).pipe(
        Effect.catchCause((cause) =>
          Cause.hasInterruptsOnly(cause)
            ? Effect.interrupt
            : Effect.logWarning("remote reply failed", { bot: input.bot.type, error: text(Cause.squash(cause)) }),
        ),
      )
    yield* Effect.sleep(Duration.millis(input.settings.pollMillis))
  }
})

const handle = Effect.fnUntraced(function* (input: {
  readonly bot: ConfigRemote.Bot
  readonly connector: Connector
  readonly message: Incoming
  readonly settings: Settings
  readonly upstream: string
  readonly authorization: string
  readonly id: string
}) {
  // The allow list runs first: a stranger's text never reaches the parser, and gets no reply at all.
  if (!authorize(input.bot, input.message.room)) {
    yield* Effect.logDebug("remote message refused", { bot: input.bot.type, room: input.message.room })
    return
  }
  const command = parse({ text: input.message.text, prefix: input.settings.prefix })
  if (command === undefined) return
  const reply =
    command.type === "help"
      ? help(input.settings.prefix)
      : command.type === "unknown"
        ? `Unknown command "${command.verb}".\n\n${help(input.settings.prefix)}`
        : (yield* execute(input, command))
  yield* Effect.tryPromise({
    try: (signal) => input.connector.send(input.message.room, clip(reply, REPLY_LIMIT), signal),
    catch: (error) => (error instanceof Error ? error : new Error(String(error))),
  })
  state.set(input.id, { running: true, lastAt: Date.now() })
})

const execute = Effect.fnUntraced(function* (
  input: { readonly upstream: string; readonly authorization: string },
  action: Remote.Action,
) {
  const result = yield* Effect.tryPromise({
    try: async () => {
      const response = await fetch(`${input.upstream}/api/remote/action`, {
        method: "POST",
        headers: { "content-type": "application/json", authorization: input.authorization },
        body: JSON.stringify(action),
        signal: AbortSignal.timeout(30_000),
      })
      if (!response.ok) return { ok: false, text: `The server refused that: HTTP ${response.status}` }
      const decoded = Schema.decodeUnknownOption(Remote.Result)(await response.json())
      return Option.getOrElse(decoded, () => ({ ok: false, text: "The server sent a reply this bot cannot read." }))
    },
    catch: (error) => (error instanceof Error ? error : new Error(String(error))),
  }).pipe(Effect.catch((error) => Effect.succeed({ ok: false, text: text(error) })))
  return result.text
})

const text = (error: unknown) => (error instanceof Error ? error.message : String(error))
