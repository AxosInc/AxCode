import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"
import path from "node:path"

export class ConversationHistory {
  constructor({ dir, maxMessages = 20, persist = true } = {}) {
    this.dir = dir
    this.file = dir ? path.join(dir, "history.json") : undefined
    this.maxMessages = Math.max(2, maxMessages)
    this.persist = persist && Boolean(this.file)
    this.messages = []
    this.sessionId = undefined
    this.load()
  }

  load() {
    if (!this.persist || !existsSync(this.file)) return
    try {
      const data = JSON.parse(readFileSync(this.file, "utf8"))
      if (Array.isArray(data.messages)) {
        this.messages = data.messages
          .filter((m) => m && (m.role === "user" || m.role === "assistant") && typeof m.content === "string")
          .slice(-this.maxMessages)
      }
      if (typeof data.sessionId === "string") this.sessionId = data.sessionId
    } catch {
      // A corrupt history file is treated as an empty conversation.
      this.messages = []
    }
  }

  save() {
    if (!this.persist) return
    mkdirSync(this.dir, { recursive: true })
    writeFileSync(this.file, JSON.stringify({ sessionId: this.sessionId, messages: this.messages }, null, 2))
  }

  add(role, content) {
    this.messages.push({ role, content, time: Date.now() })
    if (this.messages.length > this.maxMessages) this.messages = this.messages.slice(-this.maxMessages)
    this.save()
  }

  // Messages without the trailing entry (used when the caller is about to add the user turn itself).
  prior() {
    return this.messages.map(({ role, content }) => ({ role, content }))
  }

  setSessionId(id) {
    this.sessionId = id
    this.save()
  }

  clear() {
    this.messages = []
    this.sessionId = undefined
    this.save()
  }
}
