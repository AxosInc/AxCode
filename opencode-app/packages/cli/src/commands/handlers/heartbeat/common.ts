import type { ServerHeartbeatStatusOutput } from "@axcode/client"
import { EOL } from "node:os"

export const statusText = (status: ServerHeartbeatStatusOutput["data"]) => {
  const lines = [
    `heartbeat ${status.enabled ? "on" : "off"}${status.every ? ` every ${status.every}` : ""} \u2014 ${status.unacked} unacknowledged alert${status.unacked === 1 ? "" : "s"}`,
  ]
  if (status.targets.length === 0) lines.push("no targets configured")
  for (const target of status.targets) {
    const parts = [target.id]
    if (!target.enabled) parts.push("(disabled)")
    if (target.lastOutcome) parts.push(target.lastOutcome)
    if (target.nextDueAt) parts.push(`next ${new Date(target.nextDueAt).toLocaleString()}`)
    if (target.lastAlert)
      parts.push(`last alert: ${target.lastAlert.summary}${target.lastAlert.acked ? " (acknowledged)" : ""}`)
    lines.push("  " + parts.join(" \u00b7 "))
  }
  return lines.join(EOL)
}
