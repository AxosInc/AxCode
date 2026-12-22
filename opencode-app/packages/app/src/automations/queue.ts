import type { AutomationInfo } from "@axcode/client/promise"

export const QUEUE_LANES = ["failed", "blocked", "paused", "upcoming", "recent"] as const

export type QueueLane = (typeof QUEUE_LANES)[number]

export type QueueAction = "fix" | "pause" | "resume" | "delete"

export function triageLane(row: AutomationInfo): QueueLane {
  if (row.status !== "done" && row.lastOutcome === "failed") return "failed"

  if (row.status !== "done" && row.lastOutcome === "disabled") return "blocked"

  if (row.status === "paused") return "paused"

  if (row.status === "active") return "upcoming"

  return "recent"
}

export function triageActions(row: AutomationInfo): readonly QueueAction[] {
  return [...(triageLane(row) === "failed" ? (["fix"] as const) : []), ...toggleActions(row.status), "delete"]
}

function toggleActions(status: AutomationInfo["status"]): readonly QueueAction[] {
  switch (status) {
    case "active":
      return ["pause"]
    case "paused":
      return ["resume"]
    case "done":
      return []
  }
}

export function groupQueue<T extends { readonly row: AutomationInfo }>(entries: readonly T[]) {
  return QUEUE_LANES.flatMap((lane) => {
    const items = entries.filter((entry) => triageLane(entry.row) === lane)

    return items.length ? [{ lane, items }] : []
  })
}
