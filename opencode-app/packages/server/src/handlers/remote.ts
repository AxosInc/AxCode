import { Config } from "@axcode/core/config"
import { Flag } from "@axcode/core/flag"
import { Heartbeat } from "@axcode/core/heartbeat"
import { Job } from "@axcode/core/job"
import { Location } from "@axcode/core/location"
import { Session } from "@axcode/core/session"
import { Vcs } from "@axcode/core/vcs"
import { ForbiddenError, InvalidRequestError } from "@axcode/protocol/errors"
import { SessionID } from "@axcode/schema/session-id"
import { Remote } from "@axcode/schema/remote"
import { ConfigRemote } from "@axcode/schema/config/remote"
import { Global } from "@axcode/util/global"
import { Effect, Option, Schema } from "effect"
import { HttpApiBuilder } from "effect/http-api"
import { readdir, readFile, stat } from "node:fs/promises"
import path from "node:path"
import { RemoteService } from "../remote/service"
import { Api } from "../api"

/**
 * `remote.*`: the bot status and the closed command table.
 *
 * Every command is answered from the services this process already runs, so a bot can report and ask, and nothing
 * more. Anything that could write config, run a shell or create an automation is deliberately absent.
 */
export const RemoteHandler = HttpApiBuilder.group(Api, "server.remote", (handlers) =>
  Effect.gen(function* () {
    const available = () => Flag.Service.use((flags) => flags.enabled("remote"))

    return handlers
      .handle(
        "remote.status",
        Effect.fn("server.remote.status")(function* () {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const config = yield* Config.Service
          return RemoteService.status(RemoteService.fromConfig(Config.latest(yield* config.entries(), "remote")))
        }),
      )
      .handle(
        "remote.action",
        Effect.fn("server.remote.action")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          // Every other failure becomes a reply: a bot should say what went wrong, not go silent on a 500.
          return yield* perform(ctx.payload).pipe(
            Effect.catchDefect((defect) => Effect.succeed(reply(errorText(defect)))),
            Effect.catch((error) =>
              error instanceof InvalidRequestError ? Effect.fail(error) : Effect.succeed(reply(errorText(error))),
            ),
          )
        }),
      )
      .handle(
        "remote.setBot",
        Effect.fn("server.remote.setBot")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())

          const config = yield* Config.Service

          if (!config.update) return yield* Effect.die(new Error("Config updates are unavailable"))

          const payload = ctx.payload
          const settings = RemoteService.fromConfig(Config.latest(yield* config.entries(), "remote"))
          const existing = settings.bots.find((item) => item.type === payload.type)
          const typed = payload.token?.trim()

          if (payload.remove !== true && typed === "") return yield* Effect.fail(emptyToken())

          const kept = settings.bots.filter((item) => item.type !== payload.type)

          if (payload.remove === true) {
            yield* config.update({ remote: { bots: kept } }).pipe(Effect.orDie)
          } else {
            // Omitting the token keeps the stored one, so changing the allow list never drops a credential.
            const token = typed ?? existing?.token

            if (token === undefined) return yield* Effect.fail(missingToken())

            const written = bot(payload.type, token, payload.allow ?? existing?.allow ?? [])

            yield* config.update({ remote: { bots: [...kept, written] } }).pipe(Effect.orDie)
          }

          const next = RemoteService.fromConfig(Config.latest(yield* config.entries(), "remote"))

          // Apply it to the running loops now; the write alone would wait for the next server start.
          yield* RemoteService.restart(next).pipe(
            Effect.catchCause(() => Effect.logWarning("the bot settings could not be applied")),
          )

          return RemoteService.status(next)
        }),
      )
  }),
)

