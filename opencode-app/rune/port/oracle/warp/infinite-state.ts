import { createSignal } from "solid-js"

// Whether Auto-rotate is on. While it is, a free-usage limit is handled by rotating the IP and resuming the session,
// so the limit dialog and the "put the prompt back in the composer" recall step aside.
export const [autoRotate, setAutoRotate] = createSignal(false)

// While a free limit is being answered, the chat only shows the recovery notice and the composer stays disabled, so a
// new prompt cannot race the hidden resume. The desktop status is polled by the bar; this is the chat-side state.
// It is kept per session: a subagent that stops on a limit is recovered too, and its own tab, row and status line must
// not flash a failure the rotation is already undoing.
const RECOVERY_TIMEOUT_MS = 5 * 60_000
// A recovery that was in flight when the app was closed is still a recovery when it opens again: the desktop may have
// been rotating while the window was gone, and the chat must not flash a failure the rotation is still undoing.
// shortcut: kept in this app's local storage only, which is enough for a per-computer recovery marker.
const recoveryKey = "opencode.infinite.recovery"
const readRecovery = () => {
  try {
    const saved = JSON.parse(localStorage.getItem(recoveryKey) ?? "[]") as Array<{ id: string; at: number }>
    const now = Date.now()
    return saved.filter((entry) => entry.id.length > 0 && now - entry.at < RECOVERY_TIMEOUT_MS)
  } catch {
    return []
  }
}
const storedRecovery = readRecovery()
const [recoveringSessions, setRecoveringSessions] = createSignal<readonly string[]>(
  storedRecovery.map((entry) => entry.id),
)
const [recoveryMessage, setRecoveryMessage] = createSignal("Free limit reached. Changing the IP...")
const recoveryTimers = new Map<string, ReturnType<typeof setTimeout>>()
/** Session and the moment its recovery started, so the marker survives a restart without living forever. */
const recoveryStarts = new Map<string, number>(storedRecovery.map((entry) => [entry.id, entry.at]))
export { recoveryMessage, setRecoveryMessage }
export const recovering = (sessionID: string | undefined) =>
  !!sessionID && recoveringSessions().includes(sessionID)
export const anyRecovering = () => recoveringSessions().length > 0
const persistRecovery = () => {
  try {
    localStorage.setItem(
      recoveryKey,
      JSON.stringify([...recoveryStarts].map(([id, at]) => ({ id, at }))),
    )
  } catch {
    // Storage can be blocked; the marker then lasts until the app restarts.
  }
}
export function setRecovering(sessionID: string, next: boolean) {
  const timer = recoveryTimers.get(sessionID)
  if (timer) clearTimeout(timer)
  recoveryTimers.delete(sessionID)
  setRecoveringSessions((sessions) =>
    next ? (sessions.includes(sessionID) ? sessions : [...sessions, sessionID]) : sessions.filter((id) => id !== sessionID),
  )
  if (!next) {
    recoveryStarts.delete(sessionID)
    persistRecovery()
    return
  }
  if (!recoveryStarts.has(sessionID)) {
    recoveryStarts.set(sessionID, Date.now())
    persistRecovery()
  }
  setRecoveryMessage("Free limit reached. Changing the IP...")
  recoveryTimers.set(
    sessionID,
    setTimeout(() => setRecovering(sessionID, false), RECOVERY_TIMEOUT_MS),
  )
}
// A marker read from storage has no timer yet: arm the same timeout so it expires on the schedule it was given.
for (const entry of storedRecovery) {
  recoveryTimers.set(
    entry.id,
    setTimeout(() => setRecovering(entry.id, false), Math.max(0, RECOVERY_TIMEOUT_MS - (Date.now() - entry.at))),
  )
}
// Dev-only hook so the recovery UI can be exercised without spending a real free limit.
if (import.meta.env.DEV) Object.assign(window, { __infiniteRecovering: setRecovering })

// Advanced mode shows every connection choice and the Advanced settings tab. Off by default: only Auto and None show.
// shortcut: kept in this app's local storage only, which is enough for a per-computer preference.
const advancedKey = "opencode.infinite.advanced"
const readAdvanced = () => {
  try {
    return localStorage.getItem(advancedKey) === "1"
  } catch {
    return false
  }
}
const [advancedMode, setAdvancedSignal] = createSignal(readAdvanced())
export { advancedMode }
export function setAdvancedMode(next: boolean) {
  setAdvancedSignal(next)
  try {
    localStorage.setItem(advancedKey, next ? "1" : "0")
  } catch {
    // Storage can be blocked; the choice then lasts until the app restarts.
  }
}

// Verbose status: when on, the bottom bar shows the full rotation detail (IP, reset seconds, "continue" sent…). Off by
// default, the bar shows only the mode and a one-word state (Working, Changing IP, Not connected).
// shortcut: kept in this app's local storage only, like Advanced mode.
const verboseKey = "opencode.infinite.verbose"
const readVerbose = () => {
  try {
    return localStorage.getItem(verboseKey) === "1"
  } catch {
    return false
  }
}
const [verboseStatus, setVerboseSignal] = createSignal(readVerbose())
export { verboseStatus }
export function setVerboseStatus(next: boolean) {
  setVerboseSignal(next)
  try {
    localStorage.setItem(verboseKey, next ? "1" : "0")
  } catch {
    // Storage can be blocked; the choice then lasts until the app restarts.
  }
}

// Voice dictation: a microphone button in the composer that opens Win+H and sends what it typed.
// shortcut: kept in this app's local storage only, like Advanced mode.
const dictationKey = "opencode.infinite.dictation"
const readDictation = () => {
  try {
    return JSON.parse(localStorage.getItem(dictationKey) ?? "null") as { on: boolean } | null
  } catch {
    return null
  }
}
const [dictation, setDictationSignal] = createSignal({ on: readDictation()?.on === true })
export { dictation }
export function setDictation(next: { on: boolean }) {
  setDictationSignal(next)
  try {
    localStorage.setItem(dictationKey, JSON.stringify(next))
  } catch {
    // Storage can be blocked; the choice then lasts until the app restarts.
  }
}
