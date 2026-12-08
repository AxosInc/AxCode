# Architecture

What this repository is, how the pieces connect, and where every name lives. Read this before
changing a path, an identifier or a build script.

## 1. Identity

| Thing | Value |
|---|---|
| Product name | **AxCode** |
| Interface short name | **AxCode** |
| kebab-case identifier | `axcode` |
| single-word identifier | `axcode` |
| Windows app IDs | `ai.axcode.desktop` (prod), `.beta`, `.dev`, `.local` |
| Windows executable | `AxCode.exe` |
| Deep-link scheme | `axcode://` |
| CLI binary | `axcode` (`axcode.exe` on Windows) |
| Bundled CLI resource | `axcode-cli` / `axcode-cli.exe` + `axcode-cli.version` |
| npm workspace scope | `@axcode/*` |
| Config file | `axcode.json` / `axcode.jsonc` |
| Database | `axcode.db`, `axcode-<channel>.db` |

The desktop app is a fork of [OpenCode](https://github.com/anomalyco/opencode). `OpenCode` stays in
external URLs, upstream package names, provenance text and trademark attribution — see §9.

## 2. Repository top level

```
AxCode/
├─ opencode-app/          the whole source (engine, CLI, UI, both shells)
├─ docs/                  written documentation (this file's siblings)
├─ images/  langs/  themes/   README screenshots, launcher translations, launcher themes
├─ release/               the Rune channel feed
├─ latest.yml             Electron update manifest (Windows installer)
├─ latest-linux.yml       Electron update manifest (AppImage)
├─ latest-rune.yml        Rune update manifest
├─ SHA256SUMS             hashes of every published file
├─ AxCode.bat        Windows terminal launcher (self-updating)
├─ axcode.sh         Linux terminal launcher (self-updating)
├─ VENDOR.md              upstream provenance
└─ AGENTS.md              house rules for agents working in this repo
```

`latest*.yml`, `langs/` and `themes/` sit at the root because installed copies fetch them by URL:
their path is an interface, not a filing decision. See [Releases](releases.md).

## 3. `opencode-app` — the source

One Bun workspace plus one Cargo workspace.

| Path | Role |
|---|---|
| `packages/schema` | Effect schemas: config, flags, protocol primitives. No dependencies. |
| `packages/protocol` | Public HTTP API definition and its OpenAPI contract. |
| `packages/core` | Engine: sessions, prompts, tools, permissions, providers, plugins, config discovery. |
| `packages/server` | HTTP server that hosts `core` for one Location. |
| `packages/cli` | The `axcode` CLI, the TUI, and the background service the shells talk to. |
| `packages/tui` | Terminal interface (OpenTUI/Solid). |
| `packages/client` | Typed client + SDK generation (`bun run generate` from this folder). |
| `packages/sdk` | Composes client, core and server for embedders. |
| `packages/util` | Cross-cutting helpers. **`src/global.ts` owns every data/config/cache/state root.** |
| `packages/app` | The web UI (Solid + Vite) that both shells load. |
| `packages/ui` | Design system: components, typography, the `AxCode` wordmark. |
| `packages/session-ui` | Session rendering shared by app and TUI. |
| `packages/gui-plugins` | Built-in desktop GUI plugins (main + renderer halves). |
| `packages/plugin` | Plugin API surface, including the GUI plugin contract. |
| `packages/desktop` | **Electron shell, packaging, updater.** |
| `packages/cli-rs` | Rust parity CLI used to diff behaviour against the TypeScript CLI. |
| `packages/codemode`  `packages/process-daemon`  `packages/data`  `packages/identity` | Code Mode sandbox, detached workers, data adapters, identity. |
| `packages/lab`  `packages/nav-menus`  `packages/theme`  `packages/locale`  `packages/merman`  `packages/latex`  `packages/patchmark`  `packages/http-recorder`  `packages/httpapi-codegen`  `packages/simulation`  `packages/ai` | Supporting packages. |
| `crates/infinite-core` | **The Infinite recovery engine**: egress modes, tunnels, rotation, Auto, settings. |
| `crates/infinite-tokens` | Token/turn accounting for the engine. |
| `rune/` | Native (Rust + WebView) desktop shell; `rune/apps/desktop` is the window, `rune/features/infinite` the bottom bar. |
| `services/site` | Documentation site. |
| `script/` | Repo-wide build scripts (Rune build, CLI staging, asset sync). |
| `sdks/` | Published SDKs. |
| `specs/` | Specifications. |

Dependency direction is enforced by review, not by tooling:

```
schema → protocol
schema → core → server
schema, protocol → client
client, core, server → sdk
```

`client` runtime code may depend on `schema` and `protocol`, never on `core` or `server`.

## 4. How the shells reach the engine

There is one engine and one server per Location. A shell never imports engine code.

```
renderer (Solid UI)
   │  window.electron            (preload bridge)
   ▼
preload  ── MessagePort ──▶  main process
                               │  DesktopCli / BackgroundService
                               ▼
                        axcode  (CLI binary, sidecar)
                               │  local HTTP + private credential
                               ▼
                        server  ──▶  core  ──▶  providers
```

- **Sidecar.** `packages/desktop/src/main/service/` starts, probes and stops the CLI. The bundled
  binary is `axcode-cli[.exe]` in the app's `resources/`, versioned beside itself in
  `axcode-cli.version`. `cli-source.ts` can fall back to a vendor CLI that is already installed.
- **Credential.** The sidecar's local username is `axcode`. It is minted and read in
  `service/sidecar-credentials.ts` and shared with the CLI through
  `packages/cli/src/services/server-connection.ts`.
- **Plugin host.** `main/plugin/host.ts` runs GUI plugins in the main process; their renderer halves
  are loaded into the window.

## 5. Electron desktop

### Boot order

`src/main/index.ts` is deliberately tiny, because Electron holds `ready` until it finishes:

1. `lifecycle/configure.ts` — `configureApplication()` sets the app name, app ID, user-data path.
2. `lifecycle/launch-links.ts` / `windows/scheme.ts` — capture `axcode://` links, register the
   renderer scheme. Both must run before `ready`.
3. On `ready`: `windows/early.ts` creates the first window immediately.
4. `windows/protocol.ts` serves the renderer's HTML and preloaded chunks from the main thread, then
   yields.
5. `import("./desktop")` loads the layer graph; `main/desktop.ts` starts `Ipc.registerIpcHandlers`,
   GUI plugins, window restore, crash reporter, context menu.

### Main-process layers (`src/main/`)

| Folder | Responsibility |
|---|---|
| `lifecycle/` | App configuration, single-instance lock, state machines (`machine.ts`), quit handling. |
| `windows/` | Window creation, appearance, protocol/scheme, reveal state machine, snapshots. |
| `ipc.ts`  `ipc-handlers/` | Handler composition; one file per domain (`app`, `files`, `menu`, `plugins`, `storage`, `window`, `infinite`, `events`). |
| `service/` | Sidecar lifecycle, CLI discovery, stale-process cleanup, database recovery, updates. |
| `storage/` | Main-process settings store and storage snapshot. |
| `plugin/` | GUI plugin host and its credentials. |
| `deep-links/` | `axcode://` routing. |
| `infinite/` | Desktop side of the Infinite recovery engine (rotation, probes, provider wiring). |
| `native/`  `notifications/`  `diagnostics/`  `files/` | OS integration and diagnostics. |

### IPC bridge

- `src/shared/ipc-contract.ts` — the single typed contract: every channel and payload shape.
- `src/main/ipc-transport.ts`, `src/shared/ipc-transport.ts` — MessagePort transport over Electron's
  `MessageChannelMain`; channel names are namespaced `axcode:*`.
- `src/shared/ipc-rpc.ts` — request/response RPC over that transport.
- `src/main/ipc-machine.ts` — connection state machine for the port.
- Renderer reaches main only through `window.electron` (preload) and the RPC client in
  `src/renderer/api.ts`.

### Renderer (`src/renderer/`)

`startup/` (splash, locale, theme boot), `window/` (routes, storage), `platform/`, `onboarding/`.
The chat surface itself lives in `packages/app`.

## 6. Config, data and state paths

Computed in `packages/util/src/global.ts` from `const app = "axcode"`, rooted at the XDG base
directories (`global-roots.ts`); Windows has no XDG env vars, so it uses the dot-directory defaults:

| Purpose | Windows | Linux / macOS |
|---|---|---|
| Data | `%USERPROFILE%\.local\share\axcode` | `$XDG_DATA_HOME/axcode` |
| Config | `%USERPROFILE%\.config\axcode` | `$XDG_CONFIG_HOME/axcode` |
| Cache | `%USERPROFILE%\.cache\axcode` | `$XDG_CACHE_HOME/axcode` |
| State | `%USERPROFILE%\.local\state\axcode` | `$XDG_STATE_HOME/axcode` |
| Temp | `%TEMP%\axcode` | `$TMPDIR/axcode` |
| CLI bin | `<cache>/bin` | `<cache>/bin` |
| Logs | `<data>/log/*.log` | `<data>/log/*.log` |
| Installer bin | `~/.axcode/bin/axcode[.exe]` | `~/.axcode/bin/axcode` |
| Settings store | `<userData>/axcode.settings` | same |
| Database | `axcode.db` / `axcode-<channel>.db` | same |

Electron's `userData` is `%APPDATA%\ai.axcode.desktop[.dev|.beta|.local]`.

Renderer and main share storage namespaces prefixed `axcode.`. `storage/legacy.ts`,
`install-state.ts` and `window-snapshot.ts` still read the old `opencode.*` keys so an upgrade does
not lose state; the launchers likewise fall back to `~/.local/share/opencode` and
`%LOCALAPPDATA%\opencode` when the new folder is absent.

## 7. Build and packaging

| Command (from `opencode-app/`) | What it does |
|---|---|
| `bun install` | Install the workspace. |
| `bun run build:cli` | `packages/cli/script/build.ts --single` → `dist/cli-<os>-<arch>/axcode[.exe]`. |
| `bun run dev:desktop` | Electron dev loop (`packages/desktop/script/dev.ts`). |
| `bun run build:electron` | Renderer + main bundles for `packages/desktop`. |
| `bun run pack:electron` | electron-builder: unpacked app + installer. |
| `bun run build:rune` | Rune shell + sidecar + helpers (`script/build-rune.ts`). |
| `bun run pack` | Repo-wide pack (`script/pack.ts`). |
| `bun run check` | Full lint + typecheck. Run `bun run lint:changed` too for GUI packages. |

Packaging lives in `packages/desktop/electron-builder.config.ts`:

- `artifactName`: `axcode-desktop-${os}-${arch}.${ext}`
- `executableName`: `AxCode`
- per-channel app IDs, product names, rpm/deb package names, desktop entries
- `protocols: ["axcode"]`
- `extraResources` filter stages `axcode-cli`, `axcode-cli.exe`, `axcode-cli.version`

`packages/desktop/script/utils.ts` downloads or copies the CLI into `resources/` under those names;
`script/cli-asset.ts` is the Rune-side equivalent (Rune keeps its own `opencode-cli` naming).

## 8. Branding — where every name is defined

| Surface | File |
|---|---|
| App name / app ID / AUMID | `packages/desktop/src/main/identity.ts` |
| Window titles | `packages/app/src/app.tsx`, `packages/app/index.html`, `packages/desktop/src/renderer/index.html`, `src/main/windows/early.ts`, `windows/appearance.ts` |
| Splash | `packages/desktop/src/renderer/startup/splash.css` (`[data-wordmark-text]`) |
| Wordmark / logo | `packages/ui/src/typography/wordmark/wordmark.tsx`, `packages/ui/src/components/logo.tsx`, `packages/app/src/settings/about/animated-wordmark.tsx` |
| UI copy | `packages/app/src/runtime/i18n/*`, `packages/ui/src/i18n/*` |
| Native menus / dialogs | typed bundles in the same i18n layer, read with `nativeT(...)` |
| Installer, file names, protocols | `packages/desktop/electron-builder.config.ts` |
| Launcher banners and menus | `AxCode.bat`, `axcode.sh`, `langs/*.json` |
| Docs | `README.md`, `docs/**`, `CONTRIBUTING.md`, `VENDOR.md` |

Rule: **never hardcode a user-visible English string in production code.** Add an i18n key.

### Launcher translations

`langs/*.json` are keyed by the launcher's **exact English display string**, not by a symbolic id.
`T 'some English text'` looks the string up verbatim (`AxCode.bat`, function `T`). Consequences:

- Renaming a display string in the launcher silently orphans its translations — they fall back to
  English and nothing errors.
- Editing a key here means editing the same string in both launchers in the same commit.
- `en.json` is `{}` on purpose: English is the source, not a table.
- The table carries ~580 upstream keys the current launcher no longer emits. They are dead weight,
  harmless, and left in place so a string that comes back keeps its translation.
- `opencode/deepseek-v4.1-flash-free`, `opencode.ai`, `@opencode/cli`, `opencode-ai` and
  `github.com/sst/opencode/releases` stay verbatim inside translated values — they are identifiers,
  not brand copy.

## 9. What stays `opencode` on purpose

Renaming these breaks a URL, a signature, a published artifact or the law:

- Upstream URLs: `opencode.ai`, `api.opencode.ai`, `github.com/anomalyco/opencode`,
  `github.com/sst/opencode`, the GitLab repo slug `jekooo/opencode-infinite`.
- Upstream distribution: the `@opencode/cli` and `opencode-ai` npm packages, winget `SST.opencode`,
  the Homebrew formula, and the release asset names the updater matches (`opencode-windows-*.zip`,
  `opencode-desktop-win-*.exe`).
- `OPENCODE_*` environment variables — the contract between the CLI, the sidecar and the launchers
  (`OPENCODE_CONFIG_DIR`, `OPENCODE_CHANNEL`, `OPENCODE_PASSWORD`, `OPENCODE_TEST_HOME`, …).
- Effect `Context.Service` tags and provider ids (`"@opencode/Global"`, `opencode/<model>`), which
  are runtime keys, not brand names.
- The `.opencode/` project directory and `opencode.json(c)` config names are still **read**, but they
  are no longer what a project keeps: on first load they are renamed to `.axcode/` and
  `axcode.json(c)`. The old names stay in the candidate list so a read-only checkout, or a rename
  that failed, still configures. The intermediate fork's names (`.jewishcode/`, `jewishcode.json(c)`)
  sit in the same lists one rung above upstream, so a project that passed through either generation
  lands on the current one. See `packages/core/src/config/discovery.ts` and `config/migrate.ts`.
- Code Mode's internal `opencode:///api/...` fetch scheme.
- `packages/desktop/src/main/service/cli-source.ts`, which looks for a vendor desktop install.
- Rust crate names (`opencode-cli`, `opencode-feature-infinite`, `opencode-*`) and the Rune tree.
- `CHANGELOG.md` and `VENDOR.md`: historical record and upstream attribution.
- `SHA256SUMS`, `latest*.yml`, `release/**`: generated manifests holding real hashes.
- Trademark attribution in `README.md`.

## 10. Tests and checks

- Unit: `bun test` from a package directory, never the repo root (`do-not-run-tests-from-root`).
- Typecheck: `bun typecheck` in a package; CI runs `typecheck:tsc`.
- Lint: `bun run lint`, plus `bun run lint:changed` for `app`, `desktop`, `gui-plugins`,
  `plugin/src/gui`, `ui`, `session-ui`.
- Playwright: `packages/app/e2e`, `packages/lab`.
- Rust: `bun run test:rune` / `bun run cargo:test`.
- Packaging contracts: `packages/desktop/electron-builder.config.test.ts`,
  `script/windows-installer.test.ts`, `packages/desktop/src/main/identity.test.ts`.

## 11. Paths that move user data

Renaming the app moves the places the app reads and writes. Every one of them is **migrated in
place** on first run: if the old path exists and the new one does not, it is renamed. Nothing is
copied, nothing is deleted, and a failed rename (read-only checkout, locked file, cross-volume) leaves
the old path readable through a fallback instead of losing it.

| Kind | New | Old (migrated on first run) |
|---|---|---|
| Launcher state (Windows) | `%LOCALAPPDATA%\axcode` | `%LOCALAPPDATA%\jewish-code`, `%LOCALAPPDATA%\opencode` |
| Launcher state (Linux) | `~/.config/axcode` | `~/.config/jewish-code`, `~/.config/opencode` |
| CLI install | `~/.axcode/bin/axcode[.exe]` | `~/.jewish-code/bin`, `~/.opencode/bin/opencode` |
| Data / config / cache / state | see §6 | `<base>/jewish-code`, `<base>/opencode` |
| Electron `userData` | `%APPDATA%\ai.axcode.desktop` | `%APPDATA%\ai.jewishcode.desktop`, `%APPDATA%\ai.opencode.desktop` |
| Database file | `axcode.db` | `jewish-code.db`, `opencode.db` (plus their `-wal` / `-shm`) |
| Renderer storage namespaces | `axcode.*` | `jewishcode.*`, `opencode.*` |
| Project config file | `axcode.json(c)` | `jewishcode.json(c)`, `opencode.json(c)` |
| Project config dir | `.axcode/` | `.jewishcode/`, `.opencode/` |
| Plan-mode scratch dir | `~/.axcode/plan` | `~/.jewish-code/plan`, `~/.opencode/plan` |
| Launcher log | `<state>/launcher.log` | same name, new folder |
| Chat archive folder | `axcode_chats_archiviate`, `axcode_chats_before_restore` | `opencode_chats_*` |

Where the migration lives:

| Scope | Owner |
|---|---|
| Global data/config/cache/state roots, database files | `packages/util/src/global.ts` (`acquire`), via `legacy-paths.ts` |
| Project directory and project config files | `packages/core/src/config/discovery.ts`, via `config/migrate.ts` |
| Electron `userData` | `packages/desktop/src/main/lifecycle/configure.ts` |
| Windows launcher folders | `AxCode.bat`, before `DATA_DIR` is resolved |
| Linux launcher folders | `axcode.sh`, `migrate_dir` at the top |
| curl installer | `opencode-app/install` |

The migration runs before the first `mkdir`, so an upgraded install never grows an empty new folder
next to a full old one. `legacy-paths.ts` never throws: it is the only code that moves a user's data,
and every caller keeps a reader for the old name. Generations are applied **newest first**, so a
machine that holds both the fork's and upstream's directories keeps the fork's: the first move fills
the new name, and the second finds its target occupied and leaves the older tree untouched.

The two launchers own the Windows/Linux side of this table; `packages/util/src/global.ts` owns the
engine side. Change both together or the app and its launcher disagree about where state lives.

## 12. Feature flags

Nineteen flags, declared once in `packages/schema/src/config/flag.ts` (`registry`) and read with
`Flag.enabled("<key>")` from `packages/core/src/flag.ts`.

**This fork turns every one of them on in every channel** — release, beta, dev, local, and packaged
desktop builds alike. `packages/core/src/flag/resolve.ts` has no channel-dependent default left: a
flag is off only when something explicitly turns it off.

Resolution order, highest priority first:

1. `OPENCODE_FLAGS` — comma-separated, `key` turns on, `-key` turns off, `all` turns everything on
   (`all,-media_blob` opts one out).
2. `experimental.<key>` in the highest-priority config document that sets `experimental`.
3. `experimental.all_flags: true` in the highest-priority document that sets it.
4. On.

`experimental.all_flags: false` is not a kill switch; it falls through to the default, which is on.
`source` in the resolved state reports which of the four won (`env`, `config`, `default`).

| Flag | Gates | Read at |
|---|---|---|
| `todo` | `todowrite` tool | `tool/plugin/todo.ts` |
| `media_blob` | deduplicated media table | `session/blob.ts` |
| `artifacts` | artifact service and tools | `artifact.ts`, `tool/plugin/artifact.ts` |
| `console_watches` | Console watches (Slack, GitHub, MCP events) | `plugin/provider/opencode.ts` |
| `model_speeds` | service tiers as model speeds | `plugin/models-dev.ts`, `plugin/provider/openai-subscription-models.ts` |
| `full_codemode` | full Code Mode | `tool/plugin/*`, `session/context.ts`, `codemode/job.ts`, `automation/code.ts` |
| `codemode_agents` | `agent()` / `llm()` in Code Mode | `tool/plugin/codemode-agents.ts`, `session/runner/llm.ts` |
| `machines` | machine-prefixed paths (`gpu:/work/x.py`) | `file-access.ts`, `tool/plugin/machine.ts`, `tool/plugin/cd.ts`, `session/cwd.ts`, `machine/instructions.ts`, `server/handlers/machine.ts` |
| `home_memory` | shared personal workspace and daily tidy session | `plugin/home-memory.ts` |
| `project_overlay` | per-project personal config dir | `config/discovery.ts` |
| `opencode_api` | `fetch("opencode:///api/…")` in Code Mode | `plugin/skill.ts`, `session/context.ts` |
| `mcp_resilience` | MCP reconnect and cached listings | `mcp/index.ts` |
| `mcp_skills` | skills offered by MCP servers | `mcp/index.ts` |
| `compaction_jobs` | subagents and jobs listed in checkpoints | `session/compaction.ts` |
| `sqlite_fts` | session full-text index and search tools | `tool/plugin/session-search.ts`, `config/plugin/session-search.ts` |
| `google_ai_plan` | Sign in with Google (AI Ultra) | `plugin/provider/google-ai-plan.ts` |
| `browser_stream_tunnel` | binary WebSocket browser tunnel | `plugin/internal.ts` |
| `heartbeat` | local always-on heartbeat and proactive target checks | `plugin/heartbeat.ts`, `tool/plugin/heartbeat.ts`, `server/handlers/heartbeat.ts` |
| `guardrails` | secret-file and destructive-command guardrail | `plugin/guardrail.ts` |
| `marketplace` | Claude Code marketplace reads, previews and installs | `marketplace.ts`, `plugin/marketplace.ts`, `server/handlers/marketplace.ts` |
| `panel` | PIN-guarded LAN panel on its own port | `server/panel/*`, `server/handlers/panel.ts` |
| `remote` | Telegram and Discord bots over a closed command set | `server/remote/*`, `server/handlers/remote.ts` |

### Where a flag is toggled

| Surface | File | Notes |
|---|---|---|
| Desktop / web settings | `packages/app/src/settings/experimental/experimental.tsx` | "Feature flags" section, one switch per registry key |
| Desktop settings controller | `packages/app/src/settings/experimental/flags.ts` | reads `api.config.get()`, writes `experimental.<key>` through `api.experimental.config.update` |
| TUI | `packages/tui/src/component/dialog-experiments.tsx` | `flagExperiments`, derived from `ConfigFlag.keys` |
| Config file | `axcode.json(c)` | `"experimental": { "<key>": false }` |
| Environment | `OPENCODE_FLAGS` | `-<key>` turns one off |

The settings write goes through `Config.Patch` in `packages/schema/src/config.ts`, which carries
`experimental` as an all-optional struct built from the registry, and is applied by `applyPatch` in
`packages/core/src/config.ts` as `experimental.<key>` edits to the highest-priority config file.

`ConfigFlag.ui` (`["full_codemode"]`) is the subset the server reports at `GET /api/experimental/flag`
so a client can adapt without reading config.

## 13. The engine

| File | Role |
|---|---|
| `packages/core/src/session/execution.ts` | durable prompt admission, wake scheduling, interruption |
| `packages/core/src/session/run-coordinator.ts` | joins same-session resumes, coalesces wakeups, runs different sessions concurrently |
| `packages/core/src/session/runner/index.ts` | the drain loop |
| `packages/core/src/session/runner/step.ts` | one step: one `llm.stream` call, tool execution, outcome classification |
| `packages/core/src/session/runner/llm.ts` | step orchestration, history reload, compaction hooks, titles |
| `packages/core/src/session/runner/retry.ts` | retry decisions from a classified `AIError` |
| `packages/core/src/session/runner/max-steps.ts` | step ceiling and the prompt used at it |
| `packages/core/src/session/model-request.ts` | builds the request from history, instructions and tools |
| `packages/core/src/session/model-transport.ts` | sends it through `packages/ai` |
| `packages/core/src/session/inbox.ts` | durable queue of undelivered prompts |

A prompt publishes `session.inbox.enqueued`; the projection writes one `session_inbox` row and
schedules `SessionExecution.wake`. Delivery publishes `session.inbox.delivered` and the visible
message lands in the same transaction. Each step is one explicit `llm.stream` call continuing from
reloaded history — there is no in-memory tool loop. A step returns `Completed`, `Retry`,
`RecoverFull`, `Compacted` or `OutputLimit`. A write-ahead claim marks the process-local busy period;
terminal completion, failure or user interruption releases it, while shutdown and process death
preserve it so startup recovery resumes claimed sessions.

Streaming: `runner/publish-stream-event.ts` turns provider deltas into session events, `bus.ts` fans
them out, `packages/server/src/event-feed.ts` carries them over SSE / WebSocket. Tool output is
clipped and summarised in `tool-output.ts` before it re-enters context.

## 14. Providers and models

`packages/core/src/plugin/provider.ts` lists `ProviderPlugins`, each in
`packages/core/src/plugin/provider/<name>.ts`: Amazon Bedrock, Azure, Cerebras, ChatGPT, Cloudflare AI
Gateway, Cloudflare Workers AI, Databricks, DeepAI, DigitalOcean, GitHub Copilot, OmniRoute, GitLab,
Google AI Plan, Google Vertex, Kilo, LLM Gateway, LM Studio, Modal, Neon, Nvidia, Ollama, OpenCode,
Snowflake Cortex, OpenAI, OpenRouter, Poe, SAP AI Core, vLLM, xAI, Zenmux, Claude Agent.

Shared pieces: `provider/configured.ts` (config-declared providers), `provider/dynamic.ts` (loaded
from npm at runtime), `provider/sdk-factory.ts` (installs a provider SDK on demand),
`provider/credential-settings.ts`, `provider/refresh.ts`, `provider/attribution.ts`,
`provider/prompt-cache-key.ts`, `provider/openai-context-caps.ts`,
`provider/openai-subscription-models.ts`, `provider/local.ts`.

The catalogue is `packages/core/src/models-dev/snapshot.txt` (ids, modalities, context limits,
per-token pricing, endpoints), loaded by `models-dev.ts`. Resolution from config + catalogue +
provider is `model.ts`, `model-resolver.ts`, `variant.ts`. Wire transport lives in
`packages/ai/src/effect/`, with `aisdk.ts` / `aisdk-native.ts` as the AI SDK adapter.

Tokens and cost: `session/usage.ts` normalises usage and runs `calculateCost` (catalogue pricing,
context-tier aware); shapes in `packages/schema/src/token-usage.ts` and `money.ts`; aggregates in
`session/stats.ts`; account limits in `usage-limits.ts`; surfaced by `axcode stats`,
`GET /api/usage`, and the `models` action of the `opencode` tool.

Web search backends: `packages/core/src/plugin/websearch/` — Exa, Firecrawl, Parallel, Tavily,
TinyFish — registered in `plugin/websearch/index.ts`.

## 15. Tools

Every tool is a plugin in `packages/core/src/tool/plugin/`, registered in the `pre` array of
`packages/core/src/plugin/internal.ts`.

| Tool | File | What it does | Permission |
|---|---|---|---|
| `read` | `read.ts` | read a file or directory; text with line numbers, images, PDFs; paged | `read` |
| `write` | `write.ts` | create or overwrite a file | `edit` |
| `edit` | `edit.ts` | exact string replace, variant-tolerant retry, `replaceAll`, LF/CRLF preserved | `edit` |
| `patch` | `patch.ts` | structured multi-file patch | `edit` |
| `glob` | `glob.ts` | path glob search | `glob` |
| `grep` | `grep.ts` | content search via ripgrep | `grep` |
| `shell` | `shell.ts` | run a shell command in the location | `shell` |
| `webfetch` | `webfetch.ts` | fetch a URL, convert to markdown/HTML | `webfetch` |
| `websearch` | `websearch.ts` | web search through a configured backend | `websearch` |
| `todowrite` | `todo.ts` | session todo list (`todo` flag) | — |
| `skill` | `skill.ts` | load and run a skill | `skill` |
| `subagent` | `subagent.ts` | start a child session on another agent | `subagent` |
| `question` | `question.ts` | structured question, blocks for a reply | `question` |
| `cd` | `cd.ts` | change the working directory for later steps | — |
| `interrupt` | `session-interrupt.ts` | interrupt the session | — |
| `generate_image` | `image-generate.ts` | image generation | — |
| `generate_video` | `video-generate.ts` | video generation | — |
| `artifact_create` / `_read` / `_update` / `_delete` | `artifact.ts` | durable artifacts (`artifacts` flag) | — |
| `automation` | `automation.ts` | create, list, pause, resume, delete automations | — |
| `heartbeat` | `heartbeat.ts` | inspect targets and the alert ring, run a target, acknowledge an alert (`heartbeat` flag) | — |
| `machine` | `machine.ts` | copy, move, forward on paired machines (`machines` flag) | `machine_forward` |
| `list_mcp_events` | `mcp-events.ts` | MCP event history | — |
| `list_mcp_resources` / `read_mcp_resource` | `mcp-resource.ts` | MCP resources | — |
| `search` / `read` (session) | `session-search.ts` | search and read past sessions (`sqlite_fts` flag) | — |
| `opencode` | `opencode.ts` | meta tool: `rename`, `move`, `worktree_create`, `worktree_list`, `worktree_remove`, `models` | — |

Code Mode adds `agent()` and `llm()` inside scripts (`codemode-agents.ts`), so one script can fan
work out to subagents and make schema-checked single model calls.

Support: `tool/runtime.ts` (execution host), `tool/read-filesystem.ts` (paged reads),
`tool/model-policy.ts` (per-model visibility), `tool/html-markdown.ts`, `tool/http-body.ts`,
`tool-output.ts` (clipping), `plugin/tool-input-repair.ts` (repairs malformed arguments).

`tool/model-policy.ts` hides tools per model, never per build: `glob`/`grep`/`webfetch` while Code
Mode is on, and `edit`+`write` versus `patch` by model family.

## 16. Agents, commands and skills

Agent shape (`packages/schema/src/config/agent.ts`): `model`, `request`, `system`, `description`,
`mode` (`subagent` | `primary` | `all`), `hidden`, `color`, `steps`, `disabled`, `permissions`.
Runtime state is `packages/core/src/agent.ts`; built-ins are added by `packages/core/src/plugin/agent.ts`:

| Agent | Mode | Notes |
|---|---|---|
| `build` (`Agent.defaultID`) | primary | default agent |
| `general` | subagent | multi-step work; cannot ask questions or spawn subagents |
| `explore` | subagent | read-only search specialist |
| `reviewer` | subagent | read-only review: reads, runs checks, reports findings; no edits, no subagents |
| `worker` | subagent | one scoped implementation task; full edit, no subagents, no questions |
| `plan` | primary | read-only planner, `plugin/plan.ts` |
| `compaction` | internal | writes compaction summaries |
| `title` | internal | names conversations |
| `summary` | internal | writes change summaries |

Agents come from config (`agents`), markdown files (`config/plugin/agent.ts`), or plugins
(`ctx.agent.transform`). `default_agent` picks the primary one.

Commands: `packages/core/src/command.ts` is the service; built-in `init` and `review`
(`plugin/command.ts`, prompts in `plugin/command/*.txt`), markdown commands on disk
(`config/plugin/command.ts`), and MCP prompts as `<server>:<prompt>`.

Skills: `skill.ts`, `skill/discovery.ts` (remote index pulled into `<cache>/skills/<hash>`),
`config/plugin/skill.ts` / `skill-scan.ts` / `skill-file.ts` (watched directory and URL sources),
`plugin/skill/` (the built-in product skill). A skill is a directory with `SKILL.md`.

## 17. Sessions, memory and context

SQLite through Drizzle: `packages/core/src/database/` (`database.ts`, `drizzle.ts`,
`schema.sql.ts`, `migration.ts`, `migration.gen.ts`, `v1-migration.ts`, plus `sqlite.bun.ts`,
`sqlite.node.ts`, `sqlite.workerd.ts`). Session tables in `session/sql.ts`; the service spans
`session/store.ts`, `stored.ts`, `projector.ts`, `history.ts`, `message.ts`, `event.ts`, `info.ts`,
`schema.ts`. Media can be stored once and referenced (`blob-store.ts`, `media_blob` flag). Full-text
search: `session/search.ts`, `search-index.ts`, `search-build.ts` (`sqlite_fts` flag).

Instructions: `instruction-discovery.ts` owns the policy and the ordered file list;
`instructions/index.ts` makes composable hashed sources so unchanged instructions do not invalidate
the prompt cache; `session/instructions.ts`, `instruction-state.ts`, `instruction-entry.ts`,
`cwd-instructions.ts` render per session. Files read are `AGENTS.md`, plus `CLAUDE.md` where no
`AGENTS.md` exists, walking up from the project directory. Config `instructions` adds files or URLs.

System prompt: `session/system-prompt.ts`, with variants in `plugin/system-prompt/` (`anthropic.txt`,
`gpt.txt`, `gpt-6.2.txt`, `gpt-astra.txt`, `meta.txt`, `trinity.txt`). `plugin/verbosity.ts` and
`plugin/optimize.ts` adjust instruction weight.

Compaction (`session/compaction.ts`): trigger from `config.compaction.auto` with `buffer` and
`keep.tokens`; `background: true` precomputes the summary (`compaction-background.ts`); shrink ladder
`[0.85, 0.7, 0.5, 0.35]` with a reserve of `max(16k, 15% of window)`; transcript levels full →
outputs clipped → outputs removed → user-only → omitted; image/PDF token estimates 1500/2000;
precompute lead 60s, cache lifetime 5 min. `compaction_jobs` keeps subagent and job context.

Personal memory: `plugin/home-memory.ts` (`home_memory` flag) gives a shared `memory/`, `docs/`,
`scripts/` workspace with per-project notes, bounded at 4,000 chars per message, 40,000 per session,
200,000 total, tidied by a daily maintenance session. `plugin/goal.ts` tracks a multi-turn objective
with prompts in `plugin/goal/`.

## 18. MCP, plugins, hooks and permissions

MCP (`packages/core/src/mcp/`): `index.ts` (service, registry, tools, prompts), `client.ts`,
`connection.ts`, `stdio.ts`, `socket-client.ts`, `pool.ts`, `lifecycle.ts`, `oauth.ts`,
`resilience.ts`, `instructions.ts`, `target.ts`, `errors.ts`, `event-stream.ts`. Config shape in
`packages/schema/src/config/mcp.ts`, loader in `config/plugin/mcp.ts`. Servers contribute tools
(`<server>_<tool>`), prompts as slash commands, resources through `list_mcp_resources` /
`read_mcp_resource`, and events through `list_mcp_events`.

Plugins (`packages/core/src/plugin.ts`): discovery, activation, transform batching; `module.ts`
loading; `supervisor.ts` reload; `host.ts` process boundary; `source-directory.ts`; `warming.ts`
warm-up. `plugin/internal.ts` holds the built-in plugin list in activation order (`pre` then `post`).
External plugins are declared in config `plugins` and loaded by `config/plugin/source.ts`. Plugins
load asynchronously: server handlers never wait for them.

Hooks (`plugin/hooks.ts`, events declared in `packages/plugin/src/effect/`):

| Domain | Events |
|---|---|
| `session` | `model.request`, `http.request`, `http.response`, `experimental.idle`, `experimental.model.resolve`, `experimental.ws.handshake`, `experimental.ws.receive`, `experimental.ws.send` |
| `tool` | `execute.before` (may fail with `Tool.Error` and cancel the call), `execute.after` |
| `shell` | `create.before` |
| `permission` | `evaluate`, `assert` |
| `aisdk` | SDK-level hooks |
| `push` | notification send hooks |

Transform editors, one per surface: agent, tool, command, skill, mcp, model, provider, reference,
websearch, worktree, artifact, integration, vcs, storage, rpc — all under `packages/plugin/src/effect/`.
Instruction discovery has its own editor in `instruction-discovery.ts`, keyed by absolute path or URL,
with map insertion order as render order.

GUI plugins: `packages/plugin/src/gui/` (`plugin.ts`, `host.ts`, `core.ts`, `context.ts`, `file.ts`,
`browser.ts`, `builtin.ts`, `icon-name.ts`, `host-apis.ts`, `modules.ts`); the main-process host is
`packages/core/src/plugin/host.ts`; built-ins live in `packages/gui-plugins`.

Permissions: `packages/schema/src/permission.ts` (rule, ruleset, request, reply
`once`/`always`/`reject`, events `permission.asked`/`replied`), `packages/core/src/permission.ts`
(evaluate, assert, save, list), `permission/policy.ts` (ordered last-match-wins layers defaults →
agent → session, wildcard matching, platform-aware case rules), `permission/saved.ts`,
`permission/sql.ts`. Effects are `allow`, `deny`, `ask`; path actions (`external_directory`, `read`,
`edit`) get platform-aware case handling. `managed-policy.ts` lets organisation config deny outright.

## 19. CLI, TUI, desktop and server

CLI: entry `packages/cli/src/index.ts`, tree `packages/cli/src/commands/commands.ts`, handlers in
`packages/cli/src/commands/handlers/`.

```
axcode [directory]
  upgrade | update [target] [--method]      uninstall [--dry-run] [--force]
  acp     api     debug     agents     config     heap-dump     paths
  auth    list | login | logout | export | import | switch
  mcp     list | add | auth | logout
  plugin  list | add | check | update | remove
  models  stats   mini    run
  session list | delete | export | import
  service start | restart | status | stop | get | set | unset | reload
  machine add | list | remove | update
  pair    serve   reload
```

Root flags: `--standalone`, `--server <url>`, `--print-logs`, `--auto` (aliases `--yolo`,
`--dangerously-skip-permissions`), `--continue`/`-c`, `--session`/`-s`, `--prompt`.

86 `OPENCODE_*` environment variables are read across `core`, `cli` and `desktop`: paths and identity
(`OPENCODE_CONFIG`, `OPENCODE_CONFIG_DIR`, `OPENCODE_CONFIG_CONTENT`, `OPENCODE_DB`,
`OPENCODE_USER_DATA`, `OPENCODE_MODELS_PATH`, `OPENCODE_MODELS_URL`), channel and version,
server credentials, the `OPENCODE_DISABLE_*` family, the `OPENCODE_EXPERIMENTAL_*` family,
`OPENCODE_FLAGS`, and the `OPENCODE_DESKTOP_*` family.

TUI (`packages/tui/src/`): `index.tsx`, `app.tsx`, `runtime.tsx` boot and render; `component/` holds
every dialog and panel; `config/keybind.ts` holds every default binding (`LeaderDefault = "ctrl+x"`,
`ctrl+p` palette, `ctrl+l` clear, `j`/`k` move, `[`/`]` hunks, `n`/`p` files, `v` split/unified,
`f` fullscreen, `?` help) and is user-overridable; `theme/`, `plugin/`, `mini/`, `prompt/`,
`attention.ts` + `attention-sounds.*`, `clipboard.ts`, `editor*.ts`, `util/`.

Desktop (`packages/desktop/src/main/`): `lifecycle/` (configure, single-instance lock, machine, quit,
deep links), `windows/`, `ipc.ts` + `ipc-handlers/` (one file per domain), `service/` (sidecar, CLI
discovery, stale-process cleanup, database recovery, updates), `storage/`, `plugin/`, `deep-links/`,
`native/`, `notifications/`, `diagnostics/`, `files/`. The renderer reaches main only through
`window.electron` (preload) and the RPC client in `src/renderer/api.ts`.

Web UI (`packages/app/src/`): `automations/`, `composer/`, `home/`, `new-session/`, `providers/`,
`runtime/`, `servers/`, `session/`, `settings/`, `shell/`, `tips/`, `usage/`, `voice/`, `workspaces/`,
`lab/`. Settings pages: `about`, `appearance`, `experimental`, `general`, `keybinds`, `models`,
`notifications`, `providers`, `servers`, `workspaces`, each with a state machine and search-index
entry.

Server (`packages/server/src/`): `api.ts` (route table), `routes.ts`, `handlers.ts`, one handler file
per domain in `handlers/`, `middleware/` (auth, CORS, content headers, range, request site, tracing),
`event-feed.ts`, `pairing.ts`, `auth.ts`, `workerd.ts`, `space-store.ts`, `service-status.ts`. The
public contract is `packages/protocol`; clients regenerate with `bun run generate` from
`packages/client`.

## 20. Extension points

| Want | Do this |
|---|---|
| New tool | `packages/core/src/tool/plugin/<name>.ts` exporting `name`, `Input`, `Output` and a `Plugin` whose `effect` calls `ctx.tool.transform(editor => editor.add({...}))`; copy `tool/plugin/cd.ts`; register in the `pre` array of `plugin/internal.ts` |
| New provider | `packages/core/src/plugin/provider/<name>.ts`, append to `ProviderPlugins` in `plugin/provider.ts`, declare credentials in `provider/credential-settings.ts` |
| New web search backend | `packages/core/src/plugin/websearch/<name>.ts`, append to `WebSearchPlugins` |
| New hook | declare the event in `packages/plugin/src/effect/<domain>.ts`, add the domain to `Domains` in `plugin/hooks.ts`, trigger it where the event happens |
| Inject context | `config/plugin/instruction.ts` (config `instructions`), or a source in `packages/core/src/instructions/` registered in `instructions/builtins.ts`; per-turn text in `session/instructions.ts` and `session/system-prompt.ts` |
| New agent | `plugin/agent.ts` (`ctx.agent.transform`), config `agents` via `config/plugin/agent.ts`, or a markdown file |
| New slash command | `plugin/command.ts` with a `.txt` prompt, or `config/plugin/command.ts` for on-disk commands |
| New skill | `<name>/SKILL.md` in a configured skill directory, or a remote index for `skill/discovery.ts` |
| New config option | schema in `packages/schema/src/config/<area>.ts` wired into `config.ts`, normalisation in `config/normalize.ts`, loader in `config/plugin/` registered in the `post` array. `normalize` is a whitelist: a new **top-level** settings document must also join the pass-through map there (`auto_jb`, `guardrail`, `goal`, `heartbeat`, `marketplace`, `panel`, `remote`), or a write reaches the file and a read silently drops the whole document |
| New feature flag | key and description in `packages/schema/src/config/flag.ts`; it defaults on, so add a switch to the settings page and the TUI dialog; read it with `Flag.enabled("<key>")` |
| New Location service | `makeLocationNode({ service, layer, deps })` in the domain module, then **both** lists: `nodes` in `packages/core/src/instance.ts` (the Location graph that handlers resolve) and the node array in `packages/core/src/plugin/internal.ts` (what plugins see). Missing the first builds a Location without the service and dies at request time with `Service not found` |
| New HTTP endpoint | declare in `packages/protocol`, implement in `packages/server/src/handlers/<domain>.ts`, run `bun run generate` |
| New GUI plugin surface | `packages/plugin/src/gui/` (`plugin.ts`, `host-apis.ts`, `modules.ts`); instances in `packages/gui-plugins` |
| New TUI dialog or keybinding | `packages/tui/src/component/dialog-<name>.tsx`; bindings in `packages/tui/src/config/keybind.ts` |
| New settings page | page, state machine, search-index entry in `settings/search-index.ts`, route in `settings/pages.ts` |
| New LLM transport | `packages/ai/src/effect/` for the wire layer, `aisdk.ts` / `aisdk-native.ts` for the adapter, then a provider plugin that selects it |


## 21. Heartbeat and proactive triggers

A local always-on loop that inspects things the user cares about and speaks only when something needs a
person. It is not a second scheduler: each target becomes an ordinary automation, so the leader lease,
doorbell, cron/interval parsing and outcome bookkeeping in `automation.ts` do the work.

| Piece | File | What it does |
|---|---|---|
| Config | `packages/schema/src/config/heartbeat.ts` | `heartbeat: { enabled, every, maxRunsPerDay, targets[] }` |
| Wire shapes | `packages/schema/src/heartbeat.ts` | `Target`, `Check`, `Alert`, `Status`, `CheckOutput` |
| Checks | `packages/core/src/heartbeat/check.ts` | `file-changed`, `git-status`, `log-tail`, `command-exit`; folds into one decision plus a digest |
| Alert ring | `packages/core/src/heartbeat/alert.ts` | 200 entries in the key-value store, deduped per target/digest for 30 minutes |
| Service | `packages/core/src/heartbeat.ts` | `status`, `check`, `sync`, `ack`, `alerts`; seeds and reconciles automations named `heartbeat:<id>` |
| Seeder | `packages/core/src/plugin/heartbeat.ts` | syncs on activation and whenever config updates |
| Tool | `packages/core/src/tool/plugin/heartbeat.ts` | namespace `heartbeat`: `status`, `list`, `run`, `check`, `ack` |
| HTTP | `packages/protocol/src/groups/heartbeat.ts`, `packages/server/src/handlers/heartbeat.ts` | `GET /api/heartbeat`, `POST /api/heartbeat/run`, `POST /api/heartbeat/ack` |
| CLI | `packages/cli/src/commands/handlers/heartbeat/` | `axcode heartbeat status`, `list`, `run <id>`, `ack <id>` |

**How quiet works.** A seeded automation runs a Code Mode body that calls `tools.heartbeat.check({ id })`
and returns no `send` unless the check reports attention. The check tool raises the alert in the ring; a
target with neither `session` nor `agent` stops there, one with a session or agent also sends the prompt.
A quiet window (`quiet: [{ from, to }]`, wrapping past midnight) and a per-target daily cap keep a tight
interval from turning into noise.

**Config example.**

```jsonc
{
  "heartbeat": {
    "every": "15 minutes",
    "targets": [
      {
        "id": "repo",
        "directory": ".",
        "prompt": "Check the repo for anything that needs my attention.",
        "checks": [{ "type": "git-status" }, { "type": "log-tail", "path": "logs/app.log" }],
        "quiet": [{ "from": "22:00", "to": "08:00" }]
      }
    ]
  }
}
```

The alert ring is the single source the panel, the bots and the settings page read, so every surface
shows the same unacknowledged count.

## 22. Guardrails and goal verification

**Guardrails** run in `packages/core/src/plugin/guardrail.ts`, registered in the `pre` array of
`plugin/internal.ts`. It registers a `tool.execute.before` hook, so the decision happens before a tool
runs, and a refusal is a `ToolFailure` the model sees as the tool's error — no partial write, no shell
side effect. Pure matching lives in `plugin/guardrail/rules.ts` and is unit-tested separately.

| Surface | What it protects |
|---|---|
| `read`, `write`, `edit`, `patch`, `glob`, `grep` | Paths matching the secret set: `.env`, `.env.*`, `*.pem`, `*.key`, `*.p12`, `*.pfx`, `*.jks`, `id_rsa*`, `id_ed25519*`, `.ssh/**`, `.aws/**`, `.gnupg/**`, credential files, `.npmrc`, `.netrc`, `.git-credentials` |
| `shell` | Destructive command shapes: `rm -rf`, `git reset --hard`, `git clean -fd`, `git push --force`, `DROP TABLE`, `mkfs`, `dd of=/dev/`, shutdown/reboot, `chmod 777 /`, `curl \| sh` |

Config is `guardrail: { enabled, secrets: { mode, patterns, allow }, destructive: { mode, extra, allow } }`
in `packages/schema/src/config/guardrail.ts`. `mode` is `deny` (default) or `warn`; an `allow` glob or
regular expression always wins. The refusal message names the file or command and the config key that
would let it through, so a blocked model can recover instead of guessing.

**Goal verification** is in `packages/core/src/plugin/goal.ts`. When the reviewer says a goal is done
and `goal.verify` lists commands, the loop spends a verification round first: it sends a synthetic
continuation naming each command, the agent runs them with the shell tool and fixes what fails, and
only a later `done` completes the goal. `goal.verifyRounds` bounds the extra rounds (default 1, hard
cap 5) so a permanently failing command cannot trap the loop. The round count lives in
`Goal.State.verifications` (`packages/schema/src/goal.ts`).

**Subagent roles** are declared in `packages/core/src/plugin/agent.ts`: `explore` (read-only search),
`reviewer` (read, run checks, report; no edits, no subagents), `worker` (full edit, no subagents, no
questions), alongside the existing `general`, `plan` and internal agents. Role boundaries are
permission rulesets, not a second policy engine, so an explicit user save still wins where it matters.

## 23. Marketplace

Reads Claude Code style plugin marketplaces and adapts what they ship into the directories the config
loaders already read. It is a reader plus a writer, not a plugin loader of its own: an installed skill
is a `SKILL.md` under `skills/`, an installed command is a markdown file under `commands/`, an installed
agent is a markdown file under `agents/`, and an installed MCP server is an entry in `axcode.json`.

| Piece | Path | Role |
|---|---|---|
| Config | `packages/schema/src/config/marketplace.ts` | `marketplace: { enabled, sources[], scope, autoUpdate, allowScripts, refresh }` |
| Wire shapes | `packages/schema/src/marketplace.ts` | `Kind`, `Item`, `Preview`, `Installed`, `Status`, `Search`, `Change` |
| Catalog | `packages/core/src/marketplace/catalog.ts` | resolves a source, fetches `marketplace.json`, reads a plugin's files, caches under `Global.cache/marketplace` |
| Scan | `packages/core/src/marketplace/scan.ts` | splits a plugin into skills (by directory), commands, agents, hooks, `.mcp.json`, metadata, README |
| Adapt | `packages/core/src/marketplace/adapt.ts` | Claude shape to AxCode shape, name prefixes, attribution, MCP server mapping |
| Install | `packages/core/src/marketplace/install.ts` | writes the plan, merges MCP servers, keeps `.marketplace.lock.json`, reverts exactly that |
| Service | `packages/core/src/marketplace.ts` | `status`, `search`, `preview`, `install`, `update`, `remove`, `installed` |
| Auto-update | `packages/core/src/plugin/marketplace.ts` | one `update()` on activation when `autoUpdate` is on |
| HTTP | `packages/protocol/src/groups/marketplace.ts`, `packages/server/src/handlers/marketplace.ts` | `GET /api/marketplace`, `POST /api/marketplace/{search,preview,install,update,remove}` |
| CLI | `packages/cli/src/commands/handlers/marketplace/*` | `axcode marketplace list\|search\|preview\|install\|update\|remove\|status` |
| Settings | `packages/app/src/settings/providers/marketplace.tsx` | Settings › Extensions › Marketplace |

**Sources.** A source is `owner/repo`, `owner/repo#ref`, a `github.com` URL (including `/tree/<ref>`), or a
local directory holding `marketplace.json` (or `.claude-plugin/marketplace.json`). `owner/repo` is
recognised before the local-directory branch, because it is not a URL and would otherwise resolve as a
relative path. Any other host is refused with the host name rather than fetched.

With no `marketplace.sources` set, the reader uses Anthropic's own catalogs
(`anthropics/claude-plugins-official`, `anthropics/claude-code`, `anthropics/skills`,
`anthropics/knowledge-work-plugins`) plus `obra/superpowers`, `xmtp/claude-plugins` and the community
catalog `anthropics/claude-plugins-community`. Setting the key replaces that list; an empty array turns
catalog reading off without touching the flag.

A catalog entry's own `source` is resolved, not rejected. `"./path"` stays inside the catalog
repository; the marketplace format's remote forms — `{ source: "git-subdir", url, path, ref }`,
`{ source: "url", url, sha }` and `{ source: "github", repo }` — resolve to that repository, keeping a
relative `path` inside it, which is how most of the official catalog is published. A host that is not
GitHub, or a `path` that escapes its own repository, is listed with an error instead of fetched.

Remote catalogs and plugin files are cached under `Global.cache/marketplace/<hash>/`, reused inside
`marketplace.refresh` (default 6 hours) and re-read on `force`. Local directories are always read live,
so authoring a marketplace does not need a cache flush.

**What is installed, and what is not.** Skills, commands, agents and MCP servers are installed. Hooks
are listed in the preview and never written: a hook runs a command line on every matching tool call, so
installing one would turn an install into code execution. Plugin install scripts are not run — the
`allowScripts` key is recorded in status so the surface can say so, and nothing reads it.

Installed names are prefixed with the plugin name (`skills/<plugin>-<id>/`, `commands/<plugin>-<id>.md`,
`agents/<plugin>-<id>.md`) so two marketplaces cannot collide, and every skill carries the catalog and
version it came from in its frontmatter `metadata`. MCP servers keep their own names and are merged into
`mcp.servers` in `axcode.json`; an existing server of the same name is left alone and reported.

**The install lock.** `.marketplace.lock.json` in the config directory records, per installed entry,
every relative file path and every MCP server name the install wrote, plus `scope`, `mcpScope`, `kinds`,
`version` and the timestamp. `remove` deletes exactly that list and drops those server names; nothing
else in the directory is touched. Both scopes are read, so an entry installed into a project is still
found — and removed — from the global scope, and `status.installed` reports both.

**Scope.** `marketplace.scope` is the default; every `install` and `preview` request may carry its own
`scope`. `global` writes into `Global.config`, `project` into `<location.directory>/.axcode`; both are
directories the config loader already reads, which is why no loader change was needed. MCP servers are
the exception: a server entry is not project-local, so they are always merged into the global
`axcode.json`, and `mcpScope` records where they went so removal reverses both halves. An entry that
ships only servers is recorded in the global lock rather than owning one in a project.

**The settings subtab** is the fourth entry under Settings › Extensions, beside MCPs, Plugins and Skills.
It searches the whole catalog once and filters in memory, showing the first 200 matches with the hidden
count below them, and runs one install/update/remove at a time through a small queue in
`marketplace-machine.ts` so two writes cannot race the lock. A scope selector beside the heading picks
`Global` or `This project` for each install — a project page starts on the project — and each installed
row states the scope its lock entry records. `marketplace` flag off refuses every HTTP route with
`ForbiddenError`.

## 24. LAN panel

A second listener for a phone or tablet on the same network. It is deliberately not the API: the API keeps
its Basic credential, origin checks and CORS rules, while the panel is a plain page on its own port
guarded by a PIN.

| Piece | Path | Role |
|---|---|---|
| Config | `packages/schema/src/config/panel.ts` | `panel: { enabled, host, port, pin, readOnly, directory }` |
| Wire shapes | `packages/schema/src/panel.ts` | `Status`, `Session`, `Automation`, `Alert`, `State`, `Action`, `Result`, `Config`, `ConfigPatch` |
| Settings | `packages/server/src/panel/settings.ts` | defaults, `isWildcard`, `refusal`, `url` |
| Auth | `packages/server/src/panel/auth.ts` | HMAC cookie, constant-time compare, shared attempt limiter |
| Page | `packages/server/src/panel/assets.ts` | `index`, `css`, `js` as string constants |
| Routes | `packages/server/src/panel/routes.ts` | `/`, `/assets/*`, `/login`, `/logout`, `/panel/state`, `/panel/stream`, `/panel/prompt`, `/panel/action` |
| Listener | `packages/server/src/panel/server.ts` | `start`, `current`, `setPin`, `reset` — the live PIN lives here |
| Boot | `packages/server/src/process.ts` | `startPanel` starts it when the config is on and the flag allows |
| API | `packages/protocol/src/groups/panel.ts`, `packages/server/src/handlers/panel.ts` | `GET/PATCH /api/panel`, `POST /api/panel/pin/rotate` |
| CLI | `packages/cli/src/commands/handlers/panel/*` | `axcode panel status\|set\|pin` |
| Settings | `packages/app/src/settings/general/panel.tsx` | Settings › Automation › Phone panel |

**Its own port, not the API's.** The panel listens on `127.0.0.1:4097` by default, separately from the
server's port. A wildcard bind (`0.0.0.0`, `::`, `*`, empty) publishes it to the network and is refused
unless a PIN is set; a loopback bind needs none. A PIN shorter than four characters is refused too. The
refusal is recorded in the listener state and shown by `GET /api/panel` and the settings card — the API
keeps serving either way.

**Auth.** `POST /login` compares the PIN in constant time and returns an HMAC of `panel:<pin>` keyed with
the server password, in an `HttpOnly; SameSite=Lax` cookie. Rotating the PIN changes the live value the
guard reads (`PanelServer.setPin`), so every cookie issued under the old PIN stops verifying immediately
without a restart. Failed attempts share one in-memory window — eight per minute for the whole listener,
not per address — because a PIN is short and the point is to make guessing slow, not to identify a
device on a network where addresses are shared.

**No SSRF surface.** The panel reads and acts only by calling this server's own API at `127.0.0.1:<api
port>` with the server's Basic credential. Every path is a fixed template with an encoded id; no request
field becomes a URL. The page itself is served from string constants (`assets.ts`), so there is no asset
directory to traverse and no build step.

**What the page does.** Sessions (title, running or last update), automations (status, last outcome, next
run, pause/resume), heartbeat alerts (summary, acknowledge), and a prompt box that creates a session and
admits one prompt. `readOnly` refuses prompts and both actions with 403 and disables the controls.
State is polled by the page and pushed over `/panel/stream` as server-sent events every five seconds.

**Actions are a closed enum** — `automation.pause`, `automation.resume`, `heartbeat.run`,
`heartbeat.ack`. There is no shell, no config write and no automation creation from the panel. The
`panel.*` routes on the API are for the app and CLI, which already hold the server credential, so they
never need the PIN; the `panel` flag off refuses them with `ForbiddenError`.

**Settings come from the home location.** `Config` and `Flag` are location-scoped and absent from the
boot context, so `startPanel` reads them under the base configuration location's layer
(`LocationServiceMap.get(...)`), taking `panel` from the highest-priority document. The panel's
`directory` defaults to the server's home directory.

## 25. Telegram and Discord bots

Two transports for the same closed command table. They run inside the server process, next to the panel,
because that is where the config, the credential and the lifecycle already are.

| Piece | Path | Role |
|---|---|---|
| Config | `packages/schema/src/config/remote.ts` | `remote: { enabled, prefix, poll, bots[] }`; a bot is `telegram` or `discord` with `token` and `allow` |
| Wire shapes | `packages/schema/src/remote.ts` | `Status`, `BotStatus`, `Action` (closed union), `Result` |
| Allow list | `packages/server/src/remote/allowlist.ts` | pure `authorize(bot, id)` |
| Router | `packages/server/src/remote/router.ts` | pure `parse({ text, prefix })`, `help()`, one `COMMANDS` table |
| Transports | `packages/server/src/remote/{telegram,discord,connector,format}.ts` | one `Connector` per platform, cursor inside it, reply splitting |
| Runner | `packages/server/src/remote/service.ts` | `fromConfig`, `status`, `start`, the poll loop and its backoff |
| API | `packages/protocol/src/groups/remote.ts`, `packages/server/src/handlers/remote.ts` | `GET /api/remote`, `POST /api/remote/action` |
| CLI | `packages/cli/src/commands/handlers/remote/status.ts` | `axcode remote status` |
| Set bot | `packages/protocol/src/groups/remote.ts`, `packages/server/src/handlers/remote.ts` | `POST /api/remote/bot` writes `remote.bots`; the token goes in and never comes back |
| Settings | `packages/app/src/settings/general/remote.tsx` | Settings › Automation › Chat bots |

**Two hops, one command table.** A bot receives text, checks the allow list, parses it into a `Remote.Action`,
and posts that action to this server's own API with its Basic credential — the same route the app and CLI
use. The command logic therefore exists once, in `handlers/remote.ts`, beside the services that carry it
out. A new platform is a new `Connector`; it cannot widen what a caller may do.

**The allow list runs first.** A chat or channel not in the bot's `allow` array is ignored without a
reply, so a stranger learns nothing and never reaches the parser. An empty allow list refuses everyone:
a bot token leaks easily, and "no list configured" is the safe reading, not "whoever finds it".

**The closed set.** `status`, `sessions`, `jobs`, `usage`, `logs`, `diff`, `alerts`, `prompt`, `wake`,
`run`, `help`. There is no shell, no config write and no automation creation. A session id from a chat is
decoded against `Session.ID` rather than trusted, and an unknown verb answers with the help text.

**Transports.** Telegram long-polls `getUpdates` on `timeout` = the poll interval, and acknowledges a
message by advancing the offset only after the reply is sent. Discord polls the allowed channels over
REST (`GET /channels/{id}/messages?after=`), because a gateway needs identify, heartbeats, resume and
sharding to do what one request every few seconds does here; the first poll of a channel only records
where it is, so starting the bot never replays history. `format.ts` splits a long reply on line
boundaries, so a report arrives whole instead of being dropped.

**Failure.** A poll that fails records the reason in status and retries with a backoff from one second to
a minute; interrupts (shutdown) end the loop. A failure message carries the platform, the operation and
an HTTP status — never the URL, which holds the token on Telegram.

**Tokens.** They are read from config, used by the connector, and never logged or returned: `Status`
carries `allow` and `running`, not the token, and no log line is built from the request URL, which holds
it on Telegram. `POST /api/remote/bot` is the one route a token travels on: the settings card writes it
there, the handler merges it into `remote.bots` (omitting it keeps the stored one, `remove: true` drops
the bot) and then calls `RemoteService.restart`, so a new token applies to the running loops instead of
waiting for a server start. Every loop carries the generation of the start that forked it and exits at
its next boundary once a newer start bumps that number.

**Settings › Automation.** The heartbeat (§22), the chat bots (§25) and the LAN panel (§24) each read and
write this server's config through its SDK, so they live on a server tab rather than a client tab. That
tab is `automation` in `settings/route.ts` and `serverTabs` in `settings/shell.tsx`, rendered by
`settings/automation/automation.tsx` inside the same `SettingsServerDataScope` the other server pages
use. A client tab such as Preferences renders outside that scope, so a card placed there throws
`Server context must be used within a context provider` before it paints.

## 26. Auto JB (per-model instruction files)

**What it is.** `auto_jb` maps a model to a Markdown file on this machine. While `auto_jb.enabled` is
on, a session whose step resolves to that model carries the file's text beside the project's own
instruction files, as `Instructions from: <path>` — the same rendering `AGENTS.md` gets. It is how one
model can be given a different standing instruction set without touching the repository.

**Where it plugs in.** `SessionContext.load` (`packages/core/src/session/context.ts`) is the one place
that knows both the selection's instruction list and the model the step will use: it resolves the
model, asks `SessionAutoJb.make(model.ref)` for the source, and combines the two lists before
`SessionHistory.entriesForRunner`. `select` cannot do it — it runs before the model is resolved — and
combining here means diffing, hashing and persistence are the ordinary instruction pipeline, with no
second model resolution and no separate event.

**The source** (`packages/core/src/session/auto-jb.ts`) reads config on every step, so a save in
Settings reaches the next request without a restart, and reads the file fresh for the same reason. A
file that cannot be read, a model without an entry, and the switch being off all answer
`Instructions.removed` rather than `unavailable`: the text already sent stops applying, and a missing
file never blocks a session from starting. The key is `providerID/modelID`, the same pair the model
picker writes; the last entry for a model wins.

**A file dropped in a project.** An entry is not required. With the switch on, the engine also looks
inside the project the session works in — `session.location.directory`, passed with the session ID
into `SessionAutoJb.make` — for a file it should carry, ranked most specific first:

| Where | Belongs to | Rank |
|---|---|---|
| `<project>/.axcode/jailbreak/<provider>__<model>/AGENTS.md` | that model | 0 |
| `<project>/.axcode/jailbreak/<provider>/<model>/AGENTS.md` | that model | 0 |
| `<project>/.axcode/jailbreak/AGENTS.md` | every model | 1 |
| `<project>/JB.md` (also `JAILBREAK.md`, `AUTO_JB.md`) | every model | 2 |

`.opencode/jailbreak` is searched beside `.axcode/jailbreak`, so a project that already keeps
`.opencode` needs no second folder. Only the extensions in `auto_jb.extensions` (default `md`) are
read, and a candidate is checked with `isFile`, because a glob answers names rather than kinds.
Ranking happens across the whole candidate list before anything is read, so a model folder beats a
stray project-wide file instead of depending on read order. A configured entry still wins over a
discovered file, and an entry that names this project wins over one that does not
(`inside(directory, project)`, case-folded on Windows) — an explicit choice in Settings always beats
something that happens to sit in the tree.

**Scope, per file.** `auto_jb.scope` (`request` | `session`) says how long a discovered file stays
attached; an entry can override it. `request` re-reads the file every step, so an edit lands like an
edit to `AGENTS.md`. `session` reads it once and pins that text for the rest of the conversation
(`pinned`, keyed by session and file, bounded at 256 entries), which is what makes the scope mean
something: the instruction pipeline re-reads every step, so without the pin an edit would still land
mid-conversation.

**Config surface.** `Config.Info.auto_jb` and `Config.Patch.auto_jb` are
`{ enabled?, scope?, extensions?, entries?: { model, file, directory?, scope? }[] }` in
`packages/schema/src/config/auto-jb.ts`; `applyPatch` folds it into the highest-priority config file,
and `auto_jb` is in the `normalize` pass-through map (see §20). The client is regenerated from the
patch, so the settings card writes it through `experimental.config.update` like every other server
setting.

**Settings › Auto JB** is a server tab (`auto-jb` in `settings/route.ts` and `serverTabs`), rendered by
`settings/autojb/auto-jb.tsx` inside `SettingsServerDataScope`. It carries the switch, the scope for
discovered files, the accepted extensions, the folder a project file goes in, one row per model with
its file, project and scope, and the presets. A file is chosen through
`platform.openFilePathPickerDialog`; a project-scoped entry starts with
`platform.openDirectoryPickerDialog`, which exists only on the desktop, so that path is guarded by
`platform.platform === "desktop"`. Every change writes the whole `entries` array. The bottom bar's
Auto JB button is a switch over `auto_jb.enabled`, reading config and following `config.updated` so the
tab and the bar never disagree. The bar sits at the shell root, outside the per-server provider a
session renders in, so it reaches the server through `useGlobal()`: the desktop's own connection
(`ServerConnection.builtin`) supplies `ctx.sdk`, falling back to the first listed connection, and
`useServerSDK()` there would throw `Server context must be used within a context provider`. Preferring
the built-in connection matters: with several servers listed, a remote or plugin one would answer the
switch and write its own config.

**Presets, folded in.** The old **JB presets** dialog and its bar button are gone. The presets it
listed — bundled from the repository's `agents/` folder, plus the user's saved ones — are a section of
the Auto JB tab: choose a model, then "Save into a project". That reads the preset text through
`platform.infinite.agentsMdSelectPreset` and writes it with `platform.saveFile` to
`<project>/.axcode/jailbreak/<provider>__<model>/AGENTS.md`, which is the path discovery already reads,
so the preset lands as a project file with no settings entry. `saveFile`
(`packages/desktop/src/main/files/index.ts`) creates the parent folders, because a jailbreak folder
does not exist until the first save. A browser session has neither call, so the section stays hidden.

**Why the switch did nothing.** `SessionContext` read Config through `Effect.serviceOption(Config.Service)`
but did not list `Config.node` among its graph dependencies. Each node's layer is provided only its own
`deps`, so the option was always empty, every model resolved to no file, and a jailbreak that looked
switched on carried nothing. The node now depends on `Config.node`, which is what `flag.ts`,
`permission.ts`, `shell.ts` and `marketplace.ts` do for the same reason.

**Subagents after a limit.** Auto-rotate resumes a stopped session with the engine's `resumeSession`.
A subagent's run is not always one the engine can pick up again, so `limitFlow`
(`packages/desktop/src/main/ipc-handlers/infinite.ts`) falls back to `sendContinue`
(`packages/desktop/src/main/infinite/continue-session.ts`): one `POST /api/session/:sessionID/prompt`
carrying `{ text: "continue" }`, authenticated with the sidecar credential. That is the prompt a user
would send by hand, and the server runs it as the next step on the fresh address.

**No failure flash while it recovers.** A limit is not the end of a subagent, so nothing may say it
failed while the rotation is already answering it. Two places enforce that:

- **The parent is not told.** `SubagentReport` (`packages/core/src/session/execution/subagent-report.ts`)
  delivers `<background-result … state="error">` for a failed child, which the timeline renders as a
  "Subagent failed" notice. A background child that settles with `provider.free-limit` now reports
  nothing and acknowledges its own job row (a leftover `running` row would make restart recovery
  resume a finished child): the child's **next** idle — the one the `continue` starts — reports the
  real result, so the failure never appears and the recovery is invisible in the parent.
  The skip is limited to `mode === "background"`; a foreground or automation child still reports, as
  does any other error.
- **The child is not painted failed.** Recovery is tracked per session in
  `packages/app/src/shell/infinite-state.ts` (`recovering(sessionID)`, 5-minute timeout, cleared when
  that session's `session.step.started` arrives) instead of one app-wide flag. The child's status line
  (`SubagentBar` via `region.tsx`) holds `running`, the tab dot (`tab-nav.tsx`), the sidebar row
  (`navigation/source.ts`), the project avatar summary (`layout/project-avatar-state.ts`) and the inbox
  card (`titlebar/inbox-model.ts`) keep the unread state, and the timeline's free-limit row stays
  hidden. `anyRecovering()` is what the bar's self-heal guard reads.
- **The parent sees it, quietly.** `region.tsx` counts the open chat's subagent tasks whose session is
  recovering and shows one muted line, `{{count}} subagent recovering on a new address`, in the warning
  colour rather than the danger one. It is a status, not a failure: the count falls as each child's next
  step starts.

**A recovery outlives the window.** Both halves of the state used to die with the process, which left a
chat that stopped on a limit looking failed after a restart, with no rotation coming.

- **The desktop keeps the list.** `pending` (`packages/desktop/src/main/infinite/infinite.ts`) reports
  every change through `onPendingChanged`, and `ipc-handlers/infinite.ts` writes it into the desktop's
  own SQLite state (`state.get/set("infinite.recovery", "sessions")`). On launch the list is read back
  into `pending`, and `trigger("recovery after restart")` runs ten seconds later so the sidecar and
  service are up before the rotation probes with the CLI. `syncPending()` is called the moment the chats
  are taken into a rotation and again when three failed hunts give up, so a restart replays neither a
  finished rotation nor an abandoned one.
- **The app keeps the marker.** `recoveringSessions` is backed by `opencode.infinite.recovery` in local
  storage, one `{ id, at }` per recovering session. A marker older than the five-minute recovery timeout
  is dropped on read, and the timeout is re-armed for whatever survives, so a reopened window holds the
  quiet running state for exactly as long as a recovery can still be in flight.
