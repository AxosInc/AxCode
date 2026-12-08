export * as RemoteDiscord from "./discord.js"

import { call, type Connector, type Incoming } from "./connector.js"
import { split } from "./format.js"

interface Message {
  readonly id: string
  readonly content: string
  readonly author?: { readonly username?: string; readonly bot?: boolean }
}

const LIMIT = 2_000
const BASE = "https://discord.com/api/v10"

/**
 * Discord through REST polling of the allowed channels.
 *
 * A gateway connection needs identify, heartbeats, resume and sharding; reading the channel and posting a message does
 * not, and a home server with a handful of channels is better served by one request every few seconds. The first poll
 * of a channel only records where it is, so starting the bot never replays old history into the agent.
 */
export function create(options: { readonly token: string; readonly channels: readonly string[] }): Connector {
  const headers = { authorization: `Bot ${options.token}`, "content-type": "application/json" }
  const cursors = new Map<string, string>()
  return {
    type: "discord",
    limit: LIMIT,
    async poll(signal) {
      const inbound: Incoming[] = []
      for (const channel of options.channels) {
        const cursor = cursors.get(channel)
        const query = cursor === undefined ? "limit=1" : `after=${encodeURIComponent(cursor)}&limit=50`
        const response = await call({
          platform: "discord",
          operation: "read messages",
          url: `${BASE}/channels/${encodeURIComponent(channel)}/messages?${query}`,
          init: { method: "GET", headers },
          signal,
        })
        const messages = (await response.json()) as readonly Message[]
        if (cursor === undefined) {
          cursors.set(channel, messages[0]?.id ?? "")
          continue
        }
        // Discord answers newest first; a chat reads oldest first.
        for (const message of [...messages].reverse()) {
          cursors.set(channel, message.id)
          if (message.author?.bot === true || message.content.trim() === "") continue
          inbound.push({
            room: channel,
            id: message.id,
            text: message.content,
            ...(message.author?.username === undefined ? {} : { author: message.author.username }),
          })
        }
      }
      return inbound
    },
    async send(room, text, signal) {
      for (const chunk of split(text, LIMIT))
        await call({
          platform: "discord",
          operation: "send message",
          url: `${BASE}/channels/${encodeURIComponent(room)}/messages`,
          init: { method: "POST", headers, body: JSON.stringify({ content: chunk }) },
          signal,
        })
    },
  }
}
