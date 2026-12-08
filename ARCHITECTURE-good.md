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
  that failed, still configures. See `packages/core/src/config/discovery.ts` and `config/migrate.ts`.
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
| Launcher state (Windows) | `%LOCALAPPDATA%\axcode` | `%LOCALAPPDATA%\opencode` |
| Launcher state (Linux) | `~/.config/axcode` | `~/.config/opencode` |
| CLI install | `~/.axcode/bin/axcode[.exe]` | `~/.opencode/bin/opencode` |
| Data / config / cache / state | see §6 | `<base>/opencode` |
| Electron `userData` | `%APPDATA%\ai.axcode.desktop` | `%APPDATA%\ai.opencode.desktop` |
| Database file | `axcode.db` | `opencode.db` |
| Renderer storage namespaces | `axcode.*` | `opencode.*` |
| Project config file | `axcode.json(c)` | `opencode.json(c)` |
| Project config dir | `.axcode/` | `.opencode/` |
| Plan-mode scratch dir | `~/.axcode/plan` | `~/.opencode/plan` |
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
and every caller keeps a reader for the old name.

The two launchers own the Windows/Linux side of this table; `packages/util/src/global.ts` owns the
engine side. Change both together or the app and its launcher disagree about where state lives.
