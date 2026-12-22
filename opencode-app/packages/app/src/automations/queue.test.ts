import { describe, expect, test } from "bun:test"
import type { AutomationInfo } from "@axcode/client/promise"
import { groupQueue, triageActions, triageLane } from "./queue"

const row = (input: Partial<AutomationInfo> = {}): AutomationInfo => ({
  id: "aut_1",
  name: "Hourly check",
  projectID: "prj_1",
  directory: "C:/work",
  trigger: { type: "every", every: "1 hour" },
  tz: "UTC",
  action: { type: "shell", command: "echo hi" },
  status: "active",
  runCount: 0,
  time: { created: 0, updated: 0 },
  ...input,
})

describe("triageLane", () => {
  test("routes each row to one lane", () => {
    expect(triageLane(row({ status: "paused", lastOutcome: "failed" }))).toBe("failed")
    expect(triageLane(row({ status: "active", lastOutcome: "failed" }))).toBe("failed")
    expect(triageLane(row({ status: "active", lastOutcome: "disabled" }))).toBe("blocked")
    expect(triageLane(row({ status: "paused", lastOutcome: "disabled" }))).toBe("blocked")
    expect(triageLane(row({ status: "paused", lastOutcome: "fired" }))).toBe("paused")
    expect(triageLane(row({ status: "paused" }))).toBe("paused")
    expect(triageLane(row({ status: "active", lastOutcome: "late", nextDueAt: 10 }))).toBe("upcoming")
    expect(triageLane(row({ status: "active", trigger: { type: "event", server: "srv", event: "tick" } }))).toBe(
      "upcoming",
    )
    expect(triageLane(row({ status: "done", lastOutcome: "expired" }))).toBe("recent")
    expect(triageLane(row({ status: "done", lastOutcome: "failed" }))).toBe("recent")
  })
})

describe("triageActions", () => {
  test("offers only the core operations that apply to the row", () => {
    expect(triageActions(row({ status: "paused", lastOutcome: "failed" }))).toEqual(["fix", "resume", "delete"])
    expect(triageActions(row({ status: "active", lastOutcome: "failed" }))).toEqual(["fix", "pause", "delete"])
    expect(triageActions(row({ status: "paused", lastOutcome: "fired" }))).toEqual(["resume", "delete"])
    expect(triageActions(row({ status: "active", lastOutcome: "disabled" }))).toEqual(["pause", "delete"])
    expect(triageActions(row({ status: "active", nextDueAt: 10 }))).toEqual(["pause", "delete"])
    expect(triageActions(row({ status: "done", lastOutcome: "expired" }))).toEqual(["delete"])
  })
})

describe("groupQueue", () => {
  test("returns occupied lanes in triage order and keeps entry order inside a lane", () => {
    const entries = [
      { key: "recent", row: row({ id: "aut_recent", status: "done", lastOutcome: "expired" }) },
      { key: "paused", row: row({ id: "aut_paused", status: "paused" }) },
      { key: "failed-a", row: row({ id: "aut_failed_a", status: "paused", lastOutcome: "failed" }) },
      { key: "upcoming", row: row({ id: "aut_upcoming", status: "active", nextDueAt: 5 }) },
      { key: "failed-b", row: row({ id: "aut_failed_b", status: "active", lastOutcome: "failed" }) },
    ]

    const groups = groupQueue(entries)

    expect(groups.map((group) => group.lane)).toEqual(["failed", "paused", "upcoming", "recent"])
    expect(groups[0]!.items.map((item) => item.key)).toEqual(["failed-a", "failed-b"])
    expect(groups.flatMap((group) => group.items.map((item) => item.key)).toSorted()).toEqual(
      entries.map((entry) => entry.key).toSorted(),
    )
  })

  test("drops empty lanes when a search filter hides their rows", () => {
    const entries = [
      { key: "failed", row: row({ status: "paused", lastOutcome: "failed" }) },
      { key: "upcoming", row: row({ status: "active", nextDueAt: 5 }) },
    ]

    expect(groupQueue(entries.filter((entry) => entry.key === "upcoming")).map((group) => group.lane)).toEqual([
      "upcoming",
    ])
    expect(groupQueue([])).toEqual([])
  })
})
