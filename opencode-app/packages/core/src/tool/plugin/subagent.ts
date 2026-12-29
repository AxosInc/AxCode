export * as SubagentTool from "./subagent.js"

import { ToolFailure } from "@axcode/ai/effect"
import type { Context } from "@axcode/plugin/effect/plugin"
import type { SessionHooks } from "@axcode/plugin/effect/session"
import { Effect, Predicate, Schema } from "effect"
import { Agent } from "../../agent.js"
import { Config } from "../../config.js"
import { Job } from "../../job.js"
import { Model } from "../../model.js"
import { Permission } from "../../permission.js"
import { Session } from "../../session.js"
import { SessionSchema } from "../../session/schema.js"
import { SubagentDepth } from "../../session/subagent-depth.js"
import { SubagentJob } from "../../session/subagent-job.js"
import { PlanMachine } from "../../plan/machine.js"
import { PlanState } from "../../plan/state.js"
import { Plan } from "@axcode/schema/plan"

export const name = "subagent"

const backgroundResult = (sessionID: SessionSchema.ID) => ({
  sessionID,
  status: "running" as const,
  output: [
    `The subagent is working in the background (sessionID: ${sessionID}). You will receive a <background-result kind="subagent"> message when it goes idle, and again after each later round of work.`,
    "DO NOT sleep, poll, proactively check on its progress, or duplicate this subagent's work.",
    "Work on non-overlapping tasks, or briefly tell the user what you launched and end your response.",
    "To send it follow-ups or change its instructions while it runs, call subagent again with this sessionID.",
  ].join("\n"),
})

const TaskInput = Schema.Struct({
  agent: Schema.String.annotate({
    description:
      "The type of specialized agent to use for this task. If the user asks for a subagent by a name that is not one of the available subagents, they most likely mean a model: pick a suitable agent and pass the name through the model parameter instead.",
  }),
  description: Schema.String.annotate({ description: "A short 3-5 word label for the task, displayed to the user" }),
  prompt: Schema.String.annotate({ description: "The task for the subagent to perform" }),
  model: Schema.optionalKey(Schema.String).annotate({
    description:
      'NEVER set this unless the user explicitly asks for a particular model or variant. It must be a chat model; image and decision models can\'t run subagents. The value is written as "providerID/modelID", or "providerID/modelID#variant" to include a variant.',
  }),
  sessionID: Schema.optionalKey(SessionSchema.ID).annotate({
    description: "Continue an existing child subagent instead of spawning a new one.",
  }),
  tools: Schema.optionalKey(Schema.Array(Schema.String)).annotate({
    description:
      "Scoped tool allowlist for the child, enforced server-side. Use it for reviewers or narrow workers; omit to inherit the agent's normal tools.",
  }),
})

export const Input = Schema.Struct({
  agent: Schema.optionalKey(Schema.String).annotate({
    description:
      "The type of specialized agent to use for this task. Required for a single launch; omit when passing tasks.",
  }),
  description: Schema.optionalKey(Schema.String).annotate({
    description: "A short 3-5 word label for the task, displayed to the user. Required for a single launch.",
  }),
  prompt: Schema.optionalKey(Schema.String).annotate({
    description: "The task for the subagent to perform. Required for a single launch; omit when passing tasks.",
  }),
  model: Schema.optionalKey(Schema.String).annotate({
    description:
      'NEVER set this unless the user explicitly asks for a particular model or variant. It must be a chat model; image and decision models can\'t run subagents. The value is written as "providerID/modelID", or "providerID/modelID#variant" to include a variant. Do not guess the ID: look the model up with the models tool, filtering to your own provider first.',
  }),
  sessionID: Schema.optionalKey(SessionSchema.ID).annotate({
    description: "Send a follow-up to an existing subagent, running or finished. Omit to start a new one.",
  }),
  tools: Schema.optionalKey(Schema.Array(Schema.String)).annotate({
    description:
      "Scoped tool allowlist for the child session, enforced server-side. Use it for reviewers or narrow workers; omit to inherit the agent's normal tools.",
  }),
  tasks: Schema.optionalKey(Schema.Array(TaskInput)).annotate({
    description:
      "Batch fan-out: launch several subagents in parallel from one call. Omit prompt/agent/description at the top level when passing tasks. Returns one row per task with task, agent, status, sessionID and summary; a failed launch stays visible on its row without cancelling siblings.",
  }),
})

