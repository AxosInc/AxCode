import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.marketplace.commands.status,
  Effect.fn("cli.marketplace.status")(function* (input: Runtime.Input<(typeof Commands.commands.marketplace.commands)["status"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const result = yield* Effect.promise(() =>
      client["server.marketplace"].status({ location: { directory: process.cwd() } }),
    )
    const status = result.data
    if (input.json) {
      process.stdout.write(JSON.stringify(status, null, 2) + EOL)
      return
    }
    const lines = [
      `marketplace ${status.enabled ? "on" : "off"} \u2014 scope ${status.scope}, writing to ${status.directory}`,
      `sources: ${status.sources.length === 0 ? "none configured" : status.sources.join(", ")}`,
      `auto-update ${status.autoUpdate ? "on" : "off"}, install scripts ${status.allowScripts ? "allowed" : "blocked"}`,
    ]
    if (status.installed.length === 0) lines.push("nothing installed")
    for (const item of status.installed) {
      const version = item.version === undefined ? "" : ` ${item.version}`
      lines.push(`  ${item.name}${version} \u00b7 ${item.scope} \u00b7 ${item.files.length} files`)
    }
    process.stdout.write(lines.join(EOL) + EOL)
  }),
)
