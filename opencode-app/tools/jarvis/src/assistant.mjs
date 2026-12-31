import { ConversationHistory } from "./history.mjs"

export class Assistant {
  constructor({ config, backend, history } = {}) {
    this.config = config
    this.backend = backend
    this.history = history || new ConversationHistory({ dir: config?.stateDir, maxMessages: config?.maxHistory ?? 20 })
  }

  async send(text) {
    const prompt = String(text ?? "").trim()
    if (!prompt) throw new Error("Empty prompt.")
    const prior = this.history.prior()
    const reply = await this.backend.ask(prompt, { history: prior })
    const answer = String(reply ?? "").trim()
    if (!answer) throw new Error("Backend returned an empty reply.")
    this.history.add("user", prompt)
    this.history.add("assistant", answer)
    return answer
  }

  reset() {
    this.history.clear()
    this.backend.reset?.()
  }

  priorMessages() {
    return this.history.prior()
  }

  close() {
    this.backend.close?.()
  }
}
