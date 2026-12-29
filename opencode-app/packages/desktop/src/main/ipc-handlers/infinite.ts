import { Effect, Exit, Fiber } from "effect"
import { InfiniteRpcs } from "../../shared/ipc-rpc/infinite"
import {
  applyMode,
  autoConnect,
  cutToNone,
  routeInstalled,
  switchMode,
  setAutoRoute,
  checkIp,
  clearBurned,
  fetchList,
  diagnosticsLogs,
  getMode,
  getOptions,
  getTokenStats,
  autoStatus,
  huntIp,
  agentsMdDeletePreset,
  agentsMdReset,
  agentsMdSavePreset,
  agentsMdPresetContent,
  agentsMdSetContent,
  agentsMdSetEnabled,
  agentsMdState,
  forceUnlock,
  lock,
  lockHolder,
  onPendingChanged,
  pending,
  resumeSession,
  sessionModel,
  setOptions,
  startWatch,
  syncPending,
  syncWarpPool,
  type Result,
} from "../infinite/infinite"
import { voiceTyping } from "../infinite/dictate"
import { sendContinue } from "../infinite/continue-session"
import { install, plan } from "../infinite/install"
import { wireResult } from "../infinite/ipc-result"
import { deepaiLogin, providerStatus, saveProviders } from "../infinite/providers"
import { BackgroundService, customChannelFile, registrationFile } from "../service/background-service"
import { DesktopCli } from "../service/desktop-cli"
import { DesktopStorage } from "../storage"

// The RPC schema carries the engine as a string; only the three real values reach the saved settings.
const warpEngineOf = (value: string): "auto" | "client" | "builtin" =>
  value === "client" || value === "builtin" ? value : "auto"

