# Feature research — Claude Code, OpenClaw, us

Three documents and eight raw reports. Built on 2026-12-13 from two reference products and an
honest inventory of our own tree.

| File | What it is |
| --- | --- |
| `CATALOG.md` | Every capability found in both reference products, 700 rows, each graded **have** / **partial** / **missing** against our tree, with a source pointer and a landing spot. Reference, not a plan. |
| `PRIORITY.md` | The same material ranked by what a user gains: ten that matter, four tiers, a reject pile, and the sequencing that says what must land before what. |
| `SLASH-COMMANDS.md` | One subsystem in full: slash commands, custom command files, plugin commands and the marketplace install flow, with a file-by-file plan and 20 acceptance checks. |

## Where the verdicts come from

`raw/08-ours-current-surface.md` is the only authority on our side. Every `Ours today` grade is
read from it, never assumed. The other seven reports are the reference products.

| Raw | Coverage |
| --- | --- |
| `01` | Claude Code slash commands, custom commands, skills, plugins, marketplaces |
| `02` | Claude Code tools, permission pipeline, hooks, MCP, memory, subagents |
| `03` | Claude Code terminal UI, prompt input, transcript, 78 settings keys, keybindings |
| `04` | OpenClaw product model, front-ends, run modes, CLI, pairing, marketplace |
| `05` | OpenClaw skills, extension manifests, install and trust, agents, commands |
| `06` | OpenClaw packages, apps, runtime, provider layer, gateway, SQLite, tools |
| `07` | OpenClaw permissions and sandbox, auth, deploy, resilience, diagnostics, secrets |
| `08` | Ours: CLI commands, screens, settings keys, plugin/skill/MCP paths, and what we lack |

Sources on disk: `features/claude-code-main` and `features/openclaw-main`. Both are git-ignored
local dumps — the reports quote `path:line` so they survive the folders going away.

## Reading order

`PRIORITY.md` → the ten that matter. `SLASH-COMMANDS.md` if you are building the composer work.
`CATALOG.md` when you need to know whether we already ship something.
