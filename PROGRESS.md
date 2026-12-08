# AxCode — Build Progress

Running log. Newest entry at the top. Each entry names what shipped, what it touched, and what the
gate was. A feature is done when the code exists, the docs moved with it, and the gate passed.

---

## Status board

| # | Feature | Code | Docs | Gate |
|---|---|---|---|---|
| 1 | Heartbeat & proactive triggers | done (engine, tool, HTTP, CLI, settings card) | done | passed |
| 2 | Guardrails + goal verification | done | done | passed |
| 3 | Marketplace | done (core, HTTP, CLI, settings subtab) | done | passed |
| 4 | LAN panel | done (listener, PIN guard, HTTP, CLI, settings card) | done | passed |
| 5 | Telegram + Discord bots | done (transports, closed command table, HTTP, CLI, settings card) | done | passed |
| 6 | Auto JB per model | done (config, project discovery, per-file scope, instruction source, settings tab, bar switch, presets folded in) | done | passed |
| 7 | Quiet limit recovery | done (no failure report for a limited subagent, per-session recovery state) | done | passed |
| 8 | Recovery across a restart | done (desktop list in SQLite, app marker in local storage, quiet chip in the parent) | done | passed |

---

## Log

### 2026-12-08 — A recovery survives the restart it interrupts

- **What was wrong.** Recovery lived in two places that died with the process: the desktop's `pending` set of
  chats waiting for a new address, and the app's in-memory `recoveringSessions`. Closing the window mid-rotation —
  or the app crashing — left nothing behind, so the reopened chat flashed the failure the rotation was already
  undoing and the rotation itself was never finished.
- **The desktop remembers.** `pending` now reports every change through `onPendingChanged`
  (`packages/desktop/src/main/infinite/infinite.ts`), and `ipc-handlers/infinite.ts` writes that list into the
  desktop's own SQLite state under `infinite.recovery`. A launch seeds `pending` from it and asks for a rotation
  again after ten seconds, which is enough for the sidecar to be up. The list is cleared with `syncPending()` the
  moment the chats are read into the rotation and again when three failed hunts give up, so a restart can never
  replay a rotation that already ran or announce one that failed.
- **The app remembers too.** `recoveringSessions` in `shell/infinite-state.ts` is backed by
  `opencode.infinite.recovery` in local storage: each entry carries the session and when its recovery started, a
  marker older than the five-minute recovery timeout is dropped on read, and the timeout is re-armed for whatever
  survives. A reopened window therefore holds the quiet running state for exactly as long as the recovery can
  still be in flight.
- **The parent sees the child, quietly.** The composer shows
  `{{count}} subagent recovering on a new address` while any child of the open chat is in recovery, in the muted
  warning colour rather than the danger one, and it disappears as each child's next step starts. The parent never
  reads it as a failure.
- **Build.** CLI `0.0.0-prod-202612081355` (`packages/cli/dist/cli-windows-x64-baseline/bin/axcode.exe`,
  271,026,176 bytes, SHA256 `B85D8880…`) and `packages/desktop/dist/win-unpacked/AxCode.exe` (246,706,176 bytes,
  15:03:36) bundling that CLI as `resources/axcode-cli.exe` (same hash). The renderer was rebuilt for the new
  Auto JB tab and the recovery chip. The desktop's Rust addon step (`napi` wants `libnode.dll`) fails on this
  machine, so the already-built addons in `resources/native` are what ship; the renderer and main bundles were
  built with `bunx electron-vite build`. Use `OPENCODE_CHANNEL=prod` and leave `OPENCODE_TARGET` unset for the
  desktop: `windows-x64-baseline` is a CLI target only and `pack.ts` rejects it.

### 2026-12-08 — Auto JB: a file in the project, and a scope per jailbreak

- **Why this exists.** The first Auto JB shipped wired but silent: `SessionContext` read Config through
  `Effect.serviceOption(Config.Service)` without listing `Config.node` among the node's dependencies, so
  the option was always empty, every model resolved to no file, and a jailbreak that looked switched on
  carried nothing. That fix reached the tree first; this pass makes the feature worth switching on.
- **A file in the project, no settings needed.** `SessionAutoJb.make` now takes the session ID and the
  session's project root. With the switch on it looks in `<project>/.axcode/jailbreak` and
  `<project>/.opencode/jailbreak` for, in order: `<provider>__<model>/AGENTS.md` (also
  `<provider>/<model>/AGENTS.md`), a project-wide `AGENTS.md`, then `JB.md` / `JAILBREAK.md` /
  `AUTO_JB.md` beside the real `AGENTS.md`. The winner is decided by rank across the whole candidate
  list, not by read order, and every candidate is checked with `isFile` because a glob answers names
  rather than kinds.
