import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.marketplace.commands.remove,
  Effect.fn("cli.marketplace.remove")(function* (input: Runtime.Input<(typeof Commands.commands.marketplace.commands)["remove"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const result = yield* Effect.promise(() =>
      client["server.marketplace"].remove({ location: { directory: process.cwd() }, name: input.name }),
    )
    const change = result.data
    const lines = [`removed: ${change.name}`]
    for (const file of change.files) lines.push(`  ${file}`)
    if (change.mcp.length > 0) lines.push(`  mcp servers removed: ${change.mcp.join(", ")}`)
    for (const note of change.notes) lines.push(`  note: ${note}`)
    process.stdout.write(lines.join(EOL) + EOL)
  }),
)
