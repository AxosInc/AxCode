import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect, Option } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.panel.commands.pin,
  Effect.fn("cli.panel.pin")(function* (input: Runtime.Input<(typeof Commands.commands.panel.commands)["pin"]>) {
    const value = Option.getOrUndefined(input.value)
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const rotated = yield* Effect.promise(() =>
      client["server.panel"].rotatePin({
        location: { directory: process.cwd() },
        ...(value === undefined ? {} : { pin: value }),
      }),
    )
    process.stdout.write(
      [`panel pin ${rotated.pin}`, "every device already unlocked is signed out"].join(EOL) + EOL,
    )
  }),
)
