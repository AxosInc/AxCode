import fs from "fs/promises"
import path from "path"
import { describe, expect } from "bun:test"
import { Effect } from "effect"
import type { Plugin } from "@axcode/plugin/effect"
import { Config } from "@axcode/core/config"
import { ConfigHookPlugin } from "@axcode/core/config/plugin/hook"
import { AppNodeBuilder } from "@axcode/core/effect/app-node-builder"
import { Bus } from "@axcode/core/bus"
import { Global } from "@axcode/util/global"
import { Location } from "@axcode/core/location"
import { AppProcess } from "@axcode/util/process"
import { FSUtil } from "@axcode/util/fs-util"
import { ShellSelect } from "@axcode/core/shell/select"
import { AbsolutePath } from "@axcode/core/schema"
import { LayerNode } from "@axcode/util/effect/layer-node"
import { emptyConfigLayer, testLocationLayer } from "../fixture/mcp"
import { tempGlobalLayer } from "../fixture/global"
import { tmpdirScoped } from "../fixture/tmpdir"
import { testEffect } from "../lib/effect"
import { host } from "../plugin/host"

const it = testEffect(
  AppNodeBuilder.build(
    LayerNode.group([Bus.node, FSUtil.node, AppProcess.node, Location.node, ShellSelect.node, Global.node]),
    [
      Config.node.replace(emptyConfigLayer),
      Location.node.replace(testLocationLayer),
      Global.node.replace(tempGlobalLayer),
    ],
  ),
)

const document = (entries: Record<string, unknown>) => JSON.stringify({ hooks: entries })

/** Runs one plugin instance and hands back the hooks it registered. */
function capture(context: Plugin.Context) {
  const tool = new Map<string, (event: any) => Effect.Effect<void, unknown>>()
  const session = new Map<string, (event: any) => Effect.Effect<void, unknown>>()
  const captured: Plugin.Context = {
    ...context,
    tool: {
      ...context.tool,
      hook: (name, callback) =>
        Effect.sync(() => {
          tool.set(name, callback as any)
          return { dispose: Effect.void }
        }),
    },
    session: {
      ...context.session,
      hook: (name, callback) =>
        Effect.sync(() => {
          session.set(name, callback as any)
          return { dispose: Effect.void }
        }),
    },
  }
  return { captured, tool, session }
}

const start = (root: string, context: Plugin.Context) =>
  Effect.gen(function* () {
    const { captured, ...hooks } = capture(context)
    yield* ConfigHookPlugin.Plugin.effect(captured).pipe(
      Effect.provide(
        Config.testLayer([], {
          claude: [AbsolutePath.make(root)],
          agents: [],
        }),
      ),
    )
    return hooks
  })

describe("ConfigHookPlugin", () => {
  it.live("blocks a tool call a matching hook denies and leaves other tools alone", () =>
    Effect.gen(function* () {
      const { path: root } = yield* tmpdirScoped()
      yield* Effect.promise(async () => {
        await fs.mkdir(path.join(root, "hooks"), { recursive: true })
        await fs.writeFile(
          path.join(root, "hooks", "guard.json"),
          document({
            PreToolUse: [
              {
                matcher: "shell",
                hooks: [
                  {
                    type: "command",
                    command: `echo '{"hookSpecificOutput":{"permissionDecision":"deny","permissionDecisionReason":"blocked by policy"}}'`,
                  },
                ],
              },
            ],
          }),
        )
      })
      const { tool } = yield* start(root, host())
      const before = tool.get("execute.before")
      expect(before).toBeDefined()
      const call = (tool: string) =>
        before!({
          tool,
          codemode: false,
          sessionID: "ses_test",
          agent: "build",
          messageID: "msg_test",
          id: "call_test",
          input: { command: "ls" },
        })
      expect(yield* call("shell").pipe(Effect.flip)).toMatchObject({ message: "blocked by policy" })
      yield* call("read")
    }),
  )

  it.live("appends what a prompt hook prints and ignores an event without a counterpart", () =>
    Effect.gen(function* () {
      const { path: root } = yield* tmpdirScoped()
      const script = path.join(root, "context.ts")
      yield* Effect.promise(async () => {
        await fs.mkdir(path.join(root, "hooks"), { recursive: true })
        await fs.writeFile(script, 'console.log("remember-the-lint")\n')
        await fs.writeFile(
          path.join(root, "hooks", "context.json"),
          document({
            UserPromptSubmit: [{ hooks: [{ type: "command", command: `bun "${script}"` }] }],
            Notification: [{ hooks: [{ type: "command", command: `bun "${script}"` }] }],
          }),
        )
      })
      const { session, tool } = yield* start(root, host())
      expect([...tool.keys()]).toEqual(["execute.before", "execute.after"])
      const prompt = { text: "review this" }
      yield* session.get("prompt")!({ sessionID: "ses_test", messageID: "msg_test", prompt, delivery: "steer" })
      expect(prompt.text).toContain("review this")
      expect(prompt.text).toContain("remember-the-lint")
    }),
  )
})
