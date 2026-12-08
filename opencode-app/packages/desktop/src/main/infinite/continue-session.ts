export * as ContinueSession from "./continue-session"

import { SidecarCredentials } from "../service/sidecar-credentials"

/**
 * Sends `continue` to a session through the server's own prompt route.
 *
 * Auto-rotate resumes a chat with the engine's `resumeSession`, which continues the run that stopped on the limit. A
 * subagent's run is not always one the engine can pick up again, and those sessions are left stopped. This is the same
 * answer the user would give by hand: one more prompt, on the fresh address, which the server turns into the next step.
 */
export async function sendContinue(sessionID: string): Promise<boolean> {
  const sidecar = SidecarCredentials.get()

  if (!sidecar) return false
  const url = `${sidecar.url}/api/session/${encodeURIComponent(sessionID)}/prompt`
  const authorization = SidecarCredentials.authorization(sidecar, url)

  try {
    const headers: Record<string, string> = { "content-type": "application/json" }

    if (authorization) headers.authorization = authorization
    const response = await fetch(url, { method: "POST", headers, body: JSON.stringify({ text: "continue" }) })

    return response.ok
  } catch {
    return false
  }
}
