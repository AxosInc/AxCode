import { describe, expect, test } from "bun:test"
import { Plan } from "@axcode/schema/plan"
import { PlanMachine } from "../src/plan/machine.js"
import { PlanState } from "../src/plan/state.js"
import { PlanInstructions } from "../src/plan/instructions.js"

const draft = [{ title: "Map the schema", detail: "Read the plan tables" }, { title: "Add transitions", files: ["core/src/plan/machine.ts"] }]

describe("plan machine", () => {
  test("submits a draft into the approval gate with stable step ids", () => {
    const state = PlanMachine.transition(PlanMachine.initial(), { type: "submit", steps: draft, now: 10 })
    expect(state.phase).toBe("awaiting-approval")
    expect(state.revision).toBe(1)
    expect(state.steps.map((step) => [step.id, step.status])).toEqual([
      ["step-1", "pending"],
      ["step-2", "pending"],
    ])
    const approved = PlanMachine.transition(state, { type: "approve", now: 20 })
    expect(approved.phase).toBe("approved")
    expect(PlanMachine.transition(approved, { type: "approve", now: 21 })).toBe(approved)
  })

  test("ignores events that do not apply to the current phase", () => {
    const state = PlanMachine.transition(PlanMachine.initial(), { type: "submit", steps: draft, now: 10 })
    expect(PlanMachine.transition(state, { type: "begin", now: 15 })).toBe(state)
    expect(PlanMachine.transition(state, { type: "step-update", stepId: "step-1", status: "done", now: 15 })).toBe(state)
    expect(PlanMachine.transition(state, { type: "submit", steps: [], now: 15 })).toBe(state)
  })

  test("request changes sends the plan back to drafting with feedback", () => {
    const state = PlanMachine.transition(PlanMachine.initial(), { type: "submit", steps: draft, now: 10 })
    const next = PlanMachine.transition(state, { type: "request-changes", feedback: "split step 2", now: 20 })
    expect(next.phase).toBe("drafting")
    expect(next.feedback).toBe("split step 2")
  })

  test("edits only apply while waiting or drafting", () => {
    let state = PlanMachine.transition(PlanMachine.initial(), { type: "submit", steps: draft, now: 10 })
    state = PlanMachine.transition(state, { type: "edit", edit: { kind: "add", step: { title: "Test it" }, index: 1 }, now: 11 })
    expect(state.steps.map((step) => step.title)).toEqual(["Map the schema", "Test it", "Add transitions"])
    expect(state.steps[1].id).toBe("step-3")
    state = PlanMachine.transition(state, { type: "edit", edit: { kind: "rename", stepId: "step-2", title: "Name it" }, now: 12 })
    state = PlanMachine.transition(state, { type: "edit", edit: { kind: "move", stepId: "step-2", to: 0 }, now: 13 })
    state = PlanMachine.transition(state, { type: "edit", edit: { kind: "remove", stepId: "step-3" }, now: 14 })
    expect(state.steps.map((step) => step.id)).toEqual(["step-2", "step-1"])
    state = PlanMachine.transition(state, { type: "approve", now: 20 })
    expect(PlanMachine.transition(state, { type: "edit", edit: { kind: "add", step: { title: "Late" } }, now: 21 }).steps).toHaveLength(2)
  })

  test("step updates advance building to done once every step is settled", () => {
    let state = PlanMachine.transition(PlanMachine.initial(), { type: "submit", steps: draft, now: 10 })
    state = PlanMachine.transition(state, { type: "approve", now: 20 })
    state = PlanMachine.transition(state, { type: "begin", now: 21 })
    expect(state.phase).toBe("building")
    state = PlanMachine.transition(state, { type: "step-update", stepId: "step-1", status: "done", now: 22 })
    expect(state.phase).toBe("building")
    state = PlanMachine.transition(state, { type: "step-update", stepId: "step-2", status: "skipped", note: "not needed", now: 23 })
    expect(state.phase).toBe("done")
    expect(state.steps[1].note).toBe("not needed")
  })
})

