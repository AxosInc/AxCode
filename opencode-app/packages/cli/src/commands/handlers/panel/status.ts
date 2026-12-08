import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.panel.commands.status,
  Effect.fn("cli.panel.status")(function* (input: Runtime.Input<(typeof Commands.commands.panel.commands)["status"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const status = yield* Effect.promise(() =>
      client["server.panel"].status({ location: { directory: process.cwd() } }),
    )
    if (input.json) {
      process.stdout.write(JSON.stringify(status, null, 2) + EOL)
      return
    }
    const lines = [
      `panel ${status.enabled ? "on" : "off"} \u2014 ${status.host}:${status.port} \u00b7 ${
        status.running ? "listening" : "not running"
      }`,
      `pin ${status.pinSet ? "set" : "not set"}, ${status.readOnly ? "read-only" : "read and write"}`,
      `directory ${status.directory}`,
    ]
    if (status.url !== undefined) lines.push(`open ${status.url}`)
    // The reason the listener is down is the most useful line here, so it goes last where the eye lands.
    if (status.error !== undefined) lines.push(`error: ${status.error}`)
    process.stdout.write(lines.join(EOL) + EOL)
  }),
)