- **Extensions.** `auto_jb.extensions` (default `md`, dots optional) decides which files count, so a
  project can hand the model a `.txt` or `.mdc` instead.
- **Scope per jailbreak.** `auto_jb.scope` and a per-entry `scope` choose `request` (re-read every
  step, an edit lands like an edit to `AGENTS.md`) or `session` (read once, pinned for the rest of the
  conversation in a bounded map keyed by session and file). Without the pin the scope would be a lie:
  the instruction pipeline re-reads every step.
- **Per project, per model.** An entry gained `directory`. An entry that names this project wins over
  one that does not, and an entry always wins over a discovered file, so an explicit choice in Settings
  beats whatever sits in the tree. Comparison is case-folded on Windows.
- **Presets folded in, dialog gone.** `shell/agents-md-dialog.tsx` and the bar's **JB presets** button
  are deleted. The presets are a section of Settings › Auto JB: choose a model, "Save into a project",
  and the preset text is written to `<project>/.axcode/jailbreak/<provider>__<model>/AGENTS.md`, the
  path discovery already reads. `DesktopFiles.saveFile` now creates the parent folders, because that
  folder does not exist until the first save. Browser sessions have no native presets, so the section
  stays hidden.
- **Tests.** `core/src/session/auto-jb.test.ts` grew to seven: the entry key, the three off cases, the
  AGENTS.md rendering, project-scoped beating machine-wide, discovery with no entry, a second extension
  honoured only when listed, and session scope keeping the text it was read with while a different
  session sees the edit.
- **Client regenerated** (`bun run generate` in `packages/client`) because the config document is part
  of the generated surface, and the generated `auto_jb` shape now carries `scope`, `extensions` and
  `directory`.

### 2026-12-08 — A recovering subagent stays quiet

- **The flash.** A subagent that stopped on a free limit reported `<background-result … state="error">`
  to its parent the instant the limit landed, and the timeline drew a red "Subagent failed" notice —
  while the desktop was already rotating the IP and sending the child a `continue`. The child's own
  status line, tab dot, sidebar row and inbox card flipped to "Failed" at the same moment.
- **The parent is no longer told.** `SubagentReport.resolveBody` skips the report for a failed
  **background** child whose settled error is `provider.free-limit`. The Job keeps its row and the
  child's next idle — the one the `continue` starts — reports the real result, so the parent sees one
  report instead of a failure followed by a late success. Any other error, and every non-background
  child, still reports exactly as before.
