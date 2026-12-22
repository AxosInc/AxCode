# PASSDOWN — AxCode / OpenCode fork, state of the job

You are taking over an active engineering session on a fork of OpenCode, shipped as **AxCode**.
Read this file top to bottom before touching anything. It carries the environment, the build
recipes, the rules, the traps that already cost hours, and what is broken right now.

Voice and behaviour for this bench live in `AGENTS.md` at the repo root. Read that too. This file
is the engineering half.

---

## 1. What the product is

One engine, two shells:

| Piece | Path | What it is |
| --- | --- | --- |
| Engine (CLI + server) | `opencode-app/packages/cli`, `packages/server`, `packages/core` | Bun/TypeScript. Bundled as a single 259 MB `axcode.exe`, run as a background service by both shells. |
| Electron desktop | `opencode-app/packages/desktop` + `packages/app` (Solid UI) | The shipped Windows product. NSIS installer, self-updating from GitHub releases. |
| Rune (native) | `opencode-app/rune` | Rust reimplementation of the same product on Rune's widget stack. Ships separately, reads the **same** sessions DB. |

Both shells drive the **same** bundled CLI. Anything added to the engine (`packages/core`,
`packages/server`, `packages/protocol`) appears in both UIs for free; only the UI layer differs.

Repo root is `D:\apps\Jewish-Code` (git root). Everything product-side is under `opencode-app/`.
The fork is `AxosInc/AxCode` on GitHub. Local branch is `main`, pushed as **`dev`**:
`git push origin HEAD:dev`.

---

## 2. Rule zero — how work happens here

- **No comments in code, ever.** Not above a function, not inline, not `// FILL`. Reasoning,
  provenance and citations go in markdown (`rune/port/briefs/*.md`, `rune/port/notes/*.md`).
  Config files (`Cargo.toml`, JSON, `.ps1`) may keep theirs.
- **No tests in Rune, by design.** No `#[test]`, no `#[cfg(test)]`, no mocks, no fixtures.
  Verification is: build it, run it, click it. The Electron/core tree does have tests — use them
  there (`bun test <file>` from the package directory), but never add tests to `rune/`.
- **Never claim something works without running it.** Build, launch, click, then say so.
- **One build target per command.** Never a multi-target build.
- **Never publish a release without the owner saying "release".** Pushing to `dev` is always fine.
- **Never restart the owner's live service.** Never `taskkill /IM wireproxy.exe`.
- **When testing the app, kill the exact PID, never the image name.** AxCode, OpenCode and Rune all
  run the same binaries (`AxCode.exe`, `opencode-desktop.exe`, `opencode-cli.exe`). A
  `Stop-Process -Name` or `taskkill /IM` takes out the owner's live windows and the shared service
  alongside the build under test. Find the process by `ExecutablePath`
  (`Get-CimInstance Win32_Process`), read its `ProcessId`, kill that id only.
- **Never delete working code to restart a surface.** All Rune port work is additive and corrective.
- **A user-visible feature lands in both trees in the same change**, or `rune/docs/parity.md`
  gets a row saying which tree is behind and why.
- Reply in English. No preamble, no recap after the work — the artefact is the message.
- Commit identity is `AxosInc <axos@axosinc.dev>`; conventional commits, one logical change each.
  `-c user.name=AxosInc -c user.email=axos@axosinc.dev`.

---

## 3. Toolchain and environment

Windows 11, PowerShell 5.1 (**`pwsh` is not installed** — use
`powershell -NoProfile -ExecutionPolicy Bypass -File <script>`), git, Bun 1.4.x, Rust stable MSVC.

Every Rust-touching command needs the MSVC toolchain pinned, or `napi`/`terminal` build scripts
pick the GNU target and fail:

```powershell
$env:RUSTUP_TOOLCHAIN='stable-x86_64-pc-windows-msvc'
```

PowerShell traps that already burned time:

- Native commands piped into `Select-Object`/`Select-String` return **exit code 1** even on success
  (stderr becomes a `RemoteException`). Judge by output, not `$LASTEXITCODE`.
- `&&` is invalid. Use `;`. No `rg` — use `Select-String`. No `Join-String`.
- Deep recursive greps over `node_modules` exceed the 120 s tool timeout.
- `$env:HTTP_PROXY` / `HTTPS_PROXY` are set to `http://127.0.0.1:18120` (WARP wireproxy) and **break
  large GitHub uploads**. Clear them for `gh` and big transfers:
  `$env:HTTP_PROXY=''; $env:HTTPS_PROXY=''; $env:ALL_PROXY=''`.

