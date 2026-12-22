# PRIORITY — what to build next, in order

Written from the eight raw reports in `docs/features/raw/` against the shipped tree (`opencode-app`). Every claim
about our current state was read back out of the source before it was ranked; every claim about the other two
products carries a `path:line` from the report it came from.

## How this was ranked

Five filters, in this order of weight:

1. **Daily flow.** Does it restore a capability users hit in the composer, sessions, settings, install or permissions?
   A gap nobody touches weekly is not a priority, however clean the gap is.
2. **Improve before add.** Does it make something we ship better, or start a second surface beside it? A parallel
   surface has to beat the thing it sits next to on every axis before it earns a slot.
3. **Cheap relative to the gain.** Hours and days here; a week only when it unlocks several later items.
4. **Compounds.** Does finishing it make later items smaller — a shared registry, a shared menu, a shared page
   scaffold, a shared service?
5. **Fits the architecture.** Plugin runtime (`packages/core/src/plugin/`), engine commands
   (`packages/core/src/command.ts`), the Solid renderer (`packages/app`), Rune native (`rune/`, tracked in
   `rune/docs/parity.md`) — or fights it.

**Worth it** here means: a user notices the difference inside a week, and we do not end up maintaining two ways to do
the same thing. Anything that is vendor lock-in, a second copy of something we already do well, or pure chrome is
demoted or rejected, however large the reference product's version of it is.

Sizes: **S** hours, **M** a day or two, **L** a week or more.

---

## The ten that matter

1. **Revoke a saved "always allow"** — the service and HTTP routes already exist; only a settings list is missing. (Tier 0)
2. **Skills callable as `/commands`** — a skill you cannot invoke from the composer is a skill most people never use. (Tier 0)
3. **History search in the composer** — recall today is arrow keys through a stored list, one prompt at a time. (Tier 0)
4. **Nearest match for a mistyped command** — today a typo submits, round-trips, and fails with `Command not found`. (Tier 0)
5. **Large pastes become attachments** — a stack trace should not become a 10,000-character prompt body. (Tier 0)
6. **Argument hints in the slash menu** — the menu shows a name and a sentence; it never shows what the command takes. (Tier 0)
7. **Say why you denied a permission** — the reply API already carries a message; the dock never asks for one. (Tier 0)
8. **Trust a workspace before its config runs** — opening a cloned repo currently runs its plugins and config without a gate. (Tier 0)
9. **A permission rules page** — patterns, effects and scopes, over the same records as item 1. (Tier 1)
10. **A diagnostics screen** — one page that answers "why is it broken" instead of three CLI commands. (Tier 1)

---

## Tier 0 — this week

**1. Revoke a saved "always allow"**
- **Gain** — An approval you regret is removable in two clicks instead of by editing config JSON.
- **Today** — `partial`: `permission.saved.list` / `update` / `remove` are already served
  (`packages/server/src/handlers/permission.ts:87`) over a service with conflict handling
  (`packages/core/src/permission/saved.ts:48`); Settings only exposes the auto-approve switch
  (`packages/app/src/settings/general/general.tsx:28`).
- **Work** — **S**. Renderer only: a page registered in `packages/app/src/settings/pages.ts` plus a list component
  reading `permission.saved.list` through `packages/client`. No schema, server or core change.
- **Reference** — `claude-code: src/components/permissions/PermissionRuleList.tsx:1`,
  `claude-code: src/utils/permissions/permissionSetup.ts:472` (`removeDangerousPermissions`).
- **Kind** — `improve`.

**2. Skills callable as slash commands**
- **Gain** — `/my-skill` runs a skill you already installed, instead of waiting for the model to decide it is relevant.
- **Today** — `partial`: skills load into their own registry (`packages/core/src/config/plugin/skill.ts`) and are
  filtered only by policy (`packages/core/src/skill.ts:87`); the command service lists only what was registered as a
  command (`packages/core/src/command.ts:44`), so no skill name is reachable from the composer.
- **Work** — **M**. Bridge them where the skill plugin loads: register each available skill as a command whose execute
  sends the body as the prompt (the shape `packages/core/src/plugin/command.ts` already uses for `init`/`review`),
  gate on policy the way `Skill.available` already does, and let the existing suggestion menu render it.
