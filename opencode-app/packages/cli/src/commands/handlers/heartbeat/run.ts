import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.heartbeat.commands.run,
  Effect.fn("cli.heartbeat.run")(function* (input: Runtime.Input<(typeof Commands.commands.heartbeat.commands)["run"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const result = yield* Effect.promise(() =>
      client["server.heartbeat"].run({ location: { directory: process.cwd() }, id: input.id }),
    )
    const decision = result.data
    if (input.json) {
      process.stdout.write(JSON.stringify(decision, null, 2) + EOL)
      return
    }
    const lines = [`${decision.attention ? "needs attention" : "quiet"}: ${decision.summary}`]
    for (const check of decision.results) lines.push(`  ${check.attention ? "*" : "-"} ${check.type}: ${check.summary}`)
    process.stdout.write(lines.join(EOL) + EOL)
  }),
)
