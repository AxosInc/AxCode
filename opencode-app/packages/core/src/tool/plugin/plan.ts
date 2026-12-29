export * as PlanTool from "./plan.js"

import { ToolFailure } from "@axcode/ai/effect"
import type { Context } from "@axcode/plugin/effect/plugin"
import { Effect, Schema } from "effect"
import { Plan } from "@axcode/schema/plan"
import { Permission } from "../../permission.js"
import { Session } from "../../session.js"
import { PlanMachine } from "../../plan/machine.js"
import { PlanState } from "../../plan/state.js"

export const planName = "plan"
export const updateName = "plan_update"

export const planDescription = [
  "Submit an ordered implementation plan for the user to review.",
  "Use it in Plan or Auto mode before editing anything, and in Build mode when the user asks for a plan.",
  "Each step has a title, a one-line detail, and optional file targets; calling plan again replaces the current plan and reopens approval.",
  "While a plan is waiting for approval the session is read-only.",
].join("\n")

export const updateDescription = [
  "Update one step's status in the current plan. Call it after every step finishes, starts, or gets blocked.",
  "Allowed statuses: pending, in_progress, done, skipped, blocked. Optional note records why.",
].join("\n")

export const PlanInput = Schema.Struct({
  summary: Schema.optionalKey(Schema.String).annotate({ description: "One-line summary of the plan." }),
  steps: Schema.Array(Plan.DraftStep)
    .check(Schema.isNonEmpty())
    .annotate({ description: "Ordered steps of the plan." }),
})

export const PlanOutput = Schema.Struct({
  phase: Plan.Phase,
  revision: Schema.Number,
  steps: Schema.Array(Plan.Step),
})

export const UpdateInput = Schema.Struct({
  stepId: Schema.String.annotate({ description: "Step id from the current plan, for example step-1." }),
  status: Plan.StepStatus.annotate({ description: "New status of the step." }),
  note: Schema.optionalKey(Schema.String).annotate({ description: "Optional note about the change." }),
})

export const UpdateOutput = Schema.Struct({
  phase: Plan.Phase,
  revision: Schema.Number,
  steps: Schema.Array(Plan.Step),
})

const summarizeSteps = (steps: ReadonlyArray<Plan.Step>) =>
  steps.map((step) => `- [${step.status}] ${step.id}: ${step.title}`).join("\n")

export const Plugin = {
  id: "opencode.tool.plan",
  effect: Effect.fn("PlanTool.Plugin")(function* (ctx: Context) {
    const permission = yield* Permission.Service
    const sessions = yield* Session.Service

    yield* ctx.tool
      .transform((editor) => {
        editor.add({
          name: planName,
          options: { codemode: false, permission: "plan" },
          description: planDescription,
          input: PlanInput,
          output: PlanOutput,
          execute: (input, context) =>
            permission
              .assert({
                action: "plan",
                resources: ["*"],
                save: ["*"],
                ...Permission.invocation(context),
              })
              .pipe(
                Effect.mapError((error) => new ToolFailure({ message: "Unable to submit plan", error })),
                Effect.andThen(
                  Effect.gen(function* () {
                    const session = yield* sessions.get(context.sessionID).pipe(
                      Effect.mapError(
                        (error) => new ToolFailure({ message: `Session not found: ${context.sessionID}`, error }),
                      ),
                    )
                    if (session.parentID !== undefined)
                      return yield* new ToolFailure({
                        message: "Subagents cannot replace the plan; update its steps with plan_update.",
                      })
                    const current = PlanState.read(session.metadata) ?? PlanState.empty()
                    const next = PlanMachine.transition(current, {
                      type: "submit",
                      steps: input.steps,
                      ...(input.summary === undefined ? {} : { summary: input.summary }),
                      now: Date.now(),
                    })
                    yield* sessions
                      .setMetadata({
                        sessionID: session.id,
                        metadata: { ...(session.metadata ?? {}), [Plan.MetadataKey]: PlanState.encode(next) },
                      })
                      .pipe(
                        Effect.mapError((error) => new ToolFailure({ message: "Unable to persist plan", error })),
                      )
                    return next
                  }),
                ),
                Effect.map((state) => ({
                  output: { phase: state.phase, revision: state.revision, steps: state.steps },
                  content: `Plan submitted (revision ${state.revision}, ${state.steps.length} steps). Waiting for user approval.\n${summarizeSteps(state.steps)}`,
                  metadata: { plan: PlanState.encode(state) },
                })),
              ),
        })

        editor.add({
          name: updateName,
          options: { codemode: false, permission: "plan" },
          description: updateDescription,
          input: UpdateInput,
          output: UpdateOutput,
          execute: (input, context) =>
            permission
              .assert({
                action: "plan_update",
                resources: ["*"],
                save: ["*"],
                ...Permission.invocation(context),
              })
              .pipe(
                Effect.mapError((error) => new ToolFailure({ message: "Unable to update plan", error })),
                Effect.andThen(
                  Effect.gen(function* () {
                    const session = yield* sessions.get(context.sessionID).pipe(
                      Effect.mapError(
                        (error) => new ToolFailure({ message: `Session not found: ${context.sessionID}`, error }),
                      ),
                    )
                    const parent =
                      session.parentID === undefined
                        ? undefined
                        : yield* sessions.get(session.parentID).pipe(Effect.orElseSucceed(() => undefined))
                    const parentState = parent && PlanState.read(parent.metadata)
                    const target = parent && parentState ? parent : session
                    const current = PlanState.read(target.metadata)
                    if (!current || current.steps.length === 0)
                      return yield* new ToolFailure({ message: "No plan exists for this session. Submit one with plan first." })
                    const next = PlanMachine.transition(current, {
                      type: "step-update",
                      stepId: input.stepId,
                      status: input.status,
                      ...(input.note === undefined ? {} : { note: input.note }),
                      now: Date.now(),
                    })
                    if (next === current)
                      return yield* new ToolFailure({
                        message:
                          current.phase === "awaiting-approval"
                            ? "The plan is waiting for user approval; step statuses open once it is approved."
                            : `Unknown step "${input.stepId}". Known steps: ${current.steps.map((step) => step.id).join(", ")}.`,
                      })
                    yield* sessions
                      .setMetadata({
                        sessionID: target.id,
                        metadata: { ...(target.metadata ?? {}), [Plan.MetadataKey]: PlanState.encode(next) },
                      })
                      .pipe(
                        Effect.mapError((error) => new ToolFailure({ message: "Unable to persist plan", error })),
                      )
                    return next
                  }),
                ),
                Effect.map((state) => ({
                  output: { phase: state.phase, revision: state.revision, steps: state.steps },
                  content: `Plan updated (${state.phase}).\n${summarizeSteps(state.steps)}`,
                  metadata: { plan: PlanState.encode(state) },
                })),
              ),
        })
      })
      .pipe(Effect.orDie)
  }),
}