- **Reference** — `claude-code: src/skills/loadSkillsDir.ts:216` (`user-invocable` defaults true, which makes a skill a
  command), `openclaw: src/skills/discovery/chat-commands.ts:122`.
- **Kind** — `improve`.

**3. History search in the composer**
- **Gain** — Find the prompt you sent last week by typing three characters, instead of pressing Up forty times.
- **Today** — `partial`: `packages/app/src/composer/history/store.ts:15` exposes `entries`, `add`, `remove` and nothing
  that searches; recall is up/down only.
- **Work** — **S**. Renderer: a search overlay beside `packages/app/src/composer/editor/editor.tsx` over the existing
  store, with a keybind through the shell command registry so it inherits the keybind editor.
- **Reference** — `claude-code: src/components/PromptInput/HistorySearchInput.tsx:1`,
  `claude-code: src/keybindings/defaultBindings.ts` (`ctrl+r -> history:search`).
- **Kind** — `new`.

**4. Nearest match for a mistyped command**
- **Gain** — `/modle` suggests `/model` before anything is sent, instead of failing a turn later.
- **Today** — `partial`: the composer sends any non-builtin `/name` to the server as a command
  (`packages/app/src/composer/submit.ts`), which fails from `packages/core/src/command.ts:87`.
- **Work** — **S**. Renderer: fuzzy-match the typed name against `command.list` on submit; when there is a single close
  match, offer it in the suggestion popover before the send instead of sending.
- **Reference** — `claude-code: src/commands.ts:602` (a miss throws a list of every command and alias),
  `claude-code: src/utils/argumentSubstitution.ts:76`.
- **Kind** — `improve`.

**5. Large pastes become attachments**
- **Gain** — Pasting a log or a spec produces one removable chip, not a composer that lags and a turn that burns context.
- **Today** — `missing`: paste goes straight into the contenteditable
  (`packages/app/src/composer/editor/interaction.ts`); attachments exist as a separate path
  (`packages/app/src/composer/attachments/attachments.ts`) but nothing routes a big paste into one.
- **Work** — **S**. Renderer: a length threshold in the paste handler that creates an attachment and inserts a
  placeholder, reusing `packages/app/src/composer/attachments/uploads.tsx`.
- **Reference** — `claude-code: src/components/PromptInput/inputPaste.ts:4` (`TRUNCATION_THRESHOLD = 10000`).
- **Kind** — `improve`.

**6. Argument hints in the slash menu**
- **Gain** — The menu tells you `/deploy <env> [ref]` before you run it, not after it fails.
- **Today** — `missing`: `Config.Command` (`packages/schema/src/config/command.ts:8`) has a template, description,
  agent, model and subagent — no hint, no aliases; the menu row (`packages/app/src/composer/editor/interaction.ts:350`)
  shows name and description only.
- **Work** — **S**. `argumentHint` (and `aliases`) on the schema, decoded from frontmatter in
  `packages/core/src/config/plugin/command.ts`, carried by `Command.Info`, rendered on the right of the row.
- **Reference** — `claude-code: src/types/command.ts:194` (`argumentHint` in the typeahead),
  `claude-code: src/skills/loadSkillsDir.ts:246`.
- **Kind** — `improve`.

**7. Say why you denied a permission**
- **Gain** — A rejection carries a line of context, so the model changes approach instead of re-asking or working around it.
- **Today** — `partial`: the reply API already takes `message` (`packages/server/src/handlers/permission.ts`), but the
  dock's `onDecide` passes only `"once" | "always" | "reject"`
  (`packages/app/src/session/requests/session-permission-dock.tsx:16`).
- **Work** — **S**. Renderer: an optional inline field on reject, threaded through
  `packages/app/src/session/requests/permission-machine.ts` into the existing reply payload.
- **Reference** — `claude-code: src/types/hooks.ts:51` (a denial carries `decision.message`),
  `claude-code: src/types/permissions.ts:250` (every decision carries a reason for the UI).
- **Kind** — `improve`.

**8. Trust a workspace before its config runs**
- **Gain** — Opening a repository you cloned does not silently load its plugins, MCP servers and hooks until you say yes.
- **Today** — `missing`: config discovery, plugin loading and instruction files all run from whatever directory the
  session starts in; there is no per-project gate and no persisted acceptance flag
  (`packages/core/src/config/`, `packages/core/src/instruction-discovery.ts`).