---

## 4. Build recipes

### 4.1 Engine CLI (what both shells bundle)

```powershell
cd D:\apps\Jewish-Code\opencode-app\packages\cli
Remove-Item Env:OPENCODE_TARGET -ErrorAction SilentlyContinue
$env:OPENCODE_CHANNEL='prod'; $env:OPENCODE_VERSION='1.0.14'
$env:RUSTUP_TOOLCHAIN='stable-x86_64-pc-windows-msvc'
bun run build --single --baseline
```

Output: `packages/cli/dist/cli-windows-x64-baseline/{bin\axcode.exe, package.json}`.

- `--single` = current platform only, `--baseline` = no AVX2 requirement. The Electron packer
  looks for the **baseline** package by name; a non-baseline build is silently ignored.
- A build without `OPENCODE_VERSION` stamps a preview version `0.0.0-<branch>-<timestamp>`, which
  makes the desktop app write that as its bundled CLI version and turns its updater off.
  Release builds must be `OPENCODE_CHANNEL=prod OPENCODE_VERSION=<x.y.z>`.

### 4.2 Electron desktop

```powershell
cd D:\apps\Jewish-Code\opencode-app\packages\desktop
$env:OPENCODE_CHANNEL='prod'; $env:OPENCODE_VERSION='1.0.14'
$env:RUSTUP_TOOLCHAIN='stable-x86_64-pc-windows-msvc'
bun run build
```

Copies the built CLI into `resources/axcode-cli.exe`, writes `resources/axcode-cli.version`, builds
the renderer into `out/`. Dev loop is `bun run dev` in the same folder.

### 4.3 Installer (two passes, this is the trap)

`pack` erases `dist/desktop` at the start, so the unpacked app must live **outside** it:

```powershell
cd D:\apps\Jewish-Code\opencode-app\packages\desktop
$env:OPENCODE_CHANNEL='prod'; $env:OPENCODE_VERSION='1.0.14'
bun run pack                                   # -> opencode-app\dist\desktop\app
Move-Item ..\..\dist\desktop\app ..\..\dist\prepacked-<ver>
$env:OPENCODE_DESKTOP_APP='D:\apps\Jewish-Code\opencode-app\dist\prepacked-<ver>'
bun run pack                                   # -> dist\desktop\axcode-desktop-win-x64.exe
```

`latest.yml`, the blockmap and `builder-debug.yml` land in `packages/desktop/dist`, not in
`opencode-app/dist/desktop` — copy them across before publishing.

### 4.4 Rune bundle

```powershell
cd D:\apps\Jewish-Code\opencode-app
$env:RUSTUP_TOOLCHAIN='stable-x86_64-pc-windows-msvc'
bun script/build-rune.ts --profile release-thin --out dist/rune
```

`release-thin` is thin-LTO: near-release runtime in ~6m40s. Output `dist/rune/opencode-desktop.exe`
plus a staged `opencode-cli.exe` + `opencode-cli.version`.

Rune stages the CLI from `packages/cli/dist/cli-windows-x64` (plain x64), the Electron packer from
`cli-windows-x64-baseline`. If you need both shells fresh, build both folders.

