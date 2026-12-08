import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.remote.commands.status,
  Effect.fn("cli.remote.status")(function* (input: Runtime.Input<(typeof Commands.commands.remote.commands)["status"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const status = yield* Effect.promise(() =>
      client["server.remote"].status({ location: { directory: process.cwd() } }),
    )
    if (input.json) {
      process.stdout.write(JSON.stringify(status, null, 2) + EOL)
      return
    }
    const lines = [
      `bots ${status.enabled ? "on" : "off"} \u2014 prefix "${status.prefix}", polling every ${status.poll}`,
    ]
    if (status.bots.length === 0) lines.push("no bots configured")
    for (const bot of status.bots) {
      const allowed = bot.allow.length === 0 ? "no allow list, so it answers nobody" : `${bot.allow.length} allowed`
      lines.push(`  ${bot.type} \u00b7 ${bot.running ? "polling" : "not polling"} \u00b7 ${allowed}`)
      // A stopped loop keeps its reason here; a token never appears in it.
      if (bot.error !== undefined) lines.push(`    ${bot.error}`)
    }
    process.stdout.write(lines.join(EOL) + EOL)
  }),
)
