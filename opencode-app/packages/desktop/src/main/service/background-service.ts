import { app } from "electron"
import type { Endpoint } from "@axcode/client/service"
import nodePath from "node:path"
import { Context, Effect, FileSystem, Layer, Option, Path, Schema } from "effect"
import { cleanupProbeSessions, prepareMode, serviceEnv } from "../infinite/infinite"
import { SidecarChanged } from "../../shared/ipc-rpc/events"
import { CHANNEL } from "../constants"
import { emitIpcEvent } from "../ipc-events"
import { ApplicationLifecycle } from "../lifecycle"
import { endsApp } from "../lifecycle/machine"
import { Shutdown } from "../lifecycle/shutdown"
import { getRendererWindows } from "../windows"
import { BackgroundServiceMachine } from "./background-service-machine"
import { cleanStages } from "./cli-stages"
import { keptStages, serviceVersion, shouldRetryEnsure } from "./cli-version"
import { DesktopCli } from "./desktop-cli"
import { getKeepServiceRunning } from "./keep-running"
import { SidecarCredentials } from "./sidecar-credentials"
import { takeSidecarProbe } from "./sidecar-probe"
import { DatabaseRecovery } from "./database-recovery"
import { StaleProcesses } from "./stale-processes"
import { staleRoots } from "./stale-roots"

export * as BackgroundService from "./background-service"

const RegisteredService = Schema.Struct({ version: Schema.optional(Schema.String) })

export interface Interface {
  readonly connection: Effect.Effect<SidecarCredentials.Data>
  readonly reconnect: Effect.Effect<SidecarCredentials.Data>
}

export class Service extends Context.Service<Service, Interface>()("opencode/desktop/BackgroundService") {}

export const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const context = yield* Effect.context<FileSystem.FileSystem | Path.Path | DesktopCli.Service>()
    const lifecycle = yield* ApplicationLifecycle.Service
    const shutdown = yield* Shutdown.Service

    const probed = { current: false }
    const machine = yield* BackgroundServiceMachine.make({
      probe: probe(probed).pipe(Effect.provide(context)),
      ensure: (mode) => ensure(mode, probed).pipe(Effect.provide(context)),
      publish: (data) => {
        SidecarCredentials.set(data)
        void cleanupProbeSessions().catch(() => undefined)
        const event = new SidecarChanged({ url: data.url })
        getRendererWindows().forEach((win) => emitIpcEvent(win.webContents, event))
      },
    })

    const remove = yield* shutdown.add({
      stop: Effect.suspend(() =>
        endsApp(lifecycle.state()) && !getKeepServiceRunning()
          ? machine.dispose.pipe(Effect.andThen(stop()), Effect.provide(context))
          : Effect.void,
      ),
      resume: Effect.void,
    })

    yield* Effect.addFinalizer(() => Effect.sync(remove))

    return Service.of(machine)
  }),
)

const probe = Effect.fn("BackgroundService.probe")(function* (state: { current: boolean }) {
  const service = yield* Effect.promise(takeSidecarProbe)

  if (!service) return undefined
  const setup = yield* prepare("initial")
  const adopted = yield* adopt(setup, service, true)
  state.current = true
  return adopted.credentials
})

const ensure = Effect.fn("BackgroundService.ensure")(function* (
  mode: BackgroundServiceMachine.ConnectMode,
  state: { current: boolean },
) {
  const runFork = Effect.runForkWith(yield* Effect.context<FileSystem.FileSystem | Path.Path>())
  const setup = yield* prepare(mode)
  yield* Effect.promise(() => prepareMode().catch(() => undefined))
  const adopted = state.current
  state.current = false
  if (mode === "initial" && !adopted) {
    const stopped = yield* StaleProcesses.recover(staleRoots()).pipe(Effect.catch(() => Effect.succeed([])))
    if (stopped.length) yield* Effect.logInfo("stopped leftover CLIs before starting", { pids: stopped })
  }

  const run = (version = setup.version) =>
    setup.client.Service.ensure({
      file: setup.file,
      version,
      env: serviceEnv(),
      command: [
        ...setup.cli.command,
        "serve",
        "--service",
        ...(setup.isolated ? ["--hostname", "0.0.0.0", "--port", String(0x0c0d)] : []),
      ],
      onStart: (reason, previousVersion) =>
        runFork(Effect.logInfo("v2 CLI background service starting", { reason, previousVersion })),
    })

  const service = yield* Effect.tryPromise(() =>
    run().catch((error) => {
      if (!shouldRetryEnsure(setup.version, error instanceof Error ? error.message : String(error))) throw error

      return run(setup.cli.version)
    }),
  ).pipe(
    Effect.catch((error) => {
      const message = error instanceof Error ? error.message : String(error)
      if (!DatabaseRecovery.looksLikeForeignDatabase(message)) return Effect.fail(error)

      return Effect.gen(function* () {
        yield* Effect.logWarning("background service found an unusable database, moving it aside", { message })
        const moved = yield* Effect.promise(() => DatabaseRecovery.quarantine({ binary: setup.cli.binary }))
        if (moved.length === 0) return yield* Effect.fail(error)

        yield* Effect.logInfo("retrying the background service with a fresh database", { moved })
        return yield* Effect.tryPromise(() => run())
      })
    }),
    Effect.catch((error) => {
      const message = error instanceof Error ? error.message : String(error)
      if (!StaleProcesses.looksLikeStaleProcess(message)) return Effect.fail(error)

      return Effect.gen(function* () {
        yield* Effect.logWarning("background service could not start, checking for a leftover CLI", { message })
        const stopped = yield* StaleProcesses.recover(staleRoots())
        if (stopped.length === 0) return yield* Effect.fail(error)

        yield* Effect.logInfo("retrying the background service after stopping a leftover CLI", { pids: stopped })
        return yield* Effect.tryPromise(() => run())
      })
    }),
  )

  const ready = yield* adopt(setup, service, false)

  if (mode === "initial" && (app.isPackaged || setup.isolated) && setup.cli.binary && ready.runningVersion)
    runFork(
      cleanStages(setup.cli.binary, { keep: keptStages(setup.cli.version, ready.runningVersion) }).pipe(
        Effect.catch((error) => Effect.logError("failed to clean staged v2 CLIs", { error })),
      ),
    )

  return ready.credentials
})

