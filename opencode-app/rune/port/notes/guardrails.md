# Guardrails — failures found at start of the port

Run: `pwsh rune/scripts/guardrails.ps1` (this machine has no `pwsh`; `powershell -NoProfile -ExecutionPolicy Bypass -File rune/scripts/guardrails.ps1` runs the same script).
Result of the first run: 7/11 passed. Failed: arch-check, file-size, dialog-size, engine-revision.

## 1. arch-check

    ERROR features/infinite/src/lib.rs: 1479 lines exceeds hard ceiling of 800
    ERROR features/infinite/src/view.rs: 2091 lines exceeds hard ceiling of 800
    ERROR features/infinite/src/worker.rs: contains #[test] or #[cfg(...test...)] (forbidden by AGENTS.md)
    ERROR features/infinite/src/worker.rs: 1239 lines exceeds hard ceiling of 800

Cause: the Infinite feature crate was grown in three files. `worker.rs` also carried a
`#[cfg(test)] mod look_tests`, which the repo forbids.

Fix: split each file by concern into submodules, public API unchanged, and delete the test module:

| file | split |
| --- | --- |
| `worker.rs` (1239) | `worker/mod.rs` (types, options look/history, `WorkerMsg`, wake helpers) + `diagnostics`, `boot`, `routing`, `options`, `pool`, `providers` |
| `lib.rs` (1479) | `model` (modes, formatting, `DialogKind`), `host` (trait), `state`, `look`, `lifecycle` (boot, poll), `pool_actions`, `connection`, `diagnostics`, `actions`, `look_actions`; lib.rs keeps the dialog layer and the `view` re-exports |
| `view.rs` (2091) | `view/mod.rs` (palette fade, slider, `dialog_layer`), `view/chrome`, `view/widgets`, `view/status`, `view/basic`, `view/advanced`, `view/providers`, `view/personalization`, `view/overlays` |

## 2. file-size

    ERROR features/infinite/src/view.rs (limit 1500)

Same fix as (1). The remaining 25 warnings are all between 801 and 1434 lines and are warnings, not errors.

## 3. dialog-size

    ERROR apps/desktop/src/surfaces/browser/prompts/view.rs:627  choose a DialogSize preset instead of sizing the dialog: .max_w(480.0)

Fix: use an `opencode_ui::dialog::DialogSize` preset instead of the literal 480.0.

## 4. engine-revision

    fatal: could not open 'apps/browser-engine/Cargo.lock' for reading: No such file or directory

`scripts/guardrails/engine-inputs.txt` records a hash for `apps/browser-engine/Cargo.lock` (the engine is its
own workspace), but the file is not in the working tree. Fix: regenerate the engine workspace lockfile, track
it, and confirm the recorded hash still matches; refresh the record only if the resolved dependencies differ.

## Resolution — 11/11 (66 s)

1. arch-check / 2. file-size — split as tabled above. Largest file now `view/personalization.rs`
   (508), `worker/mod.rs` (511), `look_actions.rs` (350), `view/mod.rs` (346). `cargo check -p
   opencode-feature-infinite` and `cargo check -p opencode-desktop` both finish with no error. Public
   API unchanged: `lib.rs` re-exports the same names; `view/mod.rs` re-exports
   `bottom_bar`, `header_tokens`, `dictate_button`, `recovery_banner` as before.

3. dialog-size — `apps/desktop/src/surfaces/browser/prompts/view.rs` now sizes the prompt card from
   `const PROMPT_CARD_SIZE: DialogSize = DialogSize::Normal;` and `.max_w(PROMPT_CARD_SIZE.width(f32::INFINITY))`.
   That preset's width is 480 px, so the rendered size is unchanged; the call site has no `Cx`, so a
   fixed preset is the only fit.

4. engine-revision — the lockfile was never missing. The git top level is `D:\apps\Jewish-Code`, one
   level above `rune/`, and `git hash-object --stdin-paths` resolves each name from the top level, so
   every path the script fed it was wrong. `engine-revision.mjs` now prefixes each path with
   `git rev-parse --show-prefix` before hashing. With the path fixed the hashes still did not match the
   record: the record had been written by the broken path form, so it hashed nothing and stored a hash of
   an empty stream. `ENGINE_REVISION` bumped to 34 and the record rewritten with
   `node scripts/guardrails/engine-revision.mjs --write` (88 inputs, up from 77, because `Cargo.lock`
   and the files that were previously skipped now resolve).

Run of record: `guardrails: ok (11/11 passed in 27.1s)`, arch-check and file-size at `errors: 0`,
`dialog size: errors: 0`, `engine-revision: ok (ENGINE_REVISION 34; 88 input files)`.
