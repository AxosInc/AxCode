import { Config } from "@axcode/core/config"
import { Flag } from "@axcode/core/flag"
import { Global } from "@axcode/util/global"
import { PanelServer } from "../panel/server"
import { PanelSettings } from "../panel/settings"
import { ForbiddenError } from "@axcode/protocol/errors"
import { Effect } from "effect"
import { HttpApiBuilder } from "effect/http-api"
import { randomInt } from "node:crypto"
import { Api } from "../api"

/** `panel.*`: reading and changing the LAN panel's settings. The panel page itself runs on its own port. */
export const PanelHandler = HttpApiBuilder.group(Api, "server.panel", (handlers) =>
  Effect.gen(function* () {
    const available = () => Flag.Service.use((flags) => flags.enabled("panel"))

    return handlers
      .handle(
        "panel.status",
        Effect.fn("server.panel.status")(function* () {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const settings = yield* readSettings()
          const state = PanelServer.current()
          return {
            enabled: settings.enabled,
            running: state.running,
            host: settings.host,
            port: settings.port,
            pinSet: settings.pin !== undefined,
            readOnly: settings.readOnly,
            directory: settings.directory,
            ...(state.url === undefined ? {} : { url: state.url }),
            ...(state.error === undefined ? {} : { error: state.error }),
            ...(settings.enabled && state.running ? {} : refusalNote(settings)),
          }
        }),
      )
      .handle(
        "panel.update",
        Effect.fn("server.panel.update")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const config = yield* Config.Service
          if (!config.update) return yield* Effect.die(new Error("Config updates are unavailable"))
          yield* config.update({ panel: ctx.payload }).pipe(Effect.orDie)
          return view(yield* readSettings())
        }),
      )
      .handle(
        "panel.rotatePin",
        Effect.fn("server.panel.rotatePin")(function* (ctx) {
          if (!(yield* available())) return yield* Effect.fail(disabled())
          const config = yield* Config.Service
          if (!config.update) return yield* Effect.die(new Error("Config updates are unavailable"))
          const pin = ctx.payload?.pin?.trim() || String(randomInt(0, 1_000_000)).padStart(6, "0")
          yield* config.update({ panel: { pin } }).pipe(Effect.orDie)
          // The running listener checks the live value, so the rotation takes effect without a restart.
          PanelServer.setPin(pin)
          return { pin }
        }),
      )
  }),
)

const readSettings = Effect.fn("server.panel.readSettings")(function* () {
  const config = yield* Config.Service
  const global = yield* Global.Service
  return PanelSettings.fromConfig(Config.latest(yield* config.entries(), "panel"), global.home)
})

const view = (settings: PanelSettings.Settings) => ({
  enabled: settings.enabled,
  host: settings.host,
  port: settings.port,
  pinSet: settings.pin !== undefined,
  readOnly: settings.readOnly,
  directory: settings.directory,
})

/** A refusal the listener would hit, carried in the status so a settings card can show it. */
const refusalNote = (settings: PanelSettings.Settings) => {
  if (!settings.enabled) return {}
  const problem = PanelSettings.refusal(settings)
  return problem === undefined ? {} : { error: problem }
}

const disabled = () =>
  new ForbiddenError({
    message: "The panel is off. Enable it with experimental.panel, or drop -panel from OPENCODE_FLAGS.",
  })