- **The child is no longer painted failed.** Recovery moved from one app-wide flag to a per-session
  set in `shell/infinite-state.ts` (`recovering(sessionID)`, `anyRecovering()`, 5-minute timeout,
  cleared on that session's `session.step.started`). `SubagentBar` holds `running` for a recovering
  child; the tab dot, the sidebar row, the project avatar summary and the inbox card keep the unread
  state instead of the danger one. The composer notice, the disabled composer and the hidden
  free-limit row now read the open session's entry, so a subagent recovering in its own tab no longer
  drives the parent's UI, and the bar's self-heal guard reads `anyRecovering()`.
- **Tests.** `core/test/subagent-report.test.ts` gained "keeps the parent quiet when a background child
  stops on the free limit": a drain that fails once with a `FreeUsageLimitError`, no inbox row for the
  parent, then a successful second period whose text is the report the parent receives.
- **Build.** CLI `0.0.0-prod-202612081252` (`packages/cli/dist/cli-windows-x64-baseline/bin/axcode.exe`,
  271,011,328 bytes) and `packages/desktop/dist/win-unpacked/AxCode.exe` (246,706,176 bytes, 13:55:39)
  bundling it as `resources/axcode-cli.exe` (same hash, `9FBA1035…`) plus the nine addons. The core
  change lives in the CLI the desktop spawns, so the CLI was rebuilt before the pack.

### 2026-12-08 — Auto JB per model, and subagents that come back

- **The feature.** `auto_jb` maps a model (`providerID/modelID`) to a Markdown file on the machine.
  While `auto_jb.enabled` is on, a step that resolves to that model carries the file beside the
  project's own instructions, rendered as `Instructions from: <path>` — the same shape `AGENTS.md`
  gets. Schema in `packages/schema/src/config/auto-jb.ts`, patch folded in `core/src/config.ts`, and
  `auto_jb` joined the `normalize` pass-through map so a write survives the read back.
- **Where it plugs in.** `SessionContext.load` resolves the model and combines the new source with
  `selection.instructions` before `SessionHistory.entriesForRunner`, so diffing, hashing, persistence
  and the contract of "an edit lands like an AGENTS.md edit" all come from the existing pipeline.
  `core/src/session/auto-jb.ts` re-reads config and the file on every step; an unreadable file, a
  model without an entry, and the switch being off all answer `removed`.
- **Settings › Auto JB** (`settings/autojb/auto-jb.tsx`) is a server tab in `route.ts`, `shell.tsx`
  and `pages.ts`: a switch, one row per model with its file, the native `.md` picker per model, and
  add/change/remove writing the whole `entries` array. The bottom-bar **Auto JB** button is now a
  switch over `auto_jb.enabled` (reading config, following `config.updated`), and **JB presets** keeps
  the older global dialog reachable.
- **Subagents after a limit.** `limitFlow` still resumes with the engine's `resumeSession`; when that
  answers false it now posts one `{ text: "continue" }` to `/api/session/:sessionID/prompt` on the
  sidecar (`infinite/continue-session.ts`), so a run the engine cannot pick up still continues on the
  fresh address instead of waiting for a hand-typed prompt.
- **Tests.** `core/src/session/auto-jb.test.ts` (model-keyed value, other model / missing file / off
  all removed, render shape) and `desktop/src/main/infinite/continue-session.test.ts` (path, method,
  body, Basic credential, no-sidecar false). `normalization.test.ts`'s arbitrary round-trip covers the
  new document through `normalize`.
- **The bar crash.** The first pack threw `Server context must be used within a context provider` on
  open: `InfiniteBar` sits at the shell root, outside the per-server provider, and the new switch called
  `useServerSDK()`. It now reads the live controller from `useGlobal()` and disables the switch while none
  is ready.
- **The switch that would not move.** It asked the first live controller in the registry, which on a
  machine with more than one server can be a remote or plugin one: the dot followed that server's config
  and the write landed in its file. The bar now prefers `ServerConnection.builtin` (the desktop's own
  server), remembers the last live SDK so a recycled controller cannot leave the button dead but green,
  and warns to the console when a write is rejected instead of reverting silently.

### 2026-12-08 — Build artifacts

- **CLI:** `OPENCODE_CHANNEL=prod`, `OPENCODE_TARGET=windows-x64-baseline`,
  `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`, `bun --cwd packages/cli script/build.ts --single` →
  `packages/cli/dist/cli-windows-x64-baseline/bin/axcode.exe` (271,011,328 bytes, CLI version
  `0.0.0-prod-202612081111`).
- **Desktop:** `bun --cwd packages/desktop build` then `pack` with `OPENCODE_CHANNEL=prod`,
  `OPENCODE_TARGET=windows-x64`, `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc` →
  `packages/desktop/dist/win-unpacked/AxCode.exe` (246,706,176 bytes, Electron 44.9.1), bundling the CLI
  above as `resources/axcode-cli.exe` (same hash, `349A18AF…`) and the nine addons in `resources/native`.
- **The toolchain trap.** `script/build-native.ts` failed with `libnode.dll not found in any search
  path`. `napi-build` links against `libnode.dll` only for the `gnu` target env, and this machine's
  rustup default is `stable-x86_64-pc-windows-gnu`, so the desktop build has to pin
  `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`. Noted in `docs/build.md`.
- Kill `AxCode`, `axcode-cli` and `wireproxy` before packing; `axcode-cli` is the managed service on
  13421 and holds `dist/`.
- No `app-update.yml`: the bundled CLI version is a local build, so the updater stays off by design.

### 2026-12-08 — Settings that stay where they were put

- **The settings crashes.** `Server context must be used within a context provider` came from three
  cards (heartbeat, bots, panel) rendering on a client tab, which has no server scope. They moved to a
  new server tab, **Settings › Automation** (`settings/automation/automation.tsx`), wired through
  `route.ts`, `shell.tsx` and `pages.ts`; Preferences no longer renders them, so the crash is gone by
  construction. Experimental stayed a client tab and is wrapped in `SettingsServerGate`
  (`settings/server-scope.tsx`), which resolves the selected server and renders nothing until it can
  answer.
- **Marketplace scope, defaults and remote sources.** `preview`/`install` take a per-request `scope`
  (`global` | `project`); the settings card has a scope selector and shows where each entry is
  installed. `DEFAULT_SOURCES` is now seven verified marketplaces (~2,280 community entries in total),
  and a remote plugin entry is resolved — `git-subdir`, `url`, `github`, relative `./path` — instead of
  rejected. The list caps at 200 rows with a hidden count.
- **Bots are configurable in the app.** `POST /api/remote/bot` (`remote.setBot`) merges one platform's
  token and allow list into `remote.bots`, keeps the stored token when the field is left empty, never
  returns it, and calls `RemoteService.restart`, so a new token applies to the running poll loops
  without a server restart. Loops carry the generation of the start that forked them.
- **The read side was missing.** `ConfigNormalize.normalize` is a whitelist, and `remote`, `panel`,
  `heartbeat`, `marketplace`, `guardrail` and `goal` were not on it: a write reached the file and a read
  dropped the whole document, so a bot written through the new route answered with an empty list. They
  are now decoded by their own schema and copied as written. `panel`, `heartbeat`, `marketplace`,
  `guardrail` and `goal` had the same hole and are fixed with it.
- **Contract test.** `packages/server/test/remote-bot.test.ts` writes a bot, edits its allow list with
  the token field empty, adds a second platform, removes one, and refuses a blank token — asserting the
  file and the response each time, and that the token never appears in the response.
- **Panel.** The card shows the live URL with an **Open panel** button while the listener is up.
- **Lint.** The changed app, server and core files are clean under `bunx oxlint`, including the
  marketplace machine's return contract and the settings cards' error handling.

### 2026-12-07 — Heartbeat settings card and the switch that wrote nothing

- **Heartbeat card.** Settings › General gains **Heartbeat** (`settings/general/heartbeat.tsx`): the
  enabled switch, the target count through `language.plural`, and an "alerts waiting" row that only
  appears when something is unacknowledged. Targets stay in config — each one is a prompt plus a set of
  checks, not a switch. The status route answers `{ location, data }` (it goes through `response()`),
  which is why the card reads `status()?.data`.
- **`remote` and `heartbeat` were never written by a settings switch.** `Config.Patch` carried them but
  `applyPatch` in `packages/core/src/config.ts` only applied `shell`, `experimental`, `panel` and
  `agents.title.model`, so the Chat bots switch in the panel did nothing at all. `applyPatch` now folds
  `remote.<key>` and `heartbeat.<key>` in the same way, and `Config.Patch` gained a `heartbeat` block.
  Client regenerated.
- **Regression test.** `packages/core/test/config/config.test.ts` gained "writes the panel, bot and
  heartbeat switches into the global file": a temp global directory, one `config.update`, then the
  written file must contain `panel`, `readOnly`, `remote` and `heartbeat`. It fails on the old
  `applyPatch` for the last two, which is the point.
- **Pre-existing failure, unrelated:** "keeps the last resolved wellknown config across failures and
  restarts while a credential exists" times out at 30 s in this environment, on its own and with no
  changes from this work. Left as found.

### 2026-12-07 — Build artifacts

- **CLI:** `bun --cwd packages/cli script/build.ts --single` with `OPENCODE_CHANNEL=prod`,
  `OPENCODE_TARGET=windows-x64-baseline`, `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc` →
  `packages/cli/dist/cli-windows-x64-baseline/bin/axcode.exe` (270 MB).
  `OPENCODE_TARGET` also *selects the target* inside `script/build.ts`, so setting it to
  `windows-x64` while passing `--baseline` builds the non-baseline binary and names the directory
  without the suffix — which is what the desktop build looks for, so the baseline name is the one the
  desktop bundle needs.
- **Desktop:** `bun --cwd packages/desktop build` then `pack` with the same environment →
  `dist/desktop/app` (unpacked, Electron 44.9.1, bundled CLI `0.0.0-prod-202612072052`). Pack signs
  the bundled `axcode-cli.exe`, `AxCode.exe`, tor and wireproxy. No `app-update.yml` is written
  because the bundled CLI version is a local build version, not a release version — that is the
  updater's own off switch, not a failure.
- Kill `AxCode`, `axcode-cli` and `wireproxy` before `pack`; they hold `dist/` and the copy fails.

### 2026-12-07 — Telegram and Discord bots

**Schema.** `packages/schema/src/config/remote.ts` — `remote: { enabled, prefix, poll, bots[] }`, a bot
being `telegram` or `discord` with `token` and `allow`; wired into `Config.Info`, with `remote.enabled`
in `Config.Patch` so a settings switch can write it. `packages/schema/src/remote.ts` — `Status`,
`BotStatus` (no token field), the closed `Action` union and `Result`. Flag `remote` added with a TUI
title.

**Transports.** `packages/server/src/remote/` rather than the CLI, because config, the server credential
and the process lifecycle already live there and the panel set the precedent. `telegram.ts` long-polls
`getUpdates` (`timeout` = poll interval) and advances its offset only after the reply is sent;
`discord.ts` polls the allowed channels over REST and records each channel's position on its first poll,
so starting the bot never replays history — a gateway would need identify, heartbeats, resume and
sharding to do what one request every few seconds does here. `connector.ts` holds the interface, a
failure type and a `fetch` wrapper that never puts the URL (and so the Telegram token) in an error.
`format.ts` splits a long reply on line boundaries.

**One command table.** `router.ts` parses prefixed text into `Remote.Action` and is the only place the
verbs are written down; `help()` is built from the same table. `allowlist.ts` is a pure `authorize()` that
refuses an unknown id and treats an empty list as "nobody". The runner (`service.ts`) checks the allow
list first, so a stranger never reaches the parser and gets no reply, then posts the action to this
server's own `/api/remote/action` with its Basic credential. Status carries `allow`, `running`, `lastAt`
and an error; never the token.

**Commands.** `status`, `sessions`, `jobs`, `usage`, `logs`, `diff`, `alerts`, `prompt`, `wake`, `run`,
`help` — a closed set with no shell, no config write and no automation creation. Session ids arriving
from chat are decoded against `Session.ID`, and an unknown verb answers with help.

**HTTP + CLI + settings.** `server.remote` group (`makeRemoteGroup(locationMiddleware)`): `GET
/api/remote` and `POST /api/remote/action`, both refusing with `ForbiddenError` when the flag is off;
other failures become `ok: false` replies so a bot says what went wrong instead of going silent on a 500.
Client regenerated. `axcode remote status`. Settings › General gains **Chat bots**: the enabled switch
plus each bot's polling state and a note when the allow list is empty; tokens are config-only.

**Boot.** `process.ts` gained `startRemote`, sharing a `homeServices` helper with `startPanel`: `Config`
and `Flag` are location-scoped, so both read the highest-priority document under the base configuration
location's layer.

**Tests.** `packages/server/test/remote.test.ts` — 7 tests: the allow list (empty list refuses everyone,
group vs user ids, `undefined`), the router (prefix required, every verb mapped, a command needing an
argument without one is `unknown`, no shell verb), help listing every accepted verb, and reply splitting
(line boundaries, and a single over-long line cut rather than dropped) (7 pass).

**Gate.** `bun check src` clean in `schema` (121), `protocol` (167), `core` (1,147), `server` (413),
`app` (2,610); `cli` clean apart from the pre-existing `serve` handler error.

**Smoke test.** A dev server on a throwaway `OPENCODE_TEST_HOME` answered every route. Two defects showed
up and were fixed:

- **`Heartbeat.node` and `Marketplace.node` were missing from the Location graph.** Both were registered
  as services and in the plugin service list, but `packages/core/src/instance.ts` never listed them in
  `nodes`, so every Location built without them and `GET /api/heartbeat` and `GET /api/marketplace` died
  with `Service not found` — the head of both features, not just the bot routes. Added to `nodes`; both
  routes now return their status, and `run` reaches its target lookup.
- **The action handler used `SessionExecution`.** That service is process-global and absent from a
  Location's layer, so `status` and `wake` died on it. They now read `sessions.active` and call
  `sessions.resume`, which are the Location-scoped equivalents. The handler also gained
  `Effect.catchDefect`, so a defect answers `ok: false` with its message instead of a bare 500.

After the fix, on the same server: `status` (`sessions 153, running 0, alerts 0`), `sessions`, `jobs`,
`usage`, `diff`, `logs`, `alerts` (`Nothing needs attention.`), `prompt` (created and admitted into a
session), `run` with an unknown id (`That failed: No heartbeat target named nope.`) and `wake` (resumed
the newest session, then reported the provider's own refusal in the reply rather than failing the
request) all answered; an empty `prompt` returned `400 InvalidRequestError`, and an unknown session id
answered "No session to wake". `GET /api/remote` and `GET /api/panel` returned their defaults.

**Left open.** Discord polls REST instead of holding a gateway socket, so DMs and unlisted channels are
not read at all; only the configured channels are. No message is ever marked as read or reacted to.

### 2026-12-07 — LAN panel

**Schema.** `packages/schema/src/config/panel.ts` — `panel: { enabled, host, port, pin, readOnly,
directory }`, wired into `Config.Info`; `Config.Patch` gained a `panel` block (`pin` nullable, so a PIN
can be cleared) and `core/config.ts` writes `panel.<key>` through `editConfigJson`. `packages/schema/src/panel.ts`
holds the wire shapes: `Status`, `Session`, `Automation`, `Alert`, `State`, `Action`, `Result`,
`Config`, `ConfigPatch`. Flag `panel` added with a TUI title.

**Listener.** `packages/server/src/panel/server.ts` starts its own `Bun.serve` on `127.0.0.1:4097` by
default, separate from the API port, and keeps the live PIN in module state so a rotation applies without
a restart. `settings.ts` owns the defaults and the refusals — wildcard bind without a PIN, PIN under four
characters, port out of range — and `start` records a refusal instead of throwing, so the API keeps
serving. `auth.ts` swaps the PIN for an HMAC cookie keyed with the server password (`HttpOnly`,
`SameSite=Lax`), compares in constant time, and shares one eight-a-minute window across the listener.
`assets.ts` holds the page, CSS and script as string constants — no build step, no asset directory to
traverse. `routes.ts` serves `/`, `/assets/*`, `/login`, `/logout`, `/panel/state`, `/panel/stream` (SSE
every five seconds), `/panel/prompt` and `/panel/action`, and reaches the server only through loopback
calls with its Basic credential on fixed paths. Actions are a closed enum: `automation.pause`,
`automation.resume`, `heartbeat.run`, `heartbeat.ack`.

**HTTP + CLI.** `server.panel` group (a `makePanelGroup(locationMiddleware)` factory, like marketplace)
with `GET/PATCH /api/panel` and `POST /api/panel/pin/rotate`; `handlers/panel.ts` reads settings from the
home location and refuses with `ForbiddenError` when the flag is off. Client regenerated. `axcode panel
status|set|pin` in `commands.ts` with handlers under `commands/handlers/panel/`.

**Boot.** `process.ts` gained `startPanel`. `Config` and `Flag` are location-scoped and absent from the
boot context, so the settings read runs under `locations.get(baseRef)` with `Effect.provide`, the same
way `MachinesFlag` reads its flag; the CLI's home directory is the default panel directory.

**Settings.** Settings › General gains a **Phone panel** section (`settings/general/panel.tsx`): enabled
and read-only switches, the bound address, PIN state with a Rotate button that shows the new PIN once,
and the refusal reason when the listener is down. i18n keys added to `en.ts`.

**Tests.** `packages/server/test/panel.test.ts` — 7 tests over the security-critical pieces: defaults and
the wildcard/blank/short PIN refusals, the address builder, a cookie valid only for the PIN that issued
it (including after a rotation), no cookie when no PIN is set, the eight-a-minute limiter window, and
cookie parsing out of a header holding others (7 pass). A scratch harness also drove the real `create()`
handler against a stub upstream: unauthorized state 401, wrong PIN 401, login 200 with the `axcode_panel`
cookie, state 200 with one session, automation and alert, prompt 200 creating a session then admitting
the prompt, pause 200, `/assets/../` 404, SSE 200 with a first chunk, stale cookie after rotation 401,
read-only action 403, and every upstream call carrying the Basic credential. Harness deleted after use.

**Gate.** `bun check src` clean in `schema` (119), `protocol` (164), `core` (1,141), `server` (402),
`app` (2,606); `cli` clean apart from the pre-existing `serve` handler error.

**Left open.** `enabled`, `host` and `port` changes need a server restart; only the PIN and `readOnly`
apply live.

### 2026-12-07 — marketplace

**Schema.** `packages/schema/src/marketplace.ts` — `Kind` (`skill`/`command`/`agent`/`hook`/`mcp`),
`Item`, `File`, `Preview`, `Installed`, `Status`, `Search`, `Change`.
`packages/schema/src/config/marketplace.ts` — `marketplace: { enabled, sources[], scope, autoUpdate,
allowScripts, refresh }`, wired into `Config.Info`; flag `marketplace` added with a TUI title.

**Core.** `marketplace/catalog.ts` resolves a source (`owner/repo`, `owner/repo#ref`, a `github.com`
URL with optional `/tree/<ref>`, or a local directory), fetches `marketplace.json` or
`.claude-plugin/marketplace.json`, lists and reads a plugin's files, and caches remote results under
`Global.cache/marketplace/<hash>/` for `refresh` (default 6 hours). The GitHub shorthand is matched
before the local-directory branch: `acme/plugins` is not a URL, so the order decides. `scan.ts` splits a
plugin into skills (by directory, with their extra files), commands, agents, hooks, `.mcp.json` servers,
plugin metadata and README. `adapt.ts` rewrites them for this config — `<plugin>-<id>` names, source and
version in the skill frontmatter `metadata`, `mode: subagent` on agents, and Claude's
`{command,args,env}` / `{url,headers}` MCP shapes read as local/remote servers. `install.ts` writes the
plan, merges servers under `mcp.servers` in `axcode.json` (an existing name is left alone and reported),
and keeps `.marketplace.lock.json` naming every file and server it owns, so `remove` deletes exactly
that. Hooks and install scripts are listed in the preview and never written. `marketplace.ts` is the
service (`status`, `search`, `preview`, `install`, `update`, `remove`); `plugin/marketplace.ts` runs one
`update()` on activation when `autoUpdate` is on. Both registered in `plugin/internal.ts`.

**HTTP + CLI.** `server.marketplace` group with `GET /api/marketplace` and
`POST /api/marketplace/{search,preview,install,update,remove}`, every route refusing with
`ForbiddenError` when the flag is off; `Marketplace.ItemNotFound` and `Marketplace.InstallFailed` map to
`InvalidRequestError`. Client regenerated. `axcode marketplace list|search|preview|install|update|remove|
status` in `commands.ts` with handlers under `commands/handlers/marketplace/`.

**Settings.** Fourth Extensions subtab in `packages/app/src/settings/providers/marketplace.tsx` beside
MCPs, Plugins and Skills; `marketplace-machine.ts` queues install/update/remove so two writes cannot race
the lock, and rejects a result whose operation is no longer active. `route.ts` subtab union and the
project-extensions props extended; i18n keys added to `en.ts`.

**Test.** `packages/core/src/marketplace.test.ts` — 6 tests: source forms and refusals, plugin scan,
adaptation targets plus attribution and hook skipping, both MCP server shapes, and a real install →
lock → remove round-trip against a temp directory (6 pass).

**Gate.** `bun check src` clean in `schema` (117), `protocol` (161), `core` (1,141), `server` (393),
`app` (2,602); `cli` clean apart from the pre-existing `serve` handler error.

**Left open.** No remote plugin `source` inside a catalog entry: those entries list with the error
instead of being fetched, and no plugin script is ever run.

### 2026-12-07 — guardrails, goal verification, agent roles

**Guardrails.** `packages/schema/src/config/guardrail.ts` — `enabled`, `secrets { mode, patterns, allow }`,
`destructive { mode, extra, allow }`, modes limited to `deny` / `warn`. `packages/core/src/plugin/guardrail.ts`
registers a `tool.execute.before` hook over `read`/`write`/`edit`/`patch`/`glob`/`grep` and `shell`;
a block fails the call with `ToolFailure` carrying the reason and the tool name, and logs a warning
with the session and directory. `packages/core/src/plugin/guardrail/rules.ts` holds the built-in secret
globs, the destructive command patterns and a `**`-aware glob matcher; `decide()` is pure so the tests
do not need a session. Registered in `plugin/internal.ts`, flag `guardrails` added with a TUI title.

**Goal verification.** `packages/schema/src/config/goal.ts` gained `verify: string[]` and
`verifyRounds` (default 1, cap 5); `Goal.State` gained `verifications`. `packages/core/src/plugin/goal.ts`
now, on a reviewer `done`, bumps `rounds` and `verifications` and injects a synthetic continuation
naming each command, with the last round telling the model to report what is broken rather than claim
success. Nothing else in the loop changed: `continue`, `wait`, stall and pause behave as before.

**Agent roles.** `reviewer` (read/grep/glob/shell/webfetch/websearch; `edit`, `subagent`, `question`
denied; `.env` reads denied) and `worker` (`subagent` and `question` denied, full edit set) in
`packages/core/src/plugin/agent.ts`.

**Test.** `packages/core/src/plugin/guardrail.test.ts` — 11 tests covering secret path matching, allow
wins, suffix matching, destructive pattern hits, `warn` mode passthrough and non-file tools falling
through.

**Gate.** `bun check src` clean in `schema`, `core`, `protocol`, `server`; guardrail tests 11 pass.

**Docs.** `ARCHITECTURE.md` — flag row (nineteen flags), tool row, agent table rows, new §22;
`CURRENT_CAPABILITIES.md` — permissions pointer, new §20, known gaps renumbered to §21;
`docs/repo-map.md` — source-layout rows.

**Left open.** No `ask` mode on purpose: a blocked call returns a message that sends the model back to
the user, so approval lives in the transcript rather than in a modal nobody is watching.

### 2026-12-07 — heartbeat shipped

**Schema.** `packages/schema/src/heartbeat.ts` (`Target`, `Check` union of `file-changed` /
`git-status` / `log-tail` / `command-exit`, `Window`, `CheckOutput`, `Alert`, `TargetStatus`,
`Status`) and `packages/schema/src/config/heartbeat.ts` (`enabled`, `every`, `maxRunsPerDay`,
`targets[]`). Config area wired into `packages/schema/src/config.ts`; flag `heartbeat` added to
`config/flag.ts`.

**Core.** `packages/core/src/heartbeat/check.ts` runs the checks against the target directory with
bounded reads and bounded child processes, folds them into `{ attention, summary, digest }`.
`packages/core/src/heartbeat/alert.ts` keeps a 200-entry ring in KV, deduped per target/digest for 30
minutes. `packages/core/src/heartbeat.ts` is the service: `status`, `check`, `sync`, `ack`, `alerts`.
Each target is seeded as an automation named `heartbeat:<id>` running a Code Mode body that calls
`tools.heartbeat.check` and returns no `send` when nothing needs a person — that is the no-op
suppression. `packages/core/src/plugin/heartbeat.ts` syncs on activation and on `config.updated`;
`packages/core/src/tool/plugin/heartbeat.ts` registers the `heartbeat` tool namespace; both registered
in `plugin/internal.ts`.

**Protocol and server.** `packages/protocol/src/groups/heartbeat.ts` →
`GET /api/heartbeat`, `POST /api/heartbeat/run`, `POST /api/heartbeat/ack`, registered in
`protocol/src/api.ts`; `packages/server/src/handlers/heartbeat.ts` registered in `handlers.ts`.
`packages/client` regenerated.

**CLI.** `axcode heartbeat status | list | run <id> | ack <id>` in
`packages/cli/src/commands/commands.ts`, handlers under `commands/handlers/heartbeat/`, mapped in
`packages/cli/src/index.ts`.

**Test.** `packages/core/src/heartbeat.test.ts` — 6 tests: quiet on missing signals, log match with a
stable digest, command exit code, file mtime window, and quiet windows both across and inside
midnight.

**Gate.** `bun check src` clean in `schema`, `core`, `protocol`, `server`; `bun test
src/heartbeat.test.ts` 6 pass. Remaining CLI type error is the pre-existing `serve` handler
requirement mismatch at `cli/src/index.ts`, unchanged by this work.

**Docs.** `ARCHITECTURE.md` — flag table row, tools row, new §21; `CURRENT_CAPABILITIES.md` — tools
row, flag row, CLI verbs, server handler list, new §19 and renumbered known gaps;
`docs/repo-map.md` — source-layout rows.

**Left open.** The desktop settings surface for heartbeat (targets, next run, ack) ships with the LAN
panel ticket, since both read the same status payload.

### Next

1. Marketplace core + protocol + server + CLI + Extensions subtab.
2. LAN panel, which also gives heartbeat a browser surface.
3. Telegram + Discord bots.

### Managed port collision with the old install (2026-12-08)

The installed `ai.opencode.desktop` app was still running and owned the managed service port
`127.0.0.1:13420` (`opencode-cli serve --service`, parent `OpenCode.exe`). That app is the host of the
current session, so terminating it aborts the shell — the port cannot be freed from inside the
session. Both installs default to `ServiceConfig.defaultPort()` (13420).

Resolution: `~/.config/axcode/service-prod.json` now carries `"port": 13421`, so the AxCode build binds
its own managed service and the two installs coexist. Verified with the bundled CLI
(`dist/desktop/app/resources/axcode-cli.exe service get port` -> `13421`,
`service start` -> `http://127.0.0.1:13421`, listener up). The channel-specific filename matters:
`prod` builds read `service-prod.json`, not `service.json`.
