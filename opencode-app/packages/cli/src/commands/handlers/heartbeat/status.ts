import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"
import { statusText } from "./common"

export default Runtime.handler(
  Commands.commands.heartbeat.commands.status,
  Effect.fn("cli.heartbeat.status")(function* (input: Runtime.Input<(typeof Commands.commands.heartbeat.commands)["status"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const status = yield* Effect.promise(() =>
      client["server.heartbeat"].status({ location: { directory: process.cwd() } }),
    )
    process.stdout.write(
      (input.json ? JSON.stringify(status.data, null, 2) : statusText(status.data)) + EOL,
    )
  }),
)