- **Work** — **M**. A per-project flag beside the existing project record, a dialog in the renderer before the first
  prompt in an untrusted directory, and a check at the point plugins and hooks load.
- **Reference** — `claude-code: src/utils/hooks.ts:39` (`checkHasTrustDialogAccepted`, run before hooks),
  `claude-code: src/components/TrustDialog/utils.ts:8` (it lists what in this directory would run code).
- **Kind** — `new`.

---

## Tier 1 — next

**1. A diagnostics screen**
- **Gain** — One page that says which of server, model, auth, plugin, MCP or config is broken, and what to do about it.
- **Today** — `partial`: the pieces exist but are separate CLI verbs — `debug agents`, `debug config`, `debug paths`,
  `service status`, `auth list`, `plugin list`, `mcp list` (`packages/cli/src/commands/commands.ts`). Nothing renders
  a verdict.
- **Work** — **M**. Aggregate into one server read (`packages/server/src/handlers/debug.ts` already has the shape),
  then a settings page and a `/doctor` composer command. Reuses the health of every subsystem rather than adding one.
- **Reference** — `claude-code: src/screens/Doctor.tsx:1`, `claude-code: src/utils/doctorDiagnostic.ts:1`.
- **Kind** — `new`.

**2. Shell-command hooks from config**
- **Gain** — Format after an edit, block a command pattern, or post to a webhook — by writing five lines of config, not a plugin.
- **Today** — `partial`: there is a hook bus (`packages/core/src/plugin/hooks.ts`) and a pre-flight guardrail plugin
  (`packages/core/src/plugin/guardrail.ts`), but the only way to add behaviour at a tool boundary is to publish a
  plugin. No `hooks` config key exists beside `guardrail` in `packages/schema/src/config/`.
- **Work** — **M** for three events (before tool, after tool, turn end): a `hooks` config module, a spawner that runs
  the command with the event as JSON on stdin, and exit-code / JSON handling. **L** if the full event set is attempted.
- **Reference** — `claude-code: src/utils/hooks/hooksSettings.ts:92`,
  `claude-code: src/entrypoints/sdk/coreTypes.ts:25` (the event list), `openclaw: docs/automation/hooks.md`.
- **Kind** — `new`.

**3. A permission rules page**
- **Gain** — Write `Edit(src/**)` allow and `Bash(git push*)` ask once, in a table, instead of in config file syntax.
- **Today** — `partial`: the rule model (`packages/schema/src/permission.ts:60`), ordered evaluation
  (`packages/core/src/permission/policy.ts`) and saved approvals all exist; there is no editor anywhere in
  `packages/app/src/settings` — the only permission control is the auto-approve toggle.
- **Work** — **M**. A table page over `config.permissions` plus `permission.saved.list`, writing through config patch.
  Depends on Tier 0 item 1 for the list half.
- **Reference** — `claude-code: src/components/permissions/AddPermissionRules.tsx:1`,
  `claude-code: src/utils/permissions/PermissionUpdateSchema.ts:27` (destination per edit).
- **Kind** — `improve`.

**4. Warn on a dangerously broad allow rule**
- **Gain** — An `allow *` shaped rule gets flagged where it is written, before it quietly stops every prompt.
- **Today** — `missing`: rules are evaluated as written (`packages/core/src/permission/policy.ts`); nothing inspects a
  rule for breadth, and `--auto` / `--yolo` aliases exist with no warning surface at all
  (`packages/cli/src/commands/commands.ts`).
- **Work** — **S**. One classifier function on `Permission.Rule` in `packages/core/src/permission/`, surfaced by the
  rules page and by the CLI on `--auto`.
- **Reference** — `claude-code: src/utils/permissions/permissionSetup.ts:351` (`isOverlyBroadBashAllowRule`),
  `claude-code: src/utils/permissions/permissionSetup.ts:94` (`isDangerousBashPermission`).
- **Kind** — `improve`.

**5. An MCP servers page**
- **Gain** — See every configured server, whether it is connected, needs auth or failed, and reconnect it — without the CLI.
- **Today** — `partial`: the server exposes the full status model (`packages/server/src/handlers/mcp.ts`); the renderer
  only shows an MCP sign-in step inside the provider connect flow
  (`packages/app/src/providers/connect/mcp-dialog.tsx`). There is no list, no row, no reconnect.
