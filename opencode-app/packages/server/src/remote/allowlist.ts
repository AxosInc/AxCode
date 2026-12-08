export * as RemoteAllowlist from "./allowlist.js"

import { ConfigRemote } from "@axcode/schema/config/remote"

/**
 * Whether a chat or channel may drive this bot.
 *
 * An empty allow list refuses everything rather than allowing everything: a bot token leaks easily, and the safe
 * reading of "no list configured" is "nobody", not "whoever finds it". Telegram chat ids and Discord channel ids are
 * compared as exact strings, so a group id and a user id are never confused for one another.
 */
export function authorize(bot: ConfigRemote.Bot, id: string | number | undefined) {
  if (id === undefined) return false
  const allow = bot.allow ?? []
  if (allow.length === 0) return false
  return allow.includes(String(id).trim())
}

/** The chat or channel a bot answers in — the same field the allow list checks. */
export const room = (bot: ConfigRemote.Bot) => (bot.type === "telegram" ? "chat" : "channel")
