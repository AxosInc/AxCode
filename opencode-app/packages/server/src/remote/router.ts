export * as RemoteRouter from "./router.js"

import { Remote } from "@axcode/schema/remote"

export type Command = Remote.Action | { type: "help" } | { type: "unknown"; verb: string }

/** The one place the command surface is written down, so help and parsing cannot drift apart. */
export const COMMANDS = [
  { verb: "status", usage: "server, directory, running sessions, unacknowledged alerts", sample: "status" },
  { verb: "sessions", usage: "the ten most recently updated sessions", sample: "sessions" },
  { verb: "jobs", usage: "background jobs still running", sample: "jobs" },
  { verb: "usage", usage: "cost and tokens across recent sessions", sample: "usage" },
  { verb: "logs", usage: "the tail of the newest log file", sample: "logs" },
  { verb: "diff", usage: "files changed in the working tree", sample: "diff" },
  { verb: "alerts", usage: "heartbeat alerts, newest first", sample: "alerts" },
  { verb: "prompt", usage: "ask the agent; no session id starts a new session", sample: "prompt fix the failing test" },
  { verb: "wake", usage: "resume a session, or the most recently updated one", sample: "wake" },
  { verb: "run", usage: "run one heartbeat target now", sample: "run repo" },
  { verb: "help", usage: "this list", sample: "help" },
] as const

const MAX_ARGUMENT_LENGTH = 4_000

/**
 * Turns one message into one command.
 *
 * Nothing here touches the network or the server: the prefix, the verb and the arguments are read off the text, and
 * anything unrecognised becomes `unknown` rather than being forwarded. Allow-list checks happen before this runs, so a
 * stranger never reaches the parser.
 */
export function parse(input: { readonly text: string; readonly prefix: string }): Command | undefined {
  const text = input.text.trim()
  if (text === "" || !text.startsWith(input.prefix)) return undefined
  const body = text.slice(input.prefix.length).trim()
  if (body === "") return { type: "help" }
  const [verb = "", ...rest] = body.split(/\s+/u)
  const argument = rest.join(" ").trim()
  if (argument.length > MAX_ARGUMENT_LENGTH) return { type: "unknown", verb }
  switch (verb.toLowerCase()) {
    case "status":
      return { type: "status" }
    case "sessions":
      return { type: "sessions" }
    case "jobs":
      return { type: "jobs" }
    case "usage":
      return { type: "usage" }
    case "logs":
      return { type: "logs" }
    case "diff":
      return { type: "diff" }
    case "alerts":
      return { type: "alerts" }
    case "help":
      return { type: "help" }
    case "prompt":
      if (argument === "") return { type: "unknown", verb }
      // `prompt <sessionID> <text>` targets a session; a bare `prompt <text>` starts one.
      return { type: "prompt", text: argument }
    case "wake":
      return argument === "" ? { type: "wake" } : { type: "wake", sessionID: argument }
    case "run":
      if (argument === "") return { type: "unknown", verb }
      return { type: "run", id: argument }
    default:
      return { type: "unknown", verb }
  }
}

/** The help text, built from the same table the parser follows. */
export const help = (prefix: string) =>
  [
    `${prefix}<command> — one of:`,
    ...COMMANDS.map((command) => `  ${prefix}${command.sample} — ${command.usage}`),
  ].join("\n")
