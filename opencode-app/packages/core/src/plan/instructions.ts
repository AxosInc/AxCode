export * as PlanInstructions from "./instructions.js"

import { Plan } from "@axcode/schema/plan"
import { Effect, Schema } from "effect"
import { Instructions } from "../instructions/index.js"
import { PlanMachine } from "./machine.js"
import { PlanState } from "./state.js"

const key = Instructions.Key.make("core/plan")
const Value = Schema.Struct({ mode: Plan.Mode, state: Plan.State, readonly: Schema.Boolean })
type Value = typeof Value.Type
const codec = Schema.toCodecJson(Value)

const render = (value: Value) => {
  const lines = [PlanMachine.render(value.state, value.mode)]
  if (value.readonly)
    lines.push(
      "Tool access is read-only right now: inspect with read, glob, grep and lsp, and submit or update the plan. Do not edit files or run shell commands.",
    )
  return lines.join("\n")
}

export const make = (mode: Plan.Mode, state: Plan.State | undefined, readonly: boolean): Instructions.List => {
  const value: Value = { mode, state: state ?? PlanState.empty(), readonly }
  return Instructions.make({
    key,
    codec,
    read: Effect.succeed(value),
    render: {
      initial: render,
      changed: (_previous, current) => render(current),
      removed: () => "The session plan was cleared.",
    },
  })
}
