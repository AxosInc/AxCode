export * as ConfigRemote from "./remote.js"

import { Schema } from "effect"
import { optional } from "../schema.js"

/**
 * Chat bots that speak to this server from outside it.
 *
 * A token is a bearer credential for the platform, so it lives here beside the allow list it is paired with and never
 * appears in status, logs or error text. An empty allow list means nobody: a bot that will answer a stranger is a bot
 * that will answer whoever guessed its handle.
 */
export class Telegram extends Schema.Class<Telegram>("Config.Remote.Telegram")({
  type: Schema.tag("telegram"),
  enabled: Schema.Boolean.pipe(optional).annotate({ description: "Run this bot (default: true)." }),
  token: Schema.String.annotate({
    description: "Bot token from @BotFather. It is never logged and never returned by the status route.",
  }),
  allow: Schema.String.pipe(Schema.Array, optional).annotate({
    description: "Chat ids allowed to send commands. Empty refuses every chat, including your own.",
  }),
}) {}

export class Discord extends Schema.Class<Discord>("Config.Remote.Discord")({
  type: Schema.tag("discord"),
  enabled: Schema.Boolean.pipe(optional).annotate({ description: "Run this bot (default: true)." }),
  token: Schema.String.annotate({
    description: "Bot token from the Discord developer portal. It is never logged and never returned by status.",
  }),
  allow: Schema.String.pipe(Schema.Array, optional).annotate({
    description: "Channel ids allowed to send commands. Empty refuses every channel.",
  }),
}) {}

export const Bot = Schema.Union([Telegram, Discord]).annotate({ identifier: "Config.Remote.Bot" })
export type Bot = typeof Bot.Type

export class Info extends Schema.Class<Info>("Config.Remote")({
  enabled: Schema.Boolean.pipe(optional).annotate({
    description: "Run the configured bots with the server (default: false).",
  }),
  prefix: Schema.String.pipe(optional).annotate({
    description: 'Character a message must start with to be read as a command (default: "!").',
  }),
  poll: Schema.String.pipe(optional).annotate({
    description: 'How often a bot asks the platform for new messages (default: "5 seconds").',
  }),
  bots: Bot.pipe(Schema.Array, optional).annotate({ description: "Bots to run, each with its own allow list." }),
}) {}