describe("plan state", () => {
  test("reads defaults when metadata is absent or malformed", () => {
    expect(PlanState.readMode(undefined)).toBe("build")
    expect(PlanState.readMode({ [Plan.ModeKey]: "nonsense" })).toBe("build")
    expect(PlanState.read(undefined)).toBeUndefined()
    expect(PlanState.read({ [Plan.MetadataKey]: { phase: "bogus" } })).toBeUndefined()
    expect(PlanState.readAllow({ [Plan.AllowKey]: ["read", 4, "grep"] })).toEqual(["read", "grep"])
  })

  test("round-trips state through encode and read", () => {
    const state = PlanMachine.transition(PlanMachine.initial(), { type: "submit", steps: draft, summary: "two steps", now: 10 })
    const metadata = PlanState.withState({ keep: 1 }, state)
    expect(metadata.keep).toBe(1)
    expect(PlanState.read(metadata)).toEqual(state)
  })

  test("readonly holds for plan mode, auto before approval and the approval gate", () => {
    const initial = PlanMachine.initial()
    const waiting = PlanMachine.transition(initial, { type: "submit", steps: draft, now: 10 })
    const approved = PlanMachine.transition(waiting, { type: "approve", now: 20 })
    const building = PlanMachine.transition(approved, { type: "begin", now: 21 })
    expect(PlanState.readonly("build", initial)).toBe(false)
    expect(PlanState.readonly("build", waiting)).toBe(true)
    expect(PlanState.readonly("plan", initial)).toBe(true)
    expect(PlanState.readonly("auto", initial)).toBe(true)
    expect(PlanState.readonly("auto", waiting)).toBe(true)
    expect(PlanState.readonly("auto", approved)).toBe(false)
    expect(PlanState.readonly("auto", building)).toBe(false)
    expect(PlanState.READONLY_TOOLS.has("read")).toBe(true)
    expect(PlanState.READONLY_TOOLS.has("write")).toBe(false)
  })
})

describe("plan instructions and steps", () => {
  test("render names the gate and open steps; compaction preserves them", () => {
    const state = PlanMachine.transition(PlanMachine.initial(), { type: "submit", steps: draft, now: 10 })
    expect(PlanMachine.render(state, "auto")).toContain("waiting for the user's approval")
    expect(PlanMachine.render(state, "plan")).toContain("step-1: Map the schema")
    expect(PlanMachine.transition(state, { type: "compact" })).toBe(state)
  })

  test("relevantSteps matches tokens and otherwise lists open steps", () => {
    let state = PlanMachine.transition(PlanMachine.initial(), { type: "submit", steps: draft, now: 10 })
    state = PlanMachine.transition(state, { type: "approve", now: 20 })
    state = PlanMachine.transition(state, { type: "step-update", stepId: "step-1", status: "done", now: 21 })
    expect(PlanMachine.relevantSteps(state, "edit the schema tables").map((s) => s.id)).toEqual(["step-1"])
    expect(PlanMachine.relevantSteps(state, "unrelated words").map((s) => s.id)).toEqual(["step-2"])
  })

  test("instructions block names the mode and read-only policy", () => {
    const state = PlanMachine.transition(PlanMachine.initial(), { type: "submit", steps: draft, now: 10 })
    const build = PlanInstructions.make("build", PlanMachine.initial(), false)[0].initial as (value: unknown) => string
    expect(build({ mode: "build", state: PlanMachine.initial(), readonly: false })).toBe("Session mode: build.")
    const plan = PlanInstructions.make("plan", state, true)[0].initial as (value: unknown) => string
    expect(plan({ mode: "plan", state, readonly: true })).toContain("read-only")
    expect(plan({ mode: "plan", state, readonly: true })).toContain("step-1: Map the schema")
  })
})
