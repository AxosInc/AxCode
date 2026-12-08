import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect, Option } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.marketplace.commands.preview,
  Effect.fn("cli.marketplace.preview")(function* (input: Runtime.Input<(typeof Commands.commands.marketplace.commands)["preview"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const result = yield* Effect.promise(() =>
      client["server.marketplace"].preview({
        location: { directory: process.cwd() },
        name: input.name,
        source: Option.getOrUndefined(input.source),
      }),
    )
    const preview = result.data
    if (input.json) {
      process.stdout.write(JSON.stringify(preview, null, 2) + EOL)
      return
    }
    const lines = [
      `${preview.item.name}${preview.item.version ? ` ${preview.item.version}` : ""} \u2014 ${preview.item.status}`,
      `writes into ${preview.directory}`,
    ]
    if (preview.item.description) lines.push(preview.item.description)
    for (const file of preview.files) lines.push(`  ${file.kind}: ${file.path}${file.target ? ` -> ${file.target}` : ""}`)
    for (const note of preview.notes) lines.push(`  note: ${note}`)
    process.stdout.write(lines.join(EOL) + EOL)
  }),
)
