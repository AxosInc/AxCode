export * as RemoteTelegram from "./telegram.js"

import { call, type Connector, type Incoming } from "./connector.js"
import { split } from "./format.js"

interface Update {
  readonly update_id: number
  readonly message?: {
    readonly message_id: number
    readonly chat: { readonly id: number }
    readonly from?: { readonly username?: string }
    readonly text?: string
  }
}

const LIMIT = 4_096

/**
 * Telegram through `getUpdates`, not a webhook: the server is expected to run behind a home connection with no
 * inbound route, so it asks rather than waits. The offset is the update id after the last one handled, which is also
 * how a message is acknowledged — it is never advanced before the reply is sent.
 */
export function create(options: { readonly token: string; readonly intervalMillis: number }): Connector {
  const base = `https://api.telegram.org/bot${options.token}`
  let offset: number | undefined
  return {
    type: "telegram",
    limit: LIMIT,
    async poll(signal) {
      const query = new URLSearchParams({
        timeout: String(Math.min(50, Math.max(1, Math.round(options.intervalMillis / 1_000)))),
        allowed_updates: JSON.stringify(["message"]),
      })
      if (offset !== undefined) query.set("offset", String(offset))
      const response = await call({
        platform: "telegram",
        operation: "getUpdates",
        url: `${base}/getUpdates?${query.toString()}`,
        init: { method: "GET" },
        signal,
      })
      const body = (await response.json()) as { result?: readonly Update[] }
      const inbound: Incoming[] = []
      for (const update of body.result ?? []) {
        offset = Math.max(offset ?? 0, update.update_id + 1)
        const message = update.message
        if (message?.text === undefined) continue
        inbound.push({
          room: String(message.chat.id),
          id: String(message.message_id),
          text: message.text,
          ...(message.from?.username === undefined ? {} : { author: message.from.username }),
        })
      }
      return inbound
    },
    async send(room, text, signal) {
      for (const chunk of split(text, LIMIT))
        await call({
          platform: "telegram",
          operation: "sendMessage",
          url: `${base}/sendMessage`,
          init: {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify({ chat_id: room, text: chunk, disable_web_page_preview: true }),
          },
          signal,
        })
    },
  }
}
