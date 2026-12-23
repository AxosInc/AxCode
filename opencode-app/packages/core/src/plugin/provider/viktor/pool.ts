import { randomUUID } from "node:crypto"
import { chmodSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs"
import { homedir } from "node:os"
import { dirname, join } from "node:path"

export type ViktorAccount = {
  id: string
  email: string
  /** Viktor app session JWT (cookie token_*). */
  token: string
  userId: string
  depleted: boolean
  source: "provisioned" | "manual"
  createdAt: number
  lastUsed: number
}

export type ViktorSession = {
  accountId: string
  threadId?: string
  /** Number of non-system AxCode messages represented by threadId, including the assistant reply. */
  sent: number
  model?: string
  updatedAt: number
}

export type PoolState = {
  version: 1
  accounts: ViktorAccount[]
  sessions: Record<string, ViktorSession>
}

export type ProvisionedAccount = {
  email: string
  token: string
  userId: string
}

export type Provisioner = () => Promise<ProvisionedAccount>

const empty = (): PoolState => ({ version: 1, accounts: [], sessions: {} })

export function poolPath() {
  if (process.env.AXCODE_VIKTOR_POOL) return process.env.AXCODE_VIKTOR_POOL
  const root = process.env.XDG_CONFIG_HOME || join(homedir(), ".config")
  return join(root, "axcode", "viktor-pool.json")
}

export class ViktorPool {
  private state: PoolState
  private provisioning?: Promise<ViktorAccount>
  private readonly path: string
  private readonly provisioner?: Provisioner

  constructor(input: { path?: string; provisioner?: Provisioner } = {}) {
    this.path = input.path ?? poolPath()
    this.provisioner = input.provisioner
    this.state = this.load()
  }

  snapshot() {
    return this.state
  }

  accounts() {
    return this.state.accounts
  }

  addManual(input: ProvisionedAccount) {
    const existing = this.state.accounts.find((account) => account.token === input.token)
    if (existing) {
      existing.email = input.email || existing.email
      existing.userId = input.userId || existing.userId
      existing.depleted = false
      this.save()
      return existing
    }
    return this.upsert(input, "manual")
  }

  removeManual() {
    this.state.accounts = this.state.accounts.filter((account) => account.source !== "manual")
    this.dropOrphanSessions()
    this.save()
  }

  /** Starts provisioning in the background when no healthy account exists. */
  warm() {
    if (!this.provisioner || this.provisioning || this.pickAnyHealthy()) return
    void this.provision().catch(() => undefined)
  }

  /** Returns the account assigned to a session, rotating or provisioning when its account is exhausted. */
  async acquire(input: { sessionKey?: string; model: string; auxiliary?: boolean }) {
    const sessionKey = input.sessionKey
    if (sessionKey && !input.auxiliary) {
      const existing = this.state.sessions[sessionKey]
      const account = existing ? this.healthy(existing.accountId) : undefined
      if (existing && account) {
        account.lastUsed = Date.now()
        return { account, session: existing, reinject: false }
      }
    }
    const preferred = sessionKey && !input.auxiliary ? this.pickUnassigned(sessionKey) : undefined
    const account =
      preferred ??
      (input.auxiliary ? this.pickAnyHealthy() ?? (await this.provisionOrShare()) : await this.provisionOrShare()) ??
      this.pickAnyHealthy()
    if (!account) throw new Error("No Viktor account is available. Connect a Viktor session token or enable account provisioning.")
    account.lastUsed = Date.now()
    if (!sessionKey || input.auxiliary) return { account, session: undefined, reinject: false }
    const session: ViktorSession = { accountId: account.id, sent: 0, updatedAt: Date.now() }
    this.state.sessions[sessionKey] = session
    this.save()
    return { account, session, reinject: true }
  }

  noteThread(sessionKey: string, update: { threadId?: string; sent?: number; model?: string }) {
    const session = this.state.sessions[sessionKey]
    if (!session) return
    if (update.threadId !== undefined) session.threadId = update.threadId
    if (update.sent !== undefined) session.sent = update.sent
    if (update.model !== undefined) session.model = update.model
    session.updatedAt = Date.now()
    this.save()
  }

  /** Marks an account exhausted (credits or auth failure) so the next call rotates to a fresh one. */
  markDepleted(accountId: string) {
    const account = this.healthy(accountId)
    if (!account) return
    account.depleted = true
    this.dropOrphanSessions()
    this.save()
  }

  private healthy(accountId: string) {
    const account = this.state.accounts.find((item) => item.id === accountId)
    return account && !account.depleted ? account : undefined
  }

  private pickUnassigned(sessionKey: string) {
    const assigned = new Set(
      Object.entries(this.state.sessions)
        .filter(([key]) => key !== sessionKey)
        .map(([, session]) => session.accountId),
    )
    return this.state.accounts
      .filter((account) => !account.depleted && !assigned.has(account.id))
      .sort((a, b) => a.lastUsed - b.lastUsed)[0]
  }

  private pickAnyHealthy() {
    return this.state.accounts
      .filter((account) => !account.depleted)
      .sort((a, b) => a.lastUsed - b.lastUsed)[0]
  }

  private async provisionOrShare() {
    if (this.provisioner) {
      const created = await this.provision()
      if (created) return created
    }
    return undefined
  }

  private provision() {
    if (!this.provisioner) return Promise.resolve(undefined)
    if (!this.provisioning) {
      const run = this.provisioner()
      this.provisioning = run
        .then((account) => this.upsert(account, "provisioned"))
        .finally(() => {
          this.provisioning = undefined
        })
    }
    return this.provisioning
  }

  private upsert(input: ProvisionedAccount, source: ViktorAccount["source"]) {
    const now = Date.now()
    const account: ViktorAccount = {
      id: randomUUID(),
      depleted: false,
      source,
      createdAt: now,
      lastUsed: now,
      ...input,
    }
    this.state.accounts.push(account)
    this.save()
    return account
  }

  private dropOrphanSessions() {
    for (const [key, session] of Object.entries(this.state.sessions)) {
      if (!this.healthy(session.accountId)) delete this.state.sessions[key]
    }
  }

  private load(): PoolState {
    if (!existsSync(this.path)) return empty()
    try {
      const parsed = JSON.parse(readFileSync(this.path, "utf8")) as PoolState
      if (parsed?.version !== 1 || !Array.isArray(parsed.accounts)) return empty()
      return { version: 1, accounts: parsed.accounts, sessions: parsed.sessions ?? {} }
    } catch {
      return empty()
    }
  }

  private save() {
    mkdirSync(dirname(this.path), { recursive: true })
    const temp = this.path + ".tmp"
    writeFileSync(temp, JSON.stringify(this.state, null, 2), { encoding: "utf8", mode: 0o600 })
    renameSync(temp, this.path)
    try {
      chmodSync(this.path, 0o600)
    } catch {
      // Windows ignores POSIX modes.
    }
  }
}