const stop = Effect.fn("BackgroundService.stop")(function* () {
  const client = yield* Effect.promise(() => import("@axcode/client/service"))
  yield* Effect.logInfo("stopping v2 background service on quit")
  const desktopCli = yield* DesktopCli.Service
  const cli = yield* desktopCli.resolve
  const file = registrationFile() ?? customChannelFile(cli.version)
  yield* Effect.tryPromise(() => client.Service.stop({ file, pty: "clear" })).pipe(
    Effect.catch((error) => Effect.logError("failed to stop v2 background service on quit", { error })),
  )
})

const prepare = Effect.fn("BackgroundService.prepare")(function* (mode: BackgroundServiceMachine.ConnectMode) {
  yield* Effect.logInfo("starting v2 background service")
  const desktopCli = yield* DesktopCli.Service
  const isolated = !app.isPackaged && process.env.OPENCODE_DESKTOP_ISOLATED_SERVER === "1"
  const cli = yield* desktopCli.resolve
  const version = serviceVersion({ channel: CHANNEL, isolated, mode, version: cli.version })

  if (isolated) process.env.XDG_STATE_HOME = app.getPath("userData")
  const client = yield* Effect.promise(() => import("@axcode/client/service"))

  const file = registrationFile() ?? customChannelFile(cli.version)

  return { cli, client, file, isolated, version }
})

export function customChannelFile(version: string) {
  const stamped = /^0\.0\.0-(.+)-\d{12}$/.exec(version)?.[1]
  const channel = stamped ?? CHANNEL
  if (channel === "latest" || channel === "dev" || channel === "beta" || channel === "next") return undefined
  if (channel.startsWith("dev-")) return undefined
  return nodePath.join(
    process.env.XDG_STATE_HOME ?? nodePath.join(app.getPath("home"), ".local", "state"),
    "axcode",
    `service-${channel.replace(/[^a-zA-Z0-9._-]/g, "-")}.json`,
  )
}

export function registrationFile() {
  return process.env.OPENCODE_DESKTOP_SERVER_CHANNEL === "local"
    ? nodePath.join(
        process.env.XDG_STATE_HOME ?? nodePath.join(app.getPath("home"), ".local", "state"),
        "axcode",
        "service-local.json",
      )
    : undefined
}

const adopt = Effect.fn("BackgroundService.adopt")(function* (
  setup: Effect.Success<ReturnType<typeof prepare>>,
  service: Endpoint,
  probed: boolean,
) {
  const fs = yield* FileSystem.FileSystem

  if (service.auth?.type !== "basic") throw new Error("V2 CLI background service did not provide authentication")
  const url = new URL(service.url)

  if (url.hostname === "0.0.0.0") url.hostname = "127.0.0.1"

  const runningVersion = yield* fs.readFileString(setup.file ?? setup.client.fallback()).pipe(
    Effect.map(
      (text) =>
        Option.getOrUndefined(Schema.decodeUnknownOption(Schema.fromJsonString(RegisteredService))(text))?.version,
    ),
    Effect.orElseSucceed(() => undefined),
  )

  yield* Effect.logInfo("v2 CLI background service ready", {
    version: setup.version,
    runningVersion,
    probed,
    ...endpoint(url.origin),
  })

  return {
    credentials: { url: url.origin, password: service.auth.password } satisfies SidecarCredentials.Data,
    runningVersion,
  }
})

function endpoint(url: string | undefined) {
  if (!url || !URL.canParse(url)) return {}
  const parsed = new URL(url)

  return { url, hostname: parsed.hostname, port: parsed.port }
}
