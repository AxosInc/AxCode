import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect, Option } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.panel.commands.set,
  Effect.fn("cli.panel.set")(function* (input: Runtime.Input<(typeof Commands.commands.panel.commands)["set"]>) {
    const enabled = Option.getOrUndefined(input.enabled)
    const host = Option.getOrUndefined(input.host)
    const port = Option.getOrUndefined(input.port)
    const readOnly = Option.getOrUndefined(input["read-only"])
    const directory = Option.getOrUndefined(input.directory)
    if ([enabled, host, port, readOnly, directory].every((value) => value === undefined)) {
      process.stderr.write("Nothing to change. Pass --enabled, --host, --port, --read-only or --directory." + EOL)
      process.exitCode = 1
      return
    }
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const config = yield* Effect.promise(() =>
      client["server.panel"].update({
        location: { directory: process.cwd() },
        ...(enabled === undefined ? {} : { enabled }),
        ...(host === undefined ? {} : { host }),
        ...(port === undefined ? {} : { port }),
        ...(readOnly === undefined ? {} : { readOnly }),
        ...(directory === undefined ? {} : { directory }),
      }),
    )
    const lines = [
      `panel ${config.enabled ? "on" : "off"} \u2014 ${config.host}:${config.port}`,
      `pin ${config.pinSet ? "set" : "not set"}, ${config.readOnly ? "read-only" : "read and write"}`,
      `directory ${config.directory}`,
    ]
    // A host or port change needs a restart, so say so rather than let the next status read look stale.
    if (host !== undefined || port !== undefined || enabled !== undefined)
      lines.push("restart the server for the listener change to apply")
    process.stdout.write(lines.join(EOL) + EOL)
  }),
)