- **Work** — **M**. A settings page over `mcp.list`, plus enable/disable and reconnect actions that already exist
  server-side (`packages/core/src/mcp/resilience.ts`, `packages/core/src/mcp/lifecycle.ts`).
- **Reference** — `claude-code: src/commands/mcp/mcp.tsx:63` (bare `/mcp` opens the panel; `reconnect`,
  `enable|disable` are subcommands).
- **Kind** — `improve`.

**6. Which instruction files are loaded**
- **Gain** — See the exact list of `AGENTS.md` / `CLAUDE.md` files shaping this session, and open the right one to edit it.
- **Today** — `missing`: discovery walks and loads (`packages/core/src/instruction-discovery.ts`) and the loaded files
  pass through `packages/core/src/config/plugin/instruction.ts:50`, but no route and no page expose them. Session-level
  instruction entries are a different thing (`session.instructions.entry.*`).
- **Work** — **M**. One read route over the instruction registry plus a settings page listing path, scope and size, with
  open-in-editor. Depends on Tier 0 item 8 for the trust decision that makes editing safe.
- **Reference** — `claude-code: src/utils/claudemd.ts:886` (project, rules dirs and locals, per directory),
  `claude-code: src/commands/memory/index.ts:4`.
- **Kind** — `new`.

**7. Conditional skills by path**
- **Gain** — Skill listings stop costing prompt space in sessions that cannot use them; a skill appears when you touch a file it names.
- **Today** — `partial`: skills load by source and are filtered only by policy (`packages/core/src/skill.ts:87`), so
  every session carries the whole catalogue.
- **Work** — **M**. A `paths` frontmatter field on `packages/schema/src/skill.ts`, matched against touched files at the
  tool boundary, promoted into the available set for the rest of the session.
- **Reference** — `claude-code: src/skills/loadSkillsDir.ts:997` (`activateConditionalSkillsForPaths`),
  `claude-code: src/skills/loadSkillsDir.ts:159` (the `paths` frontmatter).
- **Kind** — `improve`.

**8. Context occupancy breakdown**
- **Gain** — See what is actually filling the window — instructions, skills, tool results, history — before compaction surprises you.
- **Today** — `partial`: the usage dialog reports tokens and cost (`packages/app/src/usage/dialog.tsx`) and compaction
  has real thresholds and buffers (`packages/core/src/session/compaction.ts:51`), but nothing breaks the window down by
  category.
- **Work** — **S**. Derive the breakdown from parts the engine already counts at request build time and render it as a
  second tab in the existing dialog.
- **Reference** — `claude-code: src/utils/analyzeContext.ts:1`, `claude-code: src/commands/context/index.ts:5`.
- **Kind** — `improve`.

**9. Create and edit slash commands**
- **Gain** — Write, rename and delete a custom command from the app; today it means knowing the config key or the folder.
- **Today** — `partial`: commands load from config (`commands.<name>`) and from `{command,commands}/**/*.md` with
  `$ARGUMENTS`, `$1..$n` and shell interpolation (`packages/core/src/config/plugin/command.ts:186`) — a genuinely good
  engine with no editor in front of it.
- **Work** — **M**. A page listing commands with provenance, editing either the config entry or the markdown file, using
  the config write path. Depends on Tier 0 item 6 for the hint field it edits.
- **Reference** — `claude-code: src/skills/loadSkillsDir.ts:545` (file naming and namespacing contract),
  `openclaw: src/skills/loading/skill-root-discovery.ts:70` (folder-based authoring).
- **Kind** — `new`.

**10. Say when a skill is being shadowed**
- **Gain** — A project skill that overrides a global one of the same name says so once, instead of silently being a different skill than you think.
- **Today** — `missing`: precedence is a last-writer-wins map with no reporting; the losing definition simply disappears.
- **Work** — **S**. Collect shadowed names during load in `packages/core/src/skill.ts` and report them once per change
  through the existing event bus.
- **Reference** — `openclaw: src/skills/loading/skill-precedence.ts:12` (`reportSkillPrecedenceCollisions`, grouped and
  logged once per change, quiet when contents match).
- **Kind** — `new`.

