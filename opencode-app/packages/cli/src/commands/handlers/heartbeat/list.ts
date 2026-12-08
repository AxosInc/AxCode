import { OpenCode } from "@axcode/client"
import { Service } from "@axcode/client/effect/service"
import { Effect } from "effect"
import { EOL } from "node:os"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"

export default Runtime.handler(
  Commands.commands.heartbeat.commands.list,
  Effect.fn("cli.heartbeat.list")(function* (input: Runtime.Input<(typeof Commands.commands.heartbeat.commands)["list"]>) {
    const server = yield* ServerConnection.resolve()
    const client = OpenCode.make({ baseUrl: server.endpoint.url, headers: Service.headers(server.endpoint) })
    const status = yield* Effect.promise(() =>
      client["server.heartbeat"].status({ location: { directory: process.cwd() } }),
    )
    const alerts = input.all ? status.data.alerts : status.data.alerts.filter((alert) => !alert.acked)
    if (input.json) {
      process.stdout.write(JSON.stringify(alerts, null, 2) + EOL)
      return
    }
    if (alerts.length === 0) {
      process.stdout.write("no heartbeat alerts" + EOL)
      return
    }
    process.stdout.write(
      alerts
        .map((alert) => {
          const head = `${alert.id}  ${alert.target}  ${new Date(alert.at).toLocaleString()}  ${alert.acked ? "[acked] " : ""}${alert.summary}`
          return alert.detail ? `${head}${EOL}  ${alert.detail.replaceAll("\n", EOL + "  ")}` : head
        })
        .join(EOL) + EOL,
    )
  }),
)
