import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"
import { itemsText } from "./common"

export default Runtime.handler(
  Commands.commands.marketplace.commands.search,
  Effect.fn("cli.marketplace.search")(function* (input: Runtime.Input<(typeof Commands.commands.marketplace.commands)["search"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const query = input.query.join(" ").trim()
    const result = yield* Effect.promise(() =>
      client["server.marketplace"].search({ location: { directory: process.cwd() }, query }),
    )
    process.stdout.write((input.json ? JSON.stringify(result.data, null, 2) : itemsText(result.data)) + EOL)
  }),
)
