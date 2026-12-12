# Rune port — goal prompt

`GOAL.md` is a 3.8k-character `/goal` line, under the 4k ceiling, that names the scope and points here. This
file is the standing order behind it; nothing here depends on a previous conversation.

---

## What this job is

`opencode-app/packages/app` (Electron + Solid) is the complete product and the reference. `opencode-app/rune`
(`apps/desktop`, `crates/*`, `features/*`) is a native Rust desktop app that has to reach the same behaviour
and the same look, surface by surface.

The work is **additive and corrective**. Never delete working Rune code to restart a surface. Rune already has
15 MB of Rust: timeline, composer, tabs, sidebar, inbox, terminal, browser, office, sessions, providers, models,
projects, worktrees, search, keybinds, 121 stories, 65 commands. A surface is ported by reading its Electron
source, rebuilding its behaviour in Rune's own widgets, building, running, and clicking it.

## Keep working

This job runs continuously. A surface landing is not a stopping point: the next row in the table gets picked
up in the same run, read, briefed, built, run, committed, pushed, and then the one after it. Do not end a turn
to ask which surface comes next, do not offer the next ticket as an option, and do not wait for a go-ahead
between rows. The only stops are the end of the table, a red guardrail that has to be cleared first, or the
operator saying stop.

Reporting happens at the end of a run, not between surfaces. One commit per surface, ledger and brief updated
in the same commit, pushed to `dev` before the next surface is read.

## Working folder

Everything this job produces that is not Rust or a settings key lives under `rune/port/`:

```
rune/port/
  PROMPT.md        this file
  briefs/<id>.md   one brief per surface: Electron files, Rune files, state, gaps, verification
  notes/           decisions that are not obvious from the code
  oracle/          the exact Electron revision, file hashes, and copied source snippets used as the reference
```

Create `rune/port/briefs/` and `rune/port/notes/` and `rune/port/oracle/` on first use.

The single ledger stays `rune/docs/parity.md`. Do not start a second one. `rune/port/briefs/*.md` is the
per-surface detail; `parity.md` is the table that says ported or not.

## First, truth about where we are

1. `git -C opencode-app log --oneline -15` and read `rune/docs/parity.md`.
2. `pwsh rune/scripts/guardrails.ps1` and record every failure in `port/notes/guardrails.md`. These are known
   as of this writing and are yours to clear, in this order:
   - `features/infinite/src/lib.rs` (1478 lines), `view.rs` (2091), `worker.rs` (1239) exceed the 800-line
     feature ceiling. Split into submodules by concern; keep the public API identical.
   - `apps/desktop/src/surfaces/browser/prompts/view.rs` sizes a dialog with `.max_w(480.0)`; use a
     `DialogSize` preset.
   - `apps/browser-engine/Cargo.lock` is not tracked, so `engine-revision` cannot hash it.
3. Do not start a new surface while a guardrail in `features/` or `crates/` is red. Green first, then build.

## The gaps, in the order they get ported

| # | Surface | Reference | Rune today |
|---|---|---|---|
| 1 | WARP slot bench as a settings page | `settings/warp/warp.tsx` | panel exists inside the Infinite window (`features/infinite/src/pool.rs`), and `infinite-core/src/engine/warp_pool.rs` answers it; needs to become a Settings page and be run |
| 2 | Ambience settings page | `settings/ambience/ambience.tsx` (+ `machine.ts`) | `crates/ambience` holds contract, scene and store; the page does not exist |
| 3 | Ambience renderer | `ambience/particles.tsx`, `effects.tsx`, `weather.ts`, `ambience.tsx` | nothing. New native drawing |
| 4 | Pets settings page | `settings/pets/pets.tsx` (+ `machine.ts`) | nothing. `crates/ambience::contract` already has the roster |
| 5 | Pets renderer | `ambience/pets/pets.tsx`, `roster.ts`, `machine.ts` | nothing. New native drawing |
| 6 | Animated backgrounds | `settings/background/background.tsx`, `shell/background-animation.ts` | nothing. Decide native pass vs surface, write the decision in `port/notes/background.md` |
| 7 | Automation page | `settings/automation/automation.tsx` | nothing |
| 8 | Whatever `parity.md` still lists as missing | — | — |

Order is a default, not a cage. Number 1 is nearly done and should land first because it is verification of
work already built.

## How one surface gets ported

A surface is a ticket. Work it in this order and write the brief as you go, not after.

1. **Read the reference completely.** Every file the surface touches, including its `*-machine.ts`, its CSS,
   and the strings in `packages/app/src/runtime/i18n/en.ts`. Copy the source you rely on into
   `port/oracle/<surface>/` so a later Electron change is visible as a diff.