Launch (owner's move — it restarts their live service):

```powershell
cd D:\apps\Jewish-Code\opencode-app\dist\rune
.\opencode-desktop.exe
```

---

## 5. Release procedure (only on the owner's word)

1. `packages/desktop/resources/axcode-cli.version` ← the new version (tracked file, one line).
2. `git commit -m "chore(desktop): x.y.z"`, push `HEAD:dev`.
3. `git tag -a vX.Y.Z -m "AxCode X.Y.Z" <commit>; git push origin vX.Y.Z`.
4. `SHA256SUMS` = `hash  name` lines for installer, blockmap, `latest.yml` (ASCII, ~275 bytes).
5. Upload with proxy env cleared:
   `gh release create vX.Y.Z --title "AxCode X.Y.Z" --notes-file <file> axcode-desktop-win-x64.exe axcode-desktop-win-x64.exe.blockmap latest.yml SHA256SUMS`
6. Verify live, not from the release page:
   `releases/latest/download/latest.yml` returns the new version, and a HEAD on the installer
   returns 200 with the matching `Content-Length`.
7. Release notes: `## Added` / `## Fixed` / `## Bundled` / `## Install`. Only claim what shipped in
   **that** shell — the Rune app is not in the Electron installer.

Latest shipped: **1.0.14** (installer 310,943,717 B, sha256 `9760447e…3a1d0`). `1.0.13` also exists.

---

## 6. The Rune port

Objective: reach parity with `packages/app` surface by surface. The order, the per-surface loop and
the hard rules live in:

- `opencode-app/rune/port/GOAL.md` — the 3.8k `/goal` line (4k ceiling).
- `opencode-app/rune/port/PROMPT.md` — the full standing order behind it.
- `opencode-app/rune/docs/parity.md` — the single ledger. No second ledger.
- `opencode-app/rune/port/briefs/<surface>.md` — one brief per surface, written **before** code.
- `opencode-app/rune/port/oracle/<surface>/` — copied Electron source relied on, for drift checks.
- `opencode-app/rune/port/notes/` — decisions that the code cannot show.

Hard rules beyond rule zero:

- 800-line ceiling in `apps/desktop/src`, `features/`, hand-written `crates/`; 1500 repo-wide ratchet.
- Features never depend on features. Shared specs live in `crates/`. One `anomalyco/rune` rev pin.
- Core and feature crates are `#![forbid(unsafe_code)]`.
- State machines: one `enum State`, one `transition`, effects returned not performed.
- A settings page always lands as: variant in `features/settings/src/pages/mod.rs`, rail entry in
  `features/settings/src/shell.rs`, search rows in `features/settings/src/search/mod.rs`, host
  methods on `SettingsHost`, English keys in `crates/opencode-i18n/locales/official/en.json`
  (verbatim from `packages/app/src/runtime/i18n/en.ts`), Rune-only keys in `locales/rune/en.json`.
- Never run `crates/opencode-i18n/sync.ts` against this fork — it rewrites all 62 locales with
  AxCode branding. Edit `official/en.json` and `rune/en.json` by hand.

Guardrails before every push:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File D:\apps\Jewish-Code\opencode-app\rune\scripts\guardrails.ps1
```

---

## 7. Electron / core conventions

- Default branch `dev`. Base work on `origin/dev`.
- `bun run check` at the repo root is the canonical lint+typecheck. For GUI packages also run
  `bun run lint:changed`. Per-package typecheck: `bun run typecheck:tsc` (never bare `tsc`).
- After changing Protocol or the Server `HttpApi`: `bun run generate` from `packages/client`.
  Never edit generated client files.
- No changesets. Runtime deps flow Schema → Core/Protocol → Server; Client may depend on
  Schema/Protocol, never Core/Server.
- Experimental endpoints live at `/api/experimental/<group>/…`, identifiers `experimental.<group>.<method>`.
- Style: early returns, no `else`, `const` over `let`, no aliased/star imports, prefer Bun APIs,
  validate unknown values once at the boundary, comments only for non-obvious constraints.
- Log in to live services with Basic auth `opencode:<password>` from
  `%USERPROFILE%\.local\state\opencode\service.json` (`{id, version, url, pid, password}`).
  The Electron app's user is `opencode`; the server rejects `axcode:` and Bearer tokens.

---

## 8. Data, storage, service

| What | Where |
| --- | --- |
| Sessions DB (dev CLI, "opencode") | `%USERPROFILE%\.local\share\opencode\opencode.db` (+ `-wal`, `-shm`) |
| Sessions DB (AxCode desktop) | `%USERPROFILE%\.local\share\axcode\axcode.db` |
| Shell output captured by the agent | `.local\share\<app>\shell\<hash>\*.out` |
| Git snapshots for undo | `.local\share\<app>\snapshot\<hash>\…` |
| Config | `%USERPROFILE%\.config\opencode\` |
| Live service descriptor | `%USERPROFILE%\.local\state\opencode\service.json` |
| Rune's own install | `%APPDATA%\rune-opencode\cli\<version>-x64\opencode-cli.exe` |
| Electron install | `%LOCALAPPDATA%\Programs\ai.axcode.desktop\AxCode.exe` |

Rune **adopts** the same `service.json` and the same `opencode.db`. It must never overwrite user
data. Two shells running at once fight over the service slot — the second one starts or takes over
the sidecar for its own bundled CLI version.

Schema facts learned the hard way (SQLite):

- `session_v2` is the session table (`id`, `project_id`, `slug`, `directory`, `title`, `version`,
  `time_created`, `time_updated`, `parent_id`, `fork_session_id`, `cost`, token counters…).
- `session_message` has `UNIQUE(session_id, seq)` alongside its `id` primary key.
- `session_part` primary key is `(message_id, ordinal)` — there is no `id` column.
- `project_directory` can be empty even with 28 projects; the paths live in `session_v2.directory`.

---

## 9. Merging two databases (done before, twice)

Purpose: bring sessions created in the old `opencode.db` into `axcode.db` without touching what is
already there. Working pattern:

- Close both apps first, then copy the destination to `axcode.db.backup-<ts>`.
- `ATTACH` the source read-only and `insert or ignore` per table in order:
  `project`, `worktree`, `session_v2`, `session_message`, `session_part`, `session_inbox`,
  `blob`, `blob_v2`, `blob_ref`. Intersect column lists by name — the two schemas drift.
- Only `session_v2` rows that are newer in the source get `insert or replace`.
- Duplicate copies get a `_oc` id suffix, `-oc` slug suffix, and ` [OC]` on the title, with message
  and part ids rewritten. Never UPDATE `session_id` afterwards — that violates
  `UNIQUE(session_id, seq)`. Set ids during the INSERT.
- On any exception nothing is committed; the DB is unchanged and the backup is redundant.
- `shell/` and `snapshot/` can be copied with `robocopy /E /XC /XN /XO` if old undo matters.

---

## 10. Known traps, collected

- `--baseline` + package name: the Electron packer wants `cli-windows-x64-baseline`; Rune wants
  `cli-windows-x64`.
- Preview versions (`0.0.0-main-…`) disable the desktop updater and the update feed.
- `pack` deletes `dist/desktop`; keep the prepackaged app elsewhere.
- `RUSTUP_TOOLCHAIN` unset → `terminal` build script fails with
  `unsupported target x86_64-pc-windows-gnu for libghostty-vt`.
- `gh` uploads >100 MB fail through the WARP proxy — clear proxy env vars.
- Non-ASCII console output can look mangled on Windows while the bytes are correct.
- `Get-ChildItem dist -Filter '*.yml'` finds `builder-debug.yml` too; read `latest.yml` explicitly.

---

## 11. Open incident (as of this handover)

After merging the old `opencode.db` sessions into `axcode.db`, the AxCode desktop app no longer
starts. It fails before the window loads:

```
Desktop IPC handler failed
Caused by: { "name": "UnknownError", "message": "An error occurred in Effect.tryPromise",
  "cause": { "name": "Error", "message": "Background service failed to start" } }
```

That is the bundled CLI exiting at boot, not a renderer fault. Suspects, in order:

1. A merged row the current build's schema/migration cannot read (session `version` strings from an
   older CLI, a `session_v2` row whose `directory` no longer exists, a partially-rewritten `[OC]`
   session with parts referencing a missing message).
2. A `_oc` session carrying a `parent_id`/`fork_session_id` that points at something invalid.
3. A stale `service.json`/`-wal` left from the earlier crashed run.

Fast recovery, in this order:

```powershell
# 1. restore the pre-merge state and confirm the app starts again
Get-ChildItem $env:USERPROFILE\.local\share\axcode\axcode.db.backup-oc-* |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
# close the app, then:
#   Rename-Item axcode.db axcode.db.broken ; Remove-Item axcode.db-wal,axcode.db-shm
#   Copy-Item <newest backup> axcode.db

# 2. if it starts, the merge is the cause. Re-merge, then delete the [OC] rows first and retest:
#   delete from session_part  where message_id like '%_oc';
#   delete from session_message where session_id like '%_oc';
#   delete from session_v2 where id like '%_oc';
```

Also worth reading the CLI's own log: `%USERPROFILE%\.local\share\opencode\log\` — the service
writes the real failure there before the IPC layer reports "failed to start".

---

## 12. Where the truth lives

Read these before acting, in this order:

1. `AGENTS.md` (repo root) — voice, behaviour, no-flag policy.
2. `opencode-app/AGENTS.md` — engine/Electron conventions, lint and typecheck rules.
3. `opencode-app/rune/AGENTS.md` — Rune architecture, guardrails, state-machine law.
4. `opencode-app/rune/docs/parity.md` — what exists where.
5. `opencode-app/rune/port/PROMPT.md` — the standing order for the port.
6. `opencode-app/rune/port/notes/guardrails.md` — the guardrail debt and how it was paid.

State of the port: every surface in the ledger is marked **ported**; the remaining work is whatever
the ledger does not list yet and whatever the owner asks for next. Nothing is "done" until it was
opened in the running app.