export const infiniteHandlers = InfiniteRpcs.toLayer(
  Effect.gen(function* () {
    const background = yield* BackgroundService.Service
    const desktopCli = yield* DesktopCli.Service
    const storage = yield* DesktopStorage.Service
    const runFork = Effect.runForkWith(yield* Effect.context())

    // This CLI registers under its own channel name, so stopping must look in that file, not the default one.
    const stopService = Effect.gen(function* () {
      const cli = yield* desktopCli.resolve
      yield* Effect.tryPromise(async () => {
        const client = await import("@axcode/client/service")
        await client.Service.stop({ file: registrationFile() ?? customChannelFile(cli.version) })
      })
    })
    const startService = Effect.asVoid(background.reconnect)

    // The service reads its proxy environment once, at start. That environment is derived from the
    // saved mode, so the mode has to be written before the service starts: running the two together
    // started the service against the previous mode (pool off when switching into WARP, and the WARP
    // proxy still on after switching to None). The restart runs even when the switch threw, because a
    // stopped service is no chats at all. The pool switch is then applied to whichever service ended
    // up running, because a restart can adopt the process that was already there.
    const withService = (network: () => Promise<Result>) =>
      Effect.gen(function* () {
        const attempted = yield* Effect.result(Effect.tryPromise(network))
        yield* startService
        yield* Effect.promise(() => syncWarpPool())
        if (attempted._tag === "Failure") return yield* Effect.fail(attempted.failure)
        return attempted.success
      })

    // One action at a time: the lock is taken before anything is stopped. The name goes into the message, so a busy
    // answer says what is busy, and the timeout guarantees the lock is released even if the body never settles.
    // The action currently owning the lock, so Stop can interrupt it instead of only waiting for the four-minute
    // timeout. Interruption runs the finalizers, including the lock release.
    let active: Fiber.Fiber<Result, unknown> | undefined
    const guarded = (name: string, body: Effect.Effect<Result, unknown>, allowInfinite = false): Effect.Effect<Result> => {
      const release = lock(name)
      if (!release) return Effect.succeed({ ok: false, message: `Another action is still running: ${lockHolder()}.` })
      const run = body.pipe(
        Effect.timeoutOrElse({
          duration: allowInfinite && getOptions().rotateForever ? "24 hours" : "4 minutes",
          orElse: () =>
            Effect.succeed<Result>({ ok: false, message: `${name} took too long and was released. Try again.` }),
        }),
        Effect.catch((error) =>
          Effect.succeed<Result>({ ok: false, message: error instanceof Error ? error.message : String(error) }),
        ),
        Effect.ensuring(Effect.sync(release)),
      )
      return Effect.gen(function* () {
        // The work runs detached and only the wait for it is interruptible: Stop frees the caller, but the lock is
        // held until the native call really settles, so no second action can start next to it.
        const fiber = yield* Effect.forkChild(Fiber.join(runFork(run)), { startImmediately: true })
        active = fiber
        const exit = yield* Fiber.await(fiber)
        if (active === fiber) active = undefined
        return Exit.isSuccess(exit) ? exit.value : { ok: false, message: `${name} stopped.` }
      })
    }

    // "AUTO" is the engine's ordered search (WARP, Psiphon, Lantern, then Direct), shared with Rune.
    // Any other mode is picked by name, and turns Auto's fallback off.
    const setModeFlow = (mode: Parameters<typeof applyMode>[0] | "AUTO") =>
      guarded(`switching to ${mode}`,
        Effect.gen(function* () {
          if (mode === "AUTO") {
            yield* stopService
            return yield* withService(() => autoConnect())
          }
          yield* stopService
          // The engine's switch, the same one Rune runs: an active mode that answers is left alone, the old mode is
          // put down (Mullvad or Windscribe disconnect), and of two quick clicks the newest wins.
          const result = yield* withService(() => switchMode(mode))
          // Only a pick that worked leaves Auto; a failed one keeps Auto's fallback.
          if (result.ok) setAutoRoute(false)
          // A newer click (or None) took over: that pick wins, no Auto fallback behind this one.
          if (result.ok || "superseded" in result || !getOptions().autoRoute) return result
          // The switch already left Auto's route and saved the failed mode, so Auto connects again.
          yield* stopService
          const auto = yield* withService(() => autoConnect())
          return { ...auto, message: `${result.message} ${auto.message}` }
        }),
      )

    // None always works, even while another action holds the lock: the engine supersedes that action and puts
    // everything down at once, so None never waits behind it (or behind Stop, which cannot cancel the native call).
    const noneFlow = () =>
      Effect.gen(function* () {
        yield* stopService
        return yield* withService(() => cutToNone())
      }).pipe(
        Effect.catch((error) =>
          Effect.succeed<Result>({ ok: false, message: error instanceof Error ? error.message : String(error) }),
        ),
      )

    // "New IP": rotates the route in use and tests the new address on a throwaway probe session, so a press
    // reports an address that really answers instead of one that is already spent. With nothing connected it
    // connects the same route the Auto button takes first.
    const newIpFlow = () =>
      guarded("getting a new IP",
        Effect.gen(function* () {
          const cli = yield* desktopCli.resolve
          const mode = getMode()
          if (!mode || mode === "NONE") {
            // Direct has no IP to change. Auto searches for a route again; a picked Direct stays Direct.
            if (!getOptions().autoRoute)
              return { ok: false, message: "None is a direct connection: it has no IP to change. Pick a route first." } satisfies Result
            yield* stopService
            return yield* withService(() => autoConnect())
          }
          return yield* withService(() => huntIp(cli.command, true))
        }),
        true,
      )

    // Auto-rotate keeps the session and the service running. The IPs are tried on throwaway probe sessions; the chat
    // is only touched once one works, so a failed rotation never blanks the conversation or logs the account out.
    const limitFlow = (sessionID: string) =>
      guarded("recovering from the free limit",
        Effect.gen(function* () {
          const started = Date.now()
          autoStatus("free limit reached, changing the IP…")
          // The hunt probes with the CLI itself, so the account the chat will use is what gets tested: an IP that
          // answers "limit" is rejected and the next one is tried, instead of handing the chat an exit already spent.
          const cli = yield* desktopCli.resolve
          // Test the same model and allowance the chat uses, on a temporary session, even in fast mode.
          const model = yield* Effect.promise(() => sessionModel(sessionID).catch(() => undefined))
          const net = yield* Effect.tryPromise(() => huntIp(cli.command, true, model))
          if (!net.ok) return net

          if (sessionID) pending.add(sessionID)
          const chats = [...pending]
          pending.clear()
          // The list is now in `chats`: nothing waits in storage either, so a restart cannot replay this rotation.
          syncPending()
          const seconds = ((Date.now() - started) / 1000).toFixed(1)
          if (!chats.length) {
            autoStatus(`new IP ${net.ip ?? ""} works in ${seconds}s, no chat to resume`, true)
            return net
          }
          autoStatus(`new IP ${net.ip ?? ""} works, resuming ${chats.length} chat(s)…`)
          // The engine's resume continues the run that stopped. A subagent's run is not always one it can pick up
          // again, so a refused resume gets the same answer a user would give: one `continue` prompt, on the new
          // address, which the server runs as the next step.

          const results = yield* Effect.promise(() =>
            Promise.all(
              chats.map((id) =>
                resumeSession(id)
                  .catch(() => false)
                  .then((resumed) => resumed || sendContinue(id)),
              ),
            ),
          )
          const sent = results.filter(Boolean).length
          console.info(`[auto-rotate] ${chats.length} chat(s) resumed in ${seconds}s (${sent} resumed)`)
          autoStatus(
            sent === chats.length
              ? `new IP ${net.ip ?? ""} in ${seconds}s, ${sent} chat(s) resumed`
              : `new IP ${net.ip ?? ""} in ${seconds}s, ${sent} of ${chats.length} chat(s) resumed`,
            true,
          )
          return net
        }),
      )

    // Failed hunts in a row. The chats stay waiting and are retried a little later, then reported for the user.
    let failedHunts = 0
    const trigger = startWatch((sessionID) =>
      void runFork(
        limitFlow(sessionID).pipe(
          Effect.tap((net) =>
            Effect.sync(() => {
              if (net.ok) {
                failedHunts = 0
                // A chat that reached the limit while this rotation was resuming the others starts its own rotation.
                if (pending.size) trigger("chats waiting")
                return
              }
              if ((net as { stopped?: boolean }).stopped) {
                failedHunts = 0
                pending.clear()
                return
              }
              if (!pending.size) return
              if (failedHunts < 3) {
                failedHunts++
                autoStatus(`no working IP (${net.message}), retrying in 60 s (${failedHunts}/3)`)
                setTimeout(() => trigger("retry after a failed IP"), 60_000)
                return
              }
              failedHunts = 0
              autoStatus(`no working IP after 3 tries: send "continue" yourself in ${pending.size} chat(s)`, true)
              pending.clear()
              syncPending()
            }),
          ),
        ),
      ),
      // The chat is retrying the free limit itself: change the IP and test it on a throwaway session, so the
      // resend goes out on an address that answers instead of the next spent one in the pool.
      () =>
        void runFork(
          guarded(
            "changing the IP",
            Effect.gen(function* () {
              const cli = yield* desktopCli.resolve
              const started = Date.now()
              const net = yield* Effect.tryPromise(() => huntIp(cli.command, true))
              const seconds = ((Date.now() - started) / 1000).toFixed(1)
              autoStatus(
                net.ok ? `new IP ${net.ip ?? ""} in ${seconds}s, the chat resends on it` : `IP change failed: ${net.message}`,
                true,
              )
              return net
            }),
            true,
          ),
        ),
    )

    // Recovery outlives the window that started it. The chats waiting for a new address are written to the desktop's
    // own SQLite state as they change, so a launch that follows a closed window (or a crash) knows which chats were
    // still waiting and rotates for them again instead of leaving them stopped.
    const recoveryName = "infinite.recovery"
    const storedPending = () => {
      try {
        const ids = JSON.parse(storage.state.get(recoveryName, "sessions") ?? "[]") as unknown
        return Array.isArray(ids) ? ids.filter((id): id is string => typeof id === "string" && id.length > 0) : []
      } catch {
        return []
      }
    }
    onPendingChanged((ids) => storage.state.set(recoveryName, "sessions", JSON.stringify(ids)))
    const recoveredPending = storedPending()
    if (recoveredPending.length > 0) {
      for (const id of recoveredPending) pending.add(id)
      // Let the service and the sidecar come up first: the rotation probes with the CLI and resumes through the server.
      setTimeout(() => trigger("recovery after restart"), 10_000)
    }

    // A provider file that is unreadable, a network failure or a rejected sign-in is an answer, not an IPC defect:
    // the dialog shows the message instead of the window's "Desktop IPC handler failed" page.
    const recover = <A>(effect: Effect.Effect<A>, fallback: A) =>
      effect.pipe(Effect.catchCause(() => Effect.succeed(fallback)))
    const emptyProviders = {
      deepai: false,
      deepaiKey: false,
      omniroute: false,
      omnirouteKey: false,
      omnirouteUrl: "",
    }

    return InfiniteRpcs.of({
      InfiniteGetMode: () => Effect.sync(getMode),
      InfiniteDiagnosticsLogs: () => Effect.sync(diagnosticsLogs),
      InfiniteSetMode: ({ mode }) => (mode === "NONE" ? noneFlow() : setModeFlow(mode)).pipe(Effect.map(wireResult)),
      InfiniteNewIp: () => newIpFlow().pipe(Effect.map(wireResult)),
      InfiniteProvidersStatus: () => recover(Effect.promise(() => providerStatus()), emptyProviders),
      InfiniteProvidersSave: (input: { deepaiKey: string; omnirouteUrl: string; omnirouteKey: string }) =>
        Effect.gen(function* () {
          const saved = yield* recover(
            Effect.promise(() => saveProviders(input)),
            { ok: false, message: "The provider settings could not be saved." } satisfies Result,
          )
          if (saved.ok) yield* background.reconnect.pipe(Effect.catchCause(() => Effect.void))
          return saved
        }),
      InfiniteProvidersDeepAILogin: () =>
        Effect.gen(function* () {
          const result = yield* recover(
            Effect.promise(() => deepaiLogin()),
            { ok: false, message: "The DeepAI sign-in could not be completed." } satisfies Result,
          )
          if (result.ok) yield* background.reconnect.pipe(Effect.catchCause(() => Effect.void))
          return result
        }),
      InfiniteStop: () =>
        Effect.gen(function* () {
          pending.clear()
          const fiber = active
          active = undefined
          const unlocked = forceUnlock()
          if (fiber) {
            yield* Fiber.interrupt(fiber)
            return { ok: true, message: `Stopped ${unlocked || "the action"}.` }
          }
          return { ok: true, message: unlocked ? `Stopped ${unlocked}.` : "Nothing was running." }
        }).pipe(Effect.map(wireResult)),
      InfiniteAutoRotate: ({ sessionID }) => Effect.sync(() => trigger("limit reached", sessionID)),
      InfiniteFetchList: ({ url }) => Effect.promise(() => fetchList(url)),
      InfiniteAgentsMdState: () => Effect.sync(agentsMdState),
      InfiniteAgentsMdSetEnabled: ({ enabled }) => Effect.sync(() => agentsMdSetEnabled(enabled)),
      InfiniteAgentsMdSetContent: ({ content }) => Effect.sync(() => agentsMdSetContent(content)),
      InfiniteAgentsMdReset: () => Effect.sync(agentsMdReset),
      InfiniteAgentsMdSavePreset: ({ name, content }) => Effect.sync(() => agentsMdSavePreset(name, content)),
      InfiniteAgentsMdDeletePreset: ({ id }) => Effect.sync(() => agentsMdDeletePreset(id)),
      InfiniteAgentsMdPresetContent: ({ id }) => Effect.sync(() => agentsMdPresetContent(id)),
      InfiniteDictate: () => Effect.promise(voiceTyping).pipe(Effect.map(wireResult)),
      InfiniteClearBurned: () => Effect.promise(clearBurned).pipe(Effect.map(wireResult)),
      InfiniteCheckIp: () => Effect.promise(checkIp).pipe(Effect.map(wireResult)),
      InfiniteGetOptions: () => Effect.sync(getOptions),
      InfiniteGetTokenStats: () => Effect.sync(getTokenStats),
      InfiniteSetOptions: (options) =>
        Effect.gen(function* () {
          // The sidecar reads OPENCODE_WARP_POOL once, when it starts, so the builtin tunnel pool only
          // turns on (or off) through a restart. Restarting here keeps the chats on the same port instead
          // of leaving them on a process that still answers from the machine's own address.
          const previous = getOptions()
          const pooled = getMode() === "WARP" && previous.warpEngine === "builtin"
          const previousLimit = previous.contextLimit ?? null
          const next = yield* Effect.promise(() =>
            setOptions({ ...options, warpEngine: warpEngineOf(options.warpEngine) }).then(getOptions),
          )
          const limitChanged = (next.contextLimit ?? null) !== previousLimit
          if (limitChanged || (getMode() === "WARP" && next.warpEngine === "builtin") !== pooled) {
            yield* stopService.pipe(Effect.ignore)
            yield* startService.pipe(Effect.ignore)
          }
          yield* Effect.promise(() => syncWarpPool()).pipe(Effect.ignore)
          return next
        }),
      InfiniteToolPlan: ({ tool }) =>
        tool === "WARP" || tool === "WIREGUARD"
          ? Effect.promise(() => plan(tool))
          : Effect.promise(() => routeInstalled(tool).catch(() => false)).pipe(Effect.map((installed) => ({ installed }))),
      InfiniteToolInstall: ({ tool, confirmed }) => Effect.promise(() => install(tool, confirmed)).pipe(Effect.map(wireResult)),
    })
  }),
)