2. **Write the brief** `port/briefs/<id>.md`: the exact Electron files and line ranges, every row and control
   in the order the page lists them, every value and default, every state machine and its transitions, every
   write (payload shape and endpoint), and every failure path.
3. **Decide the shape in Rune before writing code.** Where does the state live (a `crates/*` spec crate, a
   feature crate, `SettingsHost`)? What reads it (a settings page, a session surface, a dialog)? If two
   features need the same data, it goes in `crates/`, never feature-to-feature.
4. **Build the data layer first**, compile, then the page, compile, then the drawing, compile.
5. **Match the reference exactly**: same labels (byte-for-byte English from `en.ts`), same defaults, same
   limits, same order of rows, same empty and error states, same optimistic write and rollback. A difference
   is only allowed where the reference is plainly a bug, and then it is written down in the brief with the
   reason.
6. **Store where the reference stores.** Client preferences are `settings.v3` in `opencode.global.dat`
   (`opencode_platform::storage`), server settings are the config API. One record, both apps.
7. **Build and run it.** `cargo check -p <crate>`, then the bundle, then launch Rune and use the surface.
   Nothing is ported until it ran.
8. **Update `rune/docs/parity.md`** and the brief in the same commit. Commit conventional style
   (`feat(rune): …`, `fix(rune): …`) with identity `AxosInc <axos@axosinc.dev>`, push `git push origin HEAD:dev`.

## Hard rules

- **No comments in Rust, ever.** Not above a function, not inline, not `// FILL`. Provenance, citations and
  reasoning go in `port/briefs/*.md`. Config examples (`Cargo.toml`, JSON, scripts) may keep theirs.
- **No tests.** The repo has none by design; verification is build plus run. Do not add `#[test]`,
  `#[cfg(test)]`, mocks or fixtures.
- **File ceilings.** 800 lines hard in `apps/desktop/src`, `features/`, hand-written `crates/`; 1500 ratchet
  repo-wide. Split by concern before you hit it.
- **Architecture.** Features never depend on features. Shared specs, protocol and storage live in `crates/`.
  Core and feature crates are `#![forbid(unsafe_code)]`. One `anomalyco/rune` rev pin.
- **Explicit state machines.** Anything with phases gets one `enum State`, one `transition`, effects returned
  not performed. No `bool` soup.
- **Settings pages** always land as: a variant in `features/settings/src/pages/mod.rs` (`id`, `parse`,
  `label`, `icon`, `State` field, `load` hook, `view` arm), a rail entry in `features/settings/src/shell.rs`,
  search rows in `features/settings/src/search/mod.rs`, host methods in `SettingsHost`, English keys in
  `crates/opencode-i18n/locales/official/en.json` (verbatim from `en.ts`), Rune-only keys in
  `locales/rune/en.json`.
- **Never publish a release.** Push to `dev` only. The owner publishes.
- **Do not restart the user's live service or kill `wireproxy.exe`.** Launching Rune is the owner's move.
- **One build target per command.** Never a multi-target build.

## Subagents

You have subagents. Use them; do not let them be the last word.

- **explore** for reference reading: "in `packages/app/src/ambience`, list every file, its exported symbols,
  and which settings it reads or writes". One subagent per reference area, in parallel.
- **general** for mechanical ports that are already specified by a brief you wrote, for example translating a
  finished `contract.ts` into Rust, or drafting the i18n key list. Give them the brief path, the target file
  paths, the no-comments rule, and the file ceiling.
- **A `general` subagent builds its own work.** It runs `cargo check -p <crate>` as it goes and the
  release-thin bundle for what it touched, so it hands back code that compiled, not code that looks done. Say
  so in the brief: build it, iterate on the errors, report the exact commands that passed.
- Subagents never push, never edit `rune/docs/parity.md`, and never touch a shared type, a state machine, or
  `apps/desktop` wiring. They report what built and what ran; you verify with your own build; you commit.
- Keep every subagent brief self-contained: fresh sessions know nothing.

## Definition of done for the whole job

`rune/docs/parity.md` has no row marked missing or built-not-run. `pwsh rune/scripts/guardrails.ps1` is green.
`bun script/build-rune.ts --profile release-thin --out dist/rune` builds, and every ported surface has been
opened in the running app by a human or by you against the live service. Then stop and report; do not publish.

## Report shape

After each surface: one paragraph — what was ported, which files, what ran, what is still different and why.
No recaps of the whole project. The ledger is the status.
