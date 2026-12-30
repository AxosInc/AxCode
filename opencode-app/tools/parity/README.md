# AxCode parity harness

Captures the Electron app and the Rune shell on isolated storage, then produces pixel-diff reports against the committed Electron goldens. Nothing here touches the installed app, the user's profile, or real session data.

## Layout

- `electron.mjs` launches unpackaged Electron (`packages/desktop`) on a throwaway dev-profile root and connects over CDP with `chromium.connectOverCDP(..., { noDefaults: true })`.
- `fixtures.mjs` waits for the isolated sidecar service, authenticates with its temp password, and seeds deterministic sessions (plan card, compaction history, child subagent sessions) through `POST /api/experimental/session/import`.
- `capture.mjs` exports `captureElectron({ outDir, screens })`. It disables ambience pets in the temp profile first so screenshots are stable, then walks the key screens and writes PNGs plus `manifest.json`.
- `rune.mjs` wraps the Rune desktop binary: temp `HOME`/`APPDATA`/`LOCALAPPDATA`/`XDG_*` roots, then `--fixture`, `--scene` or `--playground`, `--snap`, `--tree`, `--script`.
- `png.mjs` / `diff.mjs` decode PNGs with `node:zlib`, diff them per channel, and write highlight PNGs (grey = equal, magenta = difference).
- `runner.mjs` is the one entry point: captures both sides, diffs each side against the goldens, writes `report.json` and `report.md`.
- `goldens/electron-v1/` is the committed Electron visual baseline.

## Commands

Run from `opencode-app`:

```sh
bun run tools/parity/runner.mjs --target both
bun run tools/parity/runner.mjs --target electron --screens new-session,plan-card
bun run tools/parity/runner.mjs --target rune --screens session,compaction-divider
bun run tools/parity/runner.mjs --update-goldens
bun run tools/parity/runner.mjs --target both --strict
```

`bun run parity` is the same as `bun run tools/parity/runner.mjs`.

Flags:

- `--target both|electron|rune` (default `both`)
- `--screens all|name,name` (default all eight screens)
- `--out DIR` (default `tools/parity/reports/<timestamp>`)
- `--threshold N` per-channel delta ignored by the diff (default 8)
- `--update-goldens` recaptures the committed Electron baseline
- `--strict` exits non-zero on Electron drift or any pending/failed Rune screen

Environment:

- `AXCODE_PARITY_PORT` CDP port for Electron (default 9222)
- `AXCODE_PARITY_TMP` parent for temp roots (default OS temp)
- `AXCODE_PARITY_KEEP=1` keeps the Electron temp root
- `AXCODE_RUNE_BIN` explicit Rune `opencode-desktop.exe`
- `CARGO_TARGET_DIR` where Rune build output lives (falls back to `C:/Temp/oc-rs-t` from `opencode-app/.cargo/config.toml`, then `rune/target`)

## Report shape

Each run writes:

- `report.json` with per-screen Electron drift and Rune comparisons (sizes, differing pixels, percent, max channel delta, bounding box, log/tree paths).
- `report.md` with two tables.
- `electron/<screen>.png` captured this run.
- `rune/<screen>.png`, `rune/<screen>.tree.json`, `rune/<screen>.log.json`.
- `diffs/electron-vs-golden-<screen>.png` and `diffs/rune-vs-electron-<screen>.png`.

## Isolated storage

Electron runs with `AXCODE_DEV_PROFILE=1` and `AXCODE_DEV_PROFILE_DIR=<temp root>`. The temp root holds sidecar state, DB, Electron userData, sessionData, documents and downloads; the legacy profile is not migrated and no app protocol/shortcut registration happens. The root is removed after capture unless kept.

Rune runs headless with `HOME`, `USERPROFILE`, `APPDATA`, `LOCALAPPDATA` and all `XDG_*` variables pointed under a fresh temp root; the root is removed after the Rune pass.

## Rune binary

Build the dev-fast Windows binary with the MSVC toolchain (the GNU toolchain lacks the pinned `libghostty-vt` target):

```powershell
cd opencode-app\rune
cargo +1.99.1-x86_64-pc-windows-msvc build --profile dev-fast -p opencode-desktop --no-default-features --features knobs
```

Output lands in `C:/Temp/oc-rs-t/dev-fast/opencode-desktop.exe` (via `opencode-app/.cargo/config.toml`).

## Screen mapping

| Screen | Electron source | Rune mapping |
| --- | --- | --- |
| new-session | clean composer | `--scene draft` |
| session | seeded transcript | `--scene session` |
| settings-general | Settings > General | `--scene settings-preferences` |
| plan-card | plan approval gate + Auto mode badge | `--scene plan-card` |
| subagent-pane | subagent right pane | `--scene subagent-pane` |
| context-limit-menu | context indicator right-click | `--scene context-limit-menu` + `scripts/context-limit-menu.json` |
| context-panel | Context side panel | `--scene context-panel` |
| compaction-divider | completed compaction divider | `--scene compaction-divider` |

Pending screens are reported as `missing-rune-screen` instead of failing the whole run.

## Known noise in Electron captures

- The home-screen dot-matrix canvas animates, so `new-session` drifts a few thousand pixels between runs.
- The mode status shimmer and fine text antialiasing can move a few hundred pixels on other screens.
- Ambience pets are disabled for deterministic captures.
