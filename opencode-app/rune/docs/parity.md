# Parity with the Electron app

The web UI (`opencode-app/packages/app`) is the reference. This file is the ledger of every
surface it has and what Rune has instead. A feature is not done until both trees have it and the
row for it says so.

## Rule

- A change that adds or alters a user-visible surface lands in **both** trees in the same piece of
  work, or the ledger gets a row that says which one is behind and why.
- A row moves to **ported** only after the Rune build was run and the surface was used: this repo
  has no tests, so the build and the click are the verification.
- New fork-only work (WARP, ambience, branding, links) is named here when it is added, in the same
  change that adds it.

## Engine (shared, not ported)

These live in the CLI that both shells bundle, so one implementation serves both.

| Surface | Source | State |
| --- | --- | --- |
| Model traffic IP rotation, donor leases, warm bench | `packages/core/src/warp/` | shared |
| Subagent run model, stopping, resume prompt | `packages/app/src/session/requests/` | shared (behaviour), UI separate |
| Settings search ranking | `packages/app/src/settings/search-*.ts` | Rune has its own typed search |

## Web UI surfaces

| Surface | Electron source | Rune source | State |
| --- | --- | --- | --- |
| Animated backgrounds (modes, presets, live preview) | `settings/background/background.tsx`, `shell/background-animation.ts` | `features/settings/src/pages/background.rs` (kind, live preview, mode picker, six presets, five stops, cycle, flow dials, seed, pause, resolution, quality, frame cap) on `crates/ambience/src/wall/{mod,shaders}.rs`; wall mounted by `features/wall/` and `apps/desktop/src/surfaces/wall.rs` | **ported** |
| Ambience: weather band, particles, tactile effects | `ambience/` (`particles.tsx`, `effects.tsx`, `weather.ts`) | `features/ambience/` on `crates/ambience/src/weather.rs`; mounted by `apps/desktop/src/surfaces/ambience.rs` | **ported** |
| Ambience: scene layers, props, HUD | `ambience/scene/` (`layers.ts`, `scene.tsx`) | `crates/ambience/src/scene.rs` (the document, its mutators, snap, export and import) with the editor in `features/settings/src/pages/ambience.rs`; painted by `features/ambience/src/scene.rs` from `apps/desktop/src/surfaces/scene.rs` | **ported** |
| Pets renderer (roster, sprites, machine) | `ambience/pets/` (`pets.tsx`, `machine.ts`, `roster.ts`) | `features/pets/` (the slot, the 60 Hz frame, the drawing of one companion, the bubbles) on `crates/ambience/src/pets.rs` + `roster.rs`; mounted by `apps/desktop/src/surfaces/pets.rs` on the composer's top edge | **ported** |
| Ambience settings page | `settings/ambience/ambience.tsx` | `features/settings/src/pages/ambience.rs` (general switches, presets, particle modes and dials, effects and resets, scene editor with presets, layers, props, snap and HUD chips, export/import) on `crates/ambience` | **ported** |
| Pets settings page | `settings/pets/pets.tsx` | `features/settings/src/pages/pets.rs` (speed dial, six general rows, the roster of ten cards with three swatches each, Reset) on `crates/ambience`'s roster and store | **ported** |
| Automation page (heartbeat, chat bots, LAN panel) | `settings/automation/automation.tsx` + `settings/general/{heartbeat,remote,panel}.tsx` | `features/settings/src/pages/automation.rs` (heartbeat switch and targets, a running line per chat bot with token, allow list, save and remove, the LAN panel with enabled, read-only, address and open, PIN set and rotate) on `SettingsRequest::{Load,Toggle}Heartbeat`, `{Load,Toggle}Remote`, `SaveRemoteBot`, `RemoveRemoteBot`, `{Load,Toggle}Panel`, `RotatePanelPin` | **ported** |
| Auto JB | `settings/autojb/auto-jb.tsx` | `features/settings/src/pages/auto_jb.rs` (switch, scope, extensions, discovery, per-model entries, presets) + `jobs.rs`'s `LoadAutoJb`/`PatchAutoJb` | **ported** |
| IP rotation slot bench, handshake reasons | `settings/warp/warp.tsx` | `features/settings/src/pages/warp.rs` (pool status, per-slot and all-slot rotate, events, failure row) + `jobs.rs`'s `LoadWarpPool`/`RotateWarpPool`; connection-option cards stay in `features/infinite/src/pool.rs` | **ported** |
| Codex login: paste the Codex CLI's `~/.codex/auth.json` | `providers/connect/dialog.tsx` (paste view) + `packages/core/src/plugin/provider/openai.ts` (`codex-auth-json`) | `features/connect/src/steps/auth.rs` (the Codex variant of the code step) over `features/connect/src/dialog.rs`, with the credential calls in `crates/opencode-kit/src/integration.rs` | **ported** |
| Plan mode: Build/Plan/Auto switch, approval gate, step editing | `session/composer/plan-gate.tsx`, `session/plan-mode.ts`, `packages/schema/src/plan.ts` | `session/plan.rs` (`axcode.mode`/`axcode.plan` decode, `mode_transition`/`approve_transition`/`changes_transition`/`edit_transition`), `shell/view/plan_gate.rs` (card, status marks, add/rename/note/move/remove, Request changes, Approve), `crates/opencode-ui/src/mode_switch.rs`; default mode persisted at `general.defaultMode` | **ported** |
| Subagent sidebar pane | `session/screen.tsx`, `settings/general/general.tsx` (`subagentSidebar`) | `apps/desktop/src/shell/view/subagents_pane.rs` (live rows, progress, steer/cancel), `features/subagents`, Settings > General choice row (`subagent_sidebar`) | **ported** |
| Context limit menu and override | `providers/models/tooltip.tsx`, `settings/model.tsx` | `plugins/context/indicator.js` (right-click indicator menu) with `plugin_host/services/context_limit.rs` (persisted limit override over plugin-spec) | **ported** |
| Compaction divider (Compacting / Compacted) | `packages/session-ui/src/components/session-compaction.css`, `session/timeline/message-timeline.tsx` | `crates/session-view/src/compaction.rs`, `timeline/dividers.rs` | **ported** |
| Subagent Continue on a stopped card | `session-ui/tools/tool-renderer.tsx` | `activity/event_row.rs` (Continue on a stopped/failed subagent row), `timeline/subagents.rs` | **ported** |
| Continue stopped agents (bulk) | `session/commands/use-session-commands.tsx` | `features/subagents` (`continue_stopped`) + `continueAgents` command | **ported** |
| Discord / support links | `shell/commands/desktop-menu.ts` | `shell/menus/app_menu.rs`, `menubar.rs` | **ported** |
| Settings search | `settings/search-*.ts` | `features/settings/src/search` | **ported** (own implementation) |
| Slash command source badge and argument hint | `composer/editor/editor.tsx` (badge after the label, hint on the active row), `composer/model.ts` | `features/composer-input/src/slash.rs` (`Command`/`Item` read `source`, `plugin`, `argumentHint`; the row trail shows the plugin, else the source), compiled with `cargo check -p opencode-feature-composer-input` | **behind** — the Rust side compiles, but the Rune app has not been run since `command.list` gained the fields, so the row still says what the ledger rule requires |
| `/plugin` opens the marketplace | `composer/commands.tsx` (`plugin.marketplace` opens Settings → Extensions) | none — Rune has no marketplace page | **behind** — Electron only; the engine side (install, list, `command.updated`) is shared, so a Rune marketplace page would light up without engine work |
| Timeline, composer, tabs, sidebar, inbox, browser, office, terminal | `session/`, `shell/`, `workspaces/` | `session/`, `shell/`, `surfaces/`, `crates/session-view` | **ported** |
| Settings pages: general, appearance, models, notifications, extensions, project(s), about, experimental | `settings/*` | `features/settings/src/*` and `dialogs/settings/pages` | **ported** |

## Order of work

1. ~~Subagent Continue and Continue stopped agents~~ — done (`2ba650a0`).
2. ~~IP rotation slot bench~~ — done (`pages/warp.rs`; the Infinite window keeps the store-owning
   connection options, see `port/briefs/warp.md`).
3. ~~Auto JB settings page~~ — built (`pages/auto_jb.rs`); the Infinite window's own AGENTS.md
   dialog is gone, so the page is the only surface. Needs a run.
4. ~~Ambience settings page~~ — done (`pages/ambience.rs`, reads and writes `crates/ambience` directly,
   no jobs). The renderer — particles, effects, weather, scene drawing — is next.
5. Pets and their settings page.
6. Animated backgrounds — needs a decision first: native GPU pass in Rune's renderer, or the
   Chromium surface. The web app draws these with CSS/DOM and one PNG, so a native port is new
   drawing code, not a translation.

## Renderer note

Rune draws with its own GPU scene; the web app draws with DOM and CSS. Anything that animates in
the web app is new drawing code here. That is the cost of the parity rule for ambience, pets and
backgrounds, and it is why those rows are last rather than first.
