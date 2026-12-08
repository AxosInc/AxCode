import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.heartbeat.commands.ack,
  Effect.fn("cli.heartbeat.ack")(function* (input: Runtime.Input<(typeof Commands.commands.heartbeat.commands)["ack"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const result = yield* Effect.promise(() =>
      client["server.heartbeat"].ack({ location: { directory: process.cwd() }, id: input.id }),
    )
    process.stdout.write((result.data.acked ? `acknowledged ${result.data.id}` : `no alert ${result.data.id}`) + EOL)
  }),
)