**11. Budget the skill catalogue**
- **Gain** — A hundred installed skills degrade to short descriptions instead of crowding out the conversation.
- **Today** — `missing`: no cap and no degradation step on the model-facing skill listing.
- **Work** — **S**. A budget constant and a two-step ladder (full, then description-truncated, then fewer entries) where
  the listing is built.
- **Reference** — `openclaw: src/skills/loading/skill-prompt-limits.ts:10` (150 skills / 18,000 chars, then compact
  format, then truncation with a visible notice).
- **Kind** — `improve`.

---

## Tier 2 — worth it later

**1. A sandboxed shell profile**
- **Gain** — Bash inside a declared boundary stops prompting at all, because the boundary is the answer to the question.
- **Today** — `missing`. Isolation today is permission rules, the guardrail plugin and remote machines
  (`packages/core/src/machine/driver.ts`); there is no filesystem or network boundary for a local command
  (`packages/core/src/shell/permissions.ts` is a rule check, not a sandbox).
- **Work** — **L**. A policy type, a per-platform enforcement path, and the permission integration that lets a
  sandboxed call skip the ask. Do not start until the permission pipeline (Tier 0 #1, Tier 1 #3–4) is settled, or the
  two rule systems will disagree.
- **Reference** — `claude-code: src/entrypoints/sandboxTypes.ts:94` (`sandbox.enabled`, and `autoAllowBashIfSandboxed`
  on the same schema), `openclaw: docs/gateway/sandboxing/supported-capability-matrix.md`.
- **Kind** — `new`.

**2. Per-agent tool allow and deny**
- **Gain** — A subagent gets read-only tools because you said so in the UI, not because you remember the config key.
- **Today** — `partial`: per-agent `permissions` exists in schema (`packages/schema/src/config/agent.ts`) and the model
  picker already assigns per-agent models; there is no editor for the tool half.
- **Work** — **M**. A row block on the existing agent model page (`packages/app/src/providers/models/agent.ts`)
  reusing the Tier 1 rules table.
- **Reference** — `claude-code: src/tools/AgentTool/loadAgentsDir.ts:660` (`tools` allowlist: absent means all, empty
  means none), `claude-code: src/tools/AgentTool/loadAgentsDir.ts:677` (`disallowedTools`).
- **Kind** — `improve`.

**3. Compact with your own instructions**
- **Gain** — "Keep the API decisions, drop the test output" is something you can say at the moment of compacting.
- **Today** — `partial`: `/compact` runs with no argument
  (`packages/app/src/session/commands/use-session-commands.tsx`), and the summariser takes its own prompt.
- **Work** — **M**. Pass the command's argument text into the compaction summariser
  (`packages/core/src/session/compaction.ts`) and thread it through the session command API.
- **Reference** — `claude-code: src/commands/compact/index.ts:5` (`/compact [custom summarization instructions]`).
- **Kind** — `improve`.

**4. Approval suggestions in the dock**
- **Gain** — "Yes, and remember this pattern" is one click on a rule the system proposed, rather than writing it later.
- **Today** — `partial`: approve-once / always / reject exist
  (`packages/app/src/session/requests/session-permission-dock.tsx:52`); the request carries `save` resources but the
  dock never offers a narrower rule than the whole thing.
- **Work** — **S/M**. Compute a suggestion per action in `packages/core/src/permission/` and render it as a fourth button.
- **Reference** — `claude-code: src/utils/permissions/filesystem.ts:1414` (`generateSuggestions` per tool, shipped on
  the ask decision).
- **Kind** — `improve`.

**5. A kill switch for auto-approve**
- **Gain** — A managed or accidental `--auto` can be turned off globally, and turning it on asks once.
- **Today** — `partial`: `--auto` and its hidden aliases exist (`packages/cli/src/commands/commands.ts`) and the app has
  an auto-accept toggle; there is no `disableBypassPermissionsMode` style policy key and no acceptance dialog.
- **Work** — **S**. A policy key read where auto-approve is resolved, plus a one-time dialog.
- **Reference** — `claude-code: src/utils/permissions/permissionSetup.ts:1265` (`shouldDisableBypassPermissions`),
  `claude-code: src/utils/settings/types.ts:69` (`disableBypassPermissionsMode`).
- **Kind** — `improve`.

**6. Credentials from a command**
- **Gain** — A rotating key comes from your secret store at process start instead of being pasted in and going stale.
- **Today** — `partial`: credentials are stored, imported and exported (`auth import`, `auth export`,
  `packages/core/src/credential.ts`), with no hook that produces them on demand.
- **Work** — **S**. One config key naming a command, run at credential resolution, output treated as the secret.
- **Reference** — `claude-code: src/utils/settings/types.ts:262` (`apiKeyHelper`).
- **Kind** — `new`.

**7. Choose an update channel**
- **Gain** — Stay on stable, or take latest deliberately, instead of taking whatever the current `update: auto` produces.
- **Today** — `partial`: `update` is `disable | notify | auto` (`packages/schema/src/config.ts`) with no channel and no
  minimum-version floor.
- **Work** — **S**. Two keys and a resolver in `packages/cli/src/commands/handlers/upgrade.ts`.
- **Reference** — `claude-code: src/utils/settings/types.ts:804` (`autoUpdatesChannel`),
  `claude-code: src/utils/settings/types.ts:818` (`minimumVersion`).
- **Kind** — `new`.

**8. A recent denials list**
- **Gain** — Find out why something stopped being allowed, from the record of what was refused and by which rule.
- **Today** — `missing`: denials leave no durable row; once the dock is dismissed the reason is gone.
- **Work** — **S**. Record (action, resource, reason) on deny and render it on the Tier 1 rules page.
- **Reference** — `claude-code: src/components/permissions/RecentDenialsTab.tsx:1`,
  `claude-code: src/utils/permissions/denialTracking.ts` (after N denials, stop asking).
- **Kind** — `new`.

**9. Cost per step in the timeline**
- **Gain** — See which step of a long turn was expensive while you are still in the turn.
- **Today** — `partial`: per-message usage is recorded and the session aggregates it
  (`packages/app/src/usage/dialog.tsx`), so the numbers exist; the timeline shows none of them.
- **Work** — **S**. A line on the existing assistant row in `packages/session-ui/src/timeline/`, gated by a setting.
- **Reference** — `claude-code: src/commands/cost/cost.ts:1`, `claude-code: src/utils/config.ts:83` (rollups).
- **Kind** — `improve`.

**10. Tell a stalled turn from a thinking one**
- **Gain** — A turn that has stopped making progress looks different from one that is thinking hard, so you know whether to wait.
- **Today** — `partial`: activity chips show running tools
  (`packages/app/src/session/composer/activity-chips.tsx`); nothing distinguishes a slow model from a hung stream.
- **Work** — **S/M**. A no-delta timeout in the stream projection that flips the indicator into a stalled state.
- **Reference** — `claude-code: src/components/Spinner/useStalledAnimation.ts:1`.
- **Kind** — `improve`.

---

## Tier 3 — only if a user asks

**1. Tag sessions for search**
- **Gain** — `/tag perf` makes a cluster of sessions findable together, independent of their generated titles.
- **Today** — `partial`: sessions have titles and full-text search (`packages/core/src/session/search*`); no
  user-authored labels beyond the title.
- **Work** — **S**. A field, a search filter, a timeline chip.
- **Reference** — `claude-code: src/commands/tag/index.ts:4`.
- **Kind** — `new`.

**2. A custom status command**
- **Gain** — The terminal UI shows branch, venv or cluster from a script you already have.
- **Today** — `missing`: the TUI has no user-supplied status line.
- **Work** — **S**. A config key, a periodic command runner, a line in `packages/tui/src/app.tsx`.
- **Reference** — `claude-code: src/utils/settings/types.ts:550` (`statusLine: { type: 'command' }`).
- **Kind** — `new`.

**3. Vim keys in the composer**
- **Gain** — Modal editing for people who have the muscle memory; nobody else notices it exists.
- **Today** — `missing`: the composer is a contenteditable with no modal layer.
- **Work** — **M**. Motions, operators and a mode indicator in `packages/app/src/composer/editor/`; a separate TUI copy.
- **Reference** — `claude-code: src/vim/motions.ts:1`, `claude-code: src/vim/operators.ts:1`.
- **Kind** — `new`.

**4. Notebook cell editing**
- **Gain** — Change one Jupyter cell instead of rewriting the `.ipynb` JSON through the edit tool.
- **Today** — `missing`: no notebook-specific tool.
- **Work** — **M**. A tool, a schema, and a diff renderer for cells.
- **Reference** — `claude-code: src/tools/NotebookEditTool/NotebookEditTool.ts:1`
  (`edit_mode: replace | insert | delete`).
- **Kind** — `new`.

**5. Fan a change out across worktrees**
- **Gain** — "Do this in eight packages" becomes eight agents in eight worktrees with one review at the end.
- **Today** — `partial`: worktrees, subagent jobs and per-subagent Continue all exist
  (`packages/core/src/worktree.ts`, `packages/core/src/session/subagent-job.ts`); nothing fans one instruction across
  several at once.
- **Work** — **L**. A planner, a fan-out over `SubagentJob`, and a combined review surface.
- **Reference** — `claude-code: src/skills/bundled/batch.ts:102` (5–30 worktree agents from one instruction).
- **Kind** — `new`.

**6. Questions with option previews**
- **Gain** — When a question is "which of these two layouts", you can see them side by side instead of reading labels.
- **Today** — `partial`: the question dock renders options
  (`packages/app/src/session/requests/session-question-dock-classic.tsx`); no per-option preview payload.
- **Work** — **S/M**. An optional preview field on the question schema and a panel beside the list.
- **Reference** — `claude-code: src/tools/AskUserQuestionTool/prompt.ts:10` (`PREVIEW_FEATURE_PROMPT`, single-select only).
- **Kind** — `improve`.

---

## Reject

1. **Chat-platform channels** (Discord, Slack, WhatsApp, Telegram as a first-class surface) — a different product with a
   different trust model. We already ship optional chat relays (`packages/server/src/remote/`); building a channel
   runtime on top of that is a second product, not a feature. `openclaw: README.md:33`.
2. **A gateway control plane with nodes, devices and pairing** — the whole architecture exists to route chat channels to
   peripherals. We have machines and a LAN panel; a node role would be a parallel identity system.
   `openclaw: docs/nodes/index.md:13`.
3. **A bash mode inside the composer** — the terminal pane and the shell tool already run commands, with the permission
   dock in front of them. This would be a second, unaudited way to run one.
   `claude-code: src/components/PromptInput/inputModes.ts:5`.
4. **A hosted plugin catalogue with signed feeds** — a marketplace business with keys and revocation, for a surface that
   already works from config and git. `claude-code: src/utils/plugins/schemas.ts:906`.
5. **A plan-approval sheet** — plan mode here is an agent with edit denied (`packages/core/src/plugin/plan.ts`), which is
   stronger and simpler than approving a plan document. Adding a second gate would duplicate the mechanism.
   `claude-code: src/components/permissions/ExitPlanModePermissionRequest.tsx:1`.
6. **Agent teams and swarms** — multi-agent messaging, teammate spinners and shared task lists. Subagents with Continue
   cover the workflow; teams add an addressing layer we would then have to maintain.
   `claude-code: src/tools/AgentTool/AgentTool.tsx:82`.
7. **Background memory consolidation ("dreaming")** — a scheduled agent that rewrites memory. Our memory is `AGENTS.md`
   plus explicit instructions; an unsupervised rewriter of them is a correctness risk.
   `claude-code: src/utils/settings/types.ts:938`.
8. **A browser control-UI dashboard** — devices, approvals, portals, a second theme system. The Solid renderer already
   is the UI. `openclaw: GLOSSARY.md:15`.
9. **Year-in-review, stickers, guest passes, promo claims** — chrome with a backend.
   `claude-code: src/commands/thinkback/index.ts:5`.
10. **Mobile and wearable companions** — a phone client plus pairing plus an outbox. Nothing we ship today needs it.
    `claude-code: src/commands/mobile/index.ts:4`.
11. **Deferred tool schemas with a search tool** — we already expose callables lazily through the Code Mode catalogue
    (`packages/core/src/codemode/catalog.ts`). A second deferral mechanism would fight it. `claude-code: src/Tool.ts:442`.

---

## Sequencing

The composer work is one dependency chain, so it lands as one block. The menu has to learn to render a third column
(Tier 0 #6, argument hints) before skills become command rows (Tier 0 #2) and before the command editor page has
anything to edit (Tier 1 #9). Nearest-match (#4) reads the same `command.list` the menu renders, and history search (#3)
is the only item in this block with no dependency at all — it can go first while the schema change for hints is in
review. Nothing here touches the core loop, so all of it can land in a week without a flag fight.

The permission work is the highest-compounding block and should be treated as one pipeline rather than five tickets.
Revoking saved approvals (Tier 0 #1) is renderer-only over routes that already exist, and it defines the list component
and the row affordances that the rules page (Tier 1 #3) then extends with patterns and destinations. Broad-rule warnings
(Tier 1 #4) are a classifier over the same `Permission.Rule` type, and approval suggestions (Tier 2 #4) plus the recent
denials list (Tier 2 #8) are two more reads of the same table. The auto-approve kill switch (Tier 2 #5) belongs in this
block too, because it is the one place that decides whether the ask path runs at all. Finish this block before Tier 2's
sandbox item: a sandbox only pays for itself by auto-allowing, and auto-allow is defined in terms of these rules — build
the sandbox first and we will end up with two rule systems that disagree about what is permitted.

Workspace trust (Tier 0 #8) is deliberately early despite being an **M**, because it gates two later items that would
otherwise ship a hole: editing instruction files in-app (Tier 1 #6) and any hook or plugin that runs from a project's own
config (Tier 1 #2). Config-loaded shell hooks inside an untrusted checkout are a straightforward arbitrary-execution
path, so trust has to be in place before hooks, not after.

Settings pages share one scaffold. The first page (permissions) pays for `packages/app/src/settings/shell.tsx`, the
search index and the page registration; every page after it — MCP servers (Tier 1 #5), commands (Tier 1 #9),
instructions (Tier 1 #6) — costs hours rather than a day. That is the reason to build the permissions page early even
though it is not the most exciting item on the list: it is the cheapest page to specify and it makes four more pages
cheap. The diagnostics screen (Tier 1 #1) comes after those, because half of what it reports is the state those pages
edit, and because it should report the health of the pipeline it is describing rather than the one that existed before
it.

Every item here is a surface the Rune tree has to answer for under `rune/docs/parity.md`. Nothing in Tiers 0 and 1
requires Rust work to begin: land it in the renderer, add the parity row saying Rune is behind, and let the port follow.
Items that would force a Rust rewrite up front — the sandbox, fan-out across worktrees — sit in Tier 2 and Tier 3 for
that reason too.

---

## Deliberately not ranked

- **MCP transport and negotiation.** Ahead of both reference products: protocol `2026-07-28` with `legacy` / `auto` /
  `require`, connection pooling, per-server timeouts, OAuth with revocation (`packages/core/src/mcp/`). Only the UI in
  Tier 1 #5 is missing.
- **The plugin runtime and marketplace.** Loader with generation swap, GUI plugin host, Claude-style catalogues with
  preview/install/update/remove and an install lock (`packages/core/src/plugin.ts`,
  `packages/core/src/marketplace.ts`).
- **Fork, revert, handoff and session transfer.** Message-level fork, revert with snapshots, move between machines
  (`packages/core/src/session/fork.ts`, `revert.ts`, `transfer.ts`). Nothing to add.
- **Command argument interpolation.** `$ARGUMENTS`, `$1..$n` and shell interpolation already work
  (`packages/core/src/config/plugin/command.ts:186`). Only the hint and the editor are missing; do not rebuild this.
- **Automations, heartbeat and background jobs.** Cron, event and shell triggers, heartbeat targets with checks and an
  alert ring, durable job rows with recovery (`packages/core/src/automation.ts`, `heartbeat.ts`, `job.ts`). More than
  either reference product's public surface.
- **Keybinds, theme, appearance and reduced motion.** Per-command override editor with migration, theme tokens, light
  modes (`packages/app/src/settings/keybinds/`). Chrome, already done.
- **Usage, cost and limit surfaces.** Per-message usage, session aggregation, `stats`, plan meters
  (`packages/app/src/usage/`, `packages/cli/src/commands/handlers/stats.ts`).
- **The Code Mode catalogue.** Lazy callable exposure is a better answer than a tool-search tool; keep it and stop
  adding tools to the always-on list.
- **Session search.** Full-text across sessions and in-session jump-to-message already exist
  (`packages/core/src/session/search.ts`). Tags (Tier 3 #1) are the only gap and it is small.
- **Guardrails.** Secret-file and destructive-command pre-flight already blocks before execution
  (`packages/core/src/plugin/guardrail.ts`). Do not re-implement it as a hook.