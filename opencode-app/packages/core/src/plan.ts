export * as SessionPlan from "./plan.js"

import { Plan } from "@axcode/schema/plan"
import { Effect } from "effect"
import { Session } from "./session.js"
import { SessionSchema } from "./session/schema.js"
import { PlanMachine } from "./plan/machine.js"
import { PlanState } from "./plan/state.js"

/** Applies one host action to a session's plan and persists the result in session metadata. */
export const apply = Effect.fn("SessionPlan.apply")(function* (input: {
  sessionID: SessionSchema.ID
  action: Plan.Action
}) {
  const sessions = yield* Session.Service
  const info = yield* sessions.get(input.sessionID)
  const now = Date.now()
  let state = PlanState.read(info.metadata) ?? PlanState.empty()
  let mode = PlanState.readMode(info.metadata)
  const action = input.action
  if (action.type === "mode") {
    mode = action.mode
    if (mode === "build" && state.phase === "awaiting-approval") {
      state = PlanMachine.transition(state, { type: "approve", now })
      state = PlanMachine.transition(state, { type: "begin", now })
    } else if (mode === "build" && state.phase === "approved") {
      state = PlanMachine.transition(state, { type: "begin", now })
    } else if (mode === "plan" && (state.phase === "approved" || state.phase === "building")) {
      state = { ...state, phase: "awaiting-approval", updatedAt: now }
    }
  } else if (action.type === "approve") {
    state = PlanMachine.transition(state, { type: "approve", now })
    state = PlanMachine.transition(state, { type: "begin", now })
    mode = "build"
  } else if (action.type === "start") {
    state = PlanMachine.transition(state, { type: "begin", now })
  } else if (action.type === "request-changes") {
    state = PlanMachine.transition(state, { type: "request-changes", feedback: action.feedback, now })
  } else if (action.type === "edit") {
    state = PlanMachine.transition(state, { type: "edit", edit: action.edit, now })
  } else if (action.type === "step-update") {
    state = PlanMachine.transition(state, {
      type: "step-update",
      stepId: action.stepId,
      status: action.status,
      ...(action.note === undefined ? {} : { note: action.note }),
      now,
    })
  } else if (action.type === "dispose") {
    state = PlanMachine.transition(state, { type: "dispose", now })
  }
  const metadata = {
    ...(info.metadata ?? {}),
    [Plan.ModeKey]: mode,
    [Plan.MetadataKey]: PlanState.encode(state),
  }
  yield* sessions.setMetadata({ sessionID: input.sessionID, metadata })
  return { mode, state }
})
