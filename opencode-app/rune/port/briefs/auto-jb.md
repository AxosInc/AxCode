# auto-jb — a model's own extra instructions

Status: ported. Ran against the live service: the page loads the profile's own models, the master switch toggles
both ways, and the scope select changes and holds.

## Reference

`packages/app/src/settings/autojb/auto-jb.tsx` — the page: the master switch, the scope (every request or once per
conversation), the extension list, the model table with one file per model, the project overrides, and the presets.

## What Rune has

`features/settings/src/pages/auto_jb.rs` — the switch, the scope select, the extensions field, discovery of the
project's jailbreak files, one row per model with its own file path and scope, and the presets section.
`crates/opencode-core/src/jobs.rs` carries `LoadAutoJb` and `PatchAutoJb`, so the page writes the same settings the
job reads on every step.

## The run

- The page opened on the profile's three models — `opencode/deepseek-v4.1-flash-free`, `opencode/flint-4b-free` and
  `opencode/big-pickle` — each showing its own `AGENTS.md` path under `D:\Downloads\` and "Every project".
- The master switch went off, then on again, and each state held on the page.
- The scope select opened with both options and moved from "Every request" to "Start of a conversation", and back.
- The extensions field holds `md`; the presets section sits under the model table with its own picker.

## Deviations from the reference, recorded

- **Discovery is the server's.** The reference reads the project directory in the renderer; Rune asks the running
  service, so the file list is whatever the server can see.
- **No live preview of the assembled text.** The reference shows the text that will be attached; Rune's page shows
  the file that will be read instead.