export const Output = Schema.Struct({
  sessionID: Schema.optionalKey(SessionSchema.ID),
  status: Schema.optionalKey(Schema.Literal("running")),
  output: Schema.String,
  results: Schema.optionalKey(
    Schema.Array(
      Schema.Struct({
        task: Schema.String,
        agent: Schema.String,
        status: Schema.Literals(["running", "failed"]),
        sessionID: Schema.optionalKey(Schema.String),
        summary: Schema.String,
      }),
    ),
  ),
})
export const description = [
  "Spawns an agent in a child session to work on the specified task.",
  'Subagents always run in the background: the call returns immediately with a sessionID, and you receive a `<background-result kind="subagent">` message each time the child goes idle, including after later work.',
  "Keep working on non-overlapping tasks, or briefly tell the user what you launched and end your response. Do not sleep, poll, or proactively check on the child's progress.",
  "New child sessions start with fresh context, so include all relevant context and instructions when you don't pass a sessionID.",
  "Pass the returned sessionID to continue that specific child conversation. A follow-up to a running child joins its current run.",
].join("\n")

export const Plugin = {
  id: "opencode.tool.subagent",
  effect: Effect.fn("SubagentTool.Plugin")(function* (ctx: Context) {
    const sessions = yield* Session.Service
    const jobs = yield* Job.Service
    const agents = yield* Agent.Service
    const config = yield* Config.Service
    const permission = yield* Permission.Service
    const models = yield* Model.Service
    const subagents = yield* SubagentJob.Service

    const resolveModel = (input: string) => resolveModelRef(models, input)

    yield* ctx.tool
      .transform((editor) =>
        editor.add({
          name,
          options: { codemode: false },
          description,
          input: Input,
          output: Output,
          execute: (input, context) =>
            Effect.gen(function* () {
              const parent = yield* sessions
                .get(context.sessionID)
                .pipe(
                  Effect.mapError(
                    (error) => new ToolFailure({ message: `Parent session not found: ${context.sessionID}`, error }),
                  ),
                )
              const parentPlan = PlanState.read(parent.metadata)
              const planReadonly = PlanState.readonly(PlanState.readMode(parent.metadata), parentPlan)
              const planSteps = PlanMachine.relevantSteps(parentPlan, input.prompt ?? "")
              const planLines =
                planSteps.length > 0
                  ? [
                      "Relevant steps from the parent session's plan:",
                      ...planSteps.map(
                        (step) => `- [${step.status}] ${step.id}: ${step.title}${step.detail ? ` — ${step.detail}` : ""}`,
                      ),
                      "Update the parent plan with plan_update as you start and finish a step.",
                    ]
                  : []

              const launch = (task: {
                readonly agent?: string
                readonly description?: string
                readonly prompt?: string
                readonly model?: string
                readonly sessionID?: SessionSchema.ID
                readonly tools?: ReadonlyArray<string>
              }, fallbackDescription: string) =>
                Effect.gen(function* () {
                  if (task.agent === undefined || task.prompt === undefined)
                    return yield* new ToolFailure({
                      message: "subagent needs an agent, a description and a prompt; pass tasks for a batch fan-out.",
                    })
                  const description = task.description ?? fallbackDescription
                  const limit = yield* SubagentDepth.reached(parent, sessions, config).pipe(
                    Effect.mapError(
                      (error) => new ToolFailure({ message: `Parent session not found: ${error.sessionID}`, error }),
                    ),
                  )
                  if (limit !== undefined)
                    return yield* new ToolFailure({
                      message: `Subagent depth limit reached (${limit}). Increase "experimental.subagent_depth" to allow nested subagents.`,
                    })
                  const agent = yield* agents.resolve(task.agent)
                  if (agent === undefined) return yield* new ToolFailure({ message: `Unknown agent: ${task.agent}` })
                  if (agent.mode === "primary")
                    return yield* new ToolFailure({ message: `Agent ${task.agent} cannot run as a subagent` })
                  // While the session is read-only (Plan mode, or Auto before approval) only agents whose edit
                  // permission is denied outright can run: reviewers and explorers, never a builder.
                  if (planReadonly && !Permission.isActionDenied("edit", agent.permissions))
                    return yield* new ToolFailure({
                      message: `Plan mode is read-only: agent ${agent.id} can edit files. Use a read-only agent such as explore until the plan is approved.`,
                    })
                  yield* permission
                    .assert({
                      action: name,
                      resources: [agent.id],
                      save: [agent.id],
                      ...Permission.invocation(context),
                    })
                    .pipe(
                      Effect.mapError((error) => new ToolFailure({ message: `Subagent denied: ${agent.id}`, error })),
                    )

                  const existing =
                    task.sessionID === undefined
                      ? undefined
                      : yield* sessions
                          .get(task.sessionID)
                          .pipe(
                            Effect.mapError(
                              (error) =>
                                new ToolFailure({ message: `Subagent session not found: ${task.sessionID}`, error }),
                            ),
                          )
                  if (existing !== undefined && existing.parentID !== context.sessionID)
                    return yield* new ToolFailure({
                      message: `Session ${existing.id} is not a child of the current session`,
                    })
                  const override = task.model === undefined ? undefined : yield* resolveModel(task.model)
                  // Continuing with a different agent switches the child, mirroring create semantics
                  // where an explicit model wins over the agent's configured model, which wins over the inherited one.
                  if (existing !== undefined) {
                    const switched = existing.agent !== agent.id
                    const model = override ?? (switched ? agent.model : undefined)
                    yield* Effect.all([
                      switched ? sessions.switchAgent({ sessionID: existing.id, agent: agent.id }) : Effect.void,
                      model === undefined ? Effect.void : sessions.switchModel({ sessionID: existing.id, model }),
                    ]).pipe(
                      Effect.mapError(
                        (error) =>
                          new ToolFailure({ message: `Failed to switch subagent session: ${existing.id}`, error }),
                      ),
                    )
                  }

                  const model = override ?? agent.model ?? parent.model
                  const child =
                    existing ??
                    (yield* sessions
                      .create({
                        parentID: context.sessionID,
                        title: description,
                        agent: agent.id,
                        model,
                      })
                      .pipe(
                        Effect.mapError(
                          (error) =>
                            new ToolFailure({ message: `Parent session not found: ${context.sessionID}`, error }),
                        ),
                      ))

                  if (task.tools !== undefined && task.tools.length > 0)
                    yield* sessions
                      .setMetadata({
                        sessionID: child.id,
                        metadata: {
                          ...(child.metadata ?? {}),
                          [Plan.AllowKey]: [...task.tools],
                        },
                      })
                      .pipe(
                        Effect.mapError(
                          (error) =>
                            new ToolFailure({ message: `Failed to scope subagent tools: ${child.id}`, error }),
                        ),
                      )

                  // A child that is not draining yet must be admitted without waking: the job's resume
                  // owns the start, so the period cannot run before its boundary is registered.
                  const running =
                    existing !== undefined &&
                    ((yield* sessions.active).has(existing.id) || (yield* jobs.get(existing.id))?.status === "running")
                  yield* context.progress({ sessionID: child.id, status: "running" })

                  yield* sessions
                    .prompt({
                      sessionID: child.id,
                      text:
                        existing === undefined
                          ? ["You are a subagent spawned by another session.", ...planLines, task.prompt].join("\n")
                          : task.prompt,
                      ...(running ? {} : { resume: false }),
                    })
                    .pipe(
                      Effect.mapError(
                        (error) => new ToolFailure({ message: `Failed to prompt subagent: ${child.id}`, error }),
                      ),
                    )

                  const recovery = {
                    kind: "subagent" as const,
                    parentSessionID: context.sessionID,
                    childSessionID: child.id,
                    agent: agent.name,
                    description,
                  }
                  yield* subagents.start(recovery)
                  return { sessionID: child.id as string, description, agent: agent.id }
                })

              if (input.tasks !== undefined) {
                const launched = yield* Effect.forEach(
                  input.tasks,
                  (task, index) =>
                    launch(
                      {
                        ...(task.agent === undefined ? {} : { agent: task.agent }),
                        ...(task.description === undefined ? {} : { description: task.description }),
                        ...(task.prompt === undefined ? {} : { prompt: task.prompt }),
                        ...(task.model === undefined ? {} : { model: task.model }),
                        ...(task.sessionID === undefined ? {} : { sessionID: task.sessionID }),
                        ...(task.tools === undefined ? {} : { tools: task.tools }),
                      },
                      `task ${index + 1}`,
                    ).pipe(
                      Effect.map((done) => ({
                        task: done.description,
                        agent: done.agent,
                        status: "running" as const,
                        sessionID: done.sessionID,
                        summary: "working in the background",
                      })),
                      Effect.catchTag("Tool.Error", (failure) =>
                        Effect.succeed({
                          task: task.description ?? `task ${index + 1}`,
                          agent: task.agent ?? "unknown",
                          status: "failed" as const,
                          summary: failure.message,
                        }),
                      ),
                    ),
                  { concurrency: "unbounded" },
                )
                const rows = launched.map((row) => ({
                  task: row.task,
                  agent: row.agent,
                  status: row.status,
                  ...("sessionID" in row && row.sessionID !== undefined ? { sessionID: row.sessionID } : {}),
                  summary: row.summary,
                }))
                const table = [
                  `${rows.length} subagent${rows.length === 1 ? "" : "s"} launched.`,
                  "| task | agent | status | sessionID | summary |",
                  "| --- | --- | --- | --- | --- |",
                  ...rows.map(
                    (row) =>
                      `| ${row.task} | ${row.agent} | ${row.status} | ${"sessionID" in row && row.sessionID ? row.sessionID : "—"} | ${row.summary.replaceAll("|", "\\|")} |`,
                  ),
                  "Each running child reports back with a <background-result kind=\"subagent\"> message when it goes idle. Pass its sessionID to subagent to continue or steer it.",
                ].join("\n")
                const value = { status: "running" as const, output: table, results: rows }
                return {
                  output: value,
                  content: table,
                  metadata: { results: rows },
                }
              }

              const done = yield* launch(
                {
                  ...(input.agent === undefined ? {} : { agent: input.agent }),
                  ...(input.description === undefined ? {} : { description: input.description }),
                  ...(input.prompt === undefined ? {} : { prompt: input.prompt }),
                  ...(input.model === undefined ? {} : { model: input.model }),
                  ...(input.sessionID === undefined ? {} : { sessionID: input.sessionID }),
                  ...(input.tools === undefined ? {} : { tools: input.tools }),
                },
                "subagent",
              )
              const value = backgroundResult(done.sessionID as SessionSchema.ID)
              return {
                output: value,
                content: value.output,
                metadata: { sessionID: value.sessionID, status: value.status },
              }
            }),
        }),
      )
      .pipe(Effect.orDie)

    yield* ctx.tool.hook("execute.before", (event) =>
      Effect.sync(() => {
        if (event.tool !== name || !Predicate.isObject(event.input)) return
        if (event.input.model !== "" && event.input.sessionID !== "") return
        const input = { ...event.input }
        if (input.model === "") delete input.model
        if (input.sessionID === "") delete input.sessionID
        event.input = input
      }),
    )

    const hook = (event: SessionHooks["context"]) =>
      Effect.gen(function* () {
        const tool = event.tools[name]
        if (!tool) return
        const selected = yield* agents.resolve(event.agent)
        if (!selected) return
        const available = (yield* agents.list())
          .filter(
            (agent) =>
              agent.mode !== "primary" &&
              !agent.hidden &&
              Permission.evaluate(name, agent.id, selected.permissions).effect !== "deny",
          )
          .toSorted((a, b) => a.id.localeCompare(b.id))
        if (available.length === 0) return
        tool.description = [
          tool.description,
          "",
          "Available subagents:",
          ...available.map(
            (agent) =>
              `- ${agent.id}: ${agent.description ?? "This subagent should only be called when explicitly requested."}`,
          ),
        ].join("\n")
      })
    yield* ctx.session.hook("context", hook)
    yield* ctx.session.hook("compaction", hook)
    yield* ctx.session.hook("generate", hook)
  }),
}