const perform = Effect.fn("server.remote.perform")(function* (action: Remote.Action) {
  const location = yield* Location.Service
  const sessions = yield* Session.Service

  if (action.type === "status") {
    const heartbeat = yield* Heartbeat.Service
    const [list, running, alerts] = yield* Effect.all([
      sessions.list({ limit: 200 }),
      sessions.active,
      heartbeat.status,
    ])
    return reply(
      [
        `directory ${location.directory}`,
        `sessions ${list.data.length}, running ${running.size}`,
        `alerts ${alerts.unacked}`,
      ].join("\n"),
    )
  }

  if (action.type === "sessions") {
    const list = yield* sessions.list({ limit: 10 })
    if (list.data.length === 0) return reply("No sessions here yet.")
    return reply(
      list.data
        .map((session) => {
          const state = session.time.busy !== undefined && (session.time.idle === undefined || session.time.busy > session.time.idle)
          return `${state ? "\u25b6" : "\u00b7"} ${session.id}  ${session.title ?? "(untitled)"}`
        })
        .join("\n"),
    )
  }

  if (action.type === "jobs") {
    const jobs = yield* Job.Service
    const items = yield* jobs.backgroundJobs
    const running = items.filter((item) => item.status === "running")
    if (running.length === 0) return reply("No background jobs running.")
    return reply(running.map((item) => `${item.kind}  ${item.title ?? item.sessionID}`).join("\n"))
  }

  if (action.type === "usage") {
    const list = yield* sessions.list({ limit: 50 })
    const totals = list.data.reduce(
      (sum, session) => ({
        cost: sum.cost + session.cost,
        input: sum.input + session.tokens.input,
        output: sum.output + session.tokens.output,
      }),
      { cost: 0, input: 0, output: 0 },
    )
    return reply(
      [
        `over ${list.data.length} session(s):`,
        `cost ${totals.cost.toFixed(4)}`,
        `tokens ${totals.input} in, ${totals.output} out`,
      ].join("\n"),
    )
  }

  if (action.type === "logs") {
    return reply(yield* tail())
  }

  if (action.type === "diff") {
    const vcs = yield* Vcs.Service
    const files = yield* vcs.status()
    if (files.length === 0) return reply("The working tree is clean.")
    return reply(
      files
        .slice(0, 40)
        .map((file) => `${file.status[0]!.toUpperCase()} ${file.file} (+${file.additions} -${file.deletions})`)
        .join("\n"),
    )
  }

  if (action.type === "alerts") {
    const heartbeat = yield* Heartbeat.Service
    const status = yield* heartbeat.status
    if (status.alerts.length === 0) return reply("Nothing needs attention.")
    return reply(
      status.alerts
        .slice(0, 20)
        .map((alert) => `${alert.acked ? "\u2713" : "\u25cf"} ${alert.target}: ${alert.summary}`)
        .join("\n"),
    )
  }

  if (action.type === "prompt") {
    const text = action.text.trim()
    if (text === "")
      return yield* Effect.fail(new InvalidRequestError({ message: "A prompt needs text.", field: "text" }))
    const sessionID =
      (action.sessionID === undefined ? undefined : decodeSession(action.sessionID)) ??
      (yield* sessions.create({ location: { directory: location.directory }, title: text.slice(0, 60) })).id
    yield* sessions.prompt({ sessionID, text })
    return reply(`Sent to ${sessionID}.`)
  }

  if (action.type === "wake") {
    const sessionID =
      action.sessionID === undefined
        ? (yield* sessions.list({ limit: 1 })).data[0]?.id
        : decodeSession(action.sessionID)
    if (sessionID === undefined) return reply("No session to wake. Send a prompt first.")
    yield* sessions.resume(sessionID)
    return reply(`Resumed ${sessionID}.`)
  }

  const heartbeat = yield* Heartbeat.Service
  const outcome = yield* heartbeat.check(action.id)
  return reply(`Ran ${action.id}: ${outcome.attention ? "needs attention" : "nothing to report"}.`)
})

/**
 * The last forty lines of the newest log file.
 *
 * A log line can hold a path or a prompt, so this is the tail only: enough to see what broke, not a dump of the file.
 */
const tail = Effect.fnUntraced(function* () {
  const global = yield* Global.Service
  const names = yield* Effect.tryPromise(() => readdir(global.log)).pipe(Effect.orElseSucceed(() => [] as string[]))
  const files = yield* Effect.forEach(names, (name) =>
    Effect.tryPromise(() => stat(path.join(global.log, name))).pipe(
      Effect.map((info) => ({ name, modified: info.mtimeMs })),
      Effect.orElseSucceed(() => ({ name, modified: 0 })),
    ),
  )
  const newest = files.filter((file) => file.modified > 0).sort((a, b) => b.modified - a.modified)[0]
  if (newest === undefined) return "No log files yet."
  const text = yield* Effect.tryPromise(() => readFile(path.join(global.log, newest.name), "utf8")).pipe(
    Effect.orElseSucceed(() => ""),
  )
  return text.trimEnd().split("\n").slice(-40).join("\n") || `${newest.name} is empty.`
})

const reply = (text: string): Remote.Result => ({ ok: true, text })

const errorText = (error: unknown) =>
  `That failed: ${error instanceof Error ? error.message : String((error as { _tag?: string })?._tag ?? error)}`

/** A session id from a chat is untrusted input, so it is decoded rather than branded by assertion. */
const decodeSession = (value: string) => Option.getOrUndefined(Schema.decodeUnknownOption(SessionID)(value))

const disabled = () =>
  new ForbiddenError({
    message: "The bots are off. Enable them with experimental.remote, or drop -remote from OPENCODE_FLAGS.",
  })

const emptyToken = () =>
  new InvalidRequestError({ message: "A bot token cannot be empty.", field: "token" })

const missingToken = () =>
  new InvalidRequestError({ message: "A new bot needs its token.", field: "token" })

/** A bot tagged by the platform the caller asked for, built rather than asserted into the union. */
const bot = (type: ConfigRemote.Bot["type"], token: string, allow: readonly string[]): ConfigRemote.Bot =>
  type === "telegram"
    ? new ConfigRemote.Telegram({ type: "telegram", token, allow })
    : new ConfigRemote.Discord({ type: "discord", token, allow })
