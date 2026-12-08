import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect, Option } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.marketplace.commands.install,
  Effect.fn("cli.marketplace.install")(function* (input: Runtime.Input<(typeof Commands.commands.marketplace.commands)["install"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const result = yield* Effect.promise(() =>
      client["server.marketplace"].install({
        location: { directory: process.cwd() },
        name: input.name,
        source: Option.getOrUndefined(input.source),
        force: input.force,
      }),
    )
    const change = result.data
    const lines = [`${change.changed ? "installed" : "nothing to install"}: ${change.name}`]
    for (const file of change.files) lines.push(`  ${file}`)
    if (change.mcp.length > 0) lines.push(`  mcp servers: ${change.mcp.join(", ")}`)
    for (const note of change.notes) lines.push(`  note: ${note}`)
    process.stdout.write(lines.join(EOL) + EOL)
  }),
)
