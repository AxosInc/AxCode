import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect, Option } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.marketplace.commands.update,
  Effect.fn("cli.marketplace.update")(function* (input: Runtime.Input<(typeof Commands.commands.marketplace.commands)["update"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const result = yield* Effect.promise(() =>
      client["server.marketplace"].update({
        location: { directory: process.cwd() },
        name: Option.getOrUndefined(input.name),
      }),
    )
    const lines = result.data.changes.map((change) => `updated: ${change.name} (${change.files.length} files)`)
    process.stdout.write((lines.length === 0 ? "everything installed is current" : lines.join(EOL)) + EOL)
  }),
)