/** A model a caller named as "providerID/modelID" or "providerID/modelID#variant", checked to be an available chat model. */
export const resolveModelRef = Effect.fn("SubagentTool.resolveModel")(function* (
  models: Model.Interface,
  input: string,
) {
  const ref = yield* Effect.try({
    try: () => Model.Ref.parse(input),
    catch: () =>
      new ToolFailure({
        message: `Invalid model "${input}". Use "providerID/modelID" or "providerID/modelID#variant".`,
      }),
  })
  const model = (yield* models.available()).find((model) => model.providerID === ref.providerID && model.id === ref.id)
  if (model === undefined) {
    const other = (yield* models.available(["image", "video", "decision"])).find(
      (model) => model.providerID === ref.providerID && model.id === ref.id,
    )
    return yield* new ToolFailure({
      message: other
        ? `Model "${ref.providerID}/${ref.id}" is ${other.type === "image" ? "an image" : other.type === "video" ? "a video" : "a decision"} model; subagents need a chat model. Use the models tool to find one.`
        : `Model "${ref.providerID}/${ref.id}" is not available. Use the models tool to see what is available.`,
    })
  }
  if (ref.variant !== undefined && !model.variants.some((variant) => variant.id === ref.variant))
    return yield* new ToolFailure({
      message:
        model.variants.length === 0
          ? `Model "${ref.providerID}/${ref.id}" has no variants. Omit the variant.`
          : `Variant "${ref.variant}" is not available for "${ref.providerID}/${ref.id}". Available: ${model.variants.map((variant) => variant.id).join(", ")}.`,
    })
  return ref
})
