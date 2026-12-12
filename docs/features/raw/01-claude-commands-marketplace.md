# Claude Code — Slash Commands, Skills, Plugins & Marketplaces

Source: `D:\apps\Jewish-Code\features\claude-code-main` (exported/decompiled Claude Code).
All references are `path:line` inside that tree.

**AxCode mapping tags** — where the equivalent lands in `D:\apps\Jewish-Code`:

| tag | meaning |
|---|---|
| `cli:cmd` | `opencode-app/packages/cli` — command registration next to existing builtins |
| `engine:cmd` | `packages/core` / `packages/server` — command registry + executor service |
| `proto:cmd` | `packages/protocol` / `packages/schema` — wire + persisted shape |
| `ui:palette` | `packages/desktop` (Electron) or `packages/app` (Solid renderer) — palette / typeahead |
| `ui:dialog` | renderer modal component |
| `rune:cmd` | Rust side in `rune/` — command enum + handler |
| `plugin:manifest` | a plugin/marketplace manifest format the fork would define |

---

## 1. The command model

Three concrete kinds share one struct:

| kind | what it is | declared at |
|---|---|---|
| `prompt` | expands into prompt text for the model (skills, custom slash commands, plugin commands, bundled skills) | `src/types/command.ts:23` (`PromptCommand`) |
| `local` | async fn returning `{type:'text'} \| {type:'compact'} \| {type:'skip'}` | `src/types/command.ts:48` |
| `local-jsx` | renders an Ink/React node in the terminal (pickers, dialogs) | `src/types/command.ts:139` |

`CommandBase` (`src/types/command.ts:186`):

| field | purpose |
|---|---|
| `name` | command string without `/` |
| `description` | one-line help text |
| `aliases` | alternate names (`/reset` → `clear`) |
| `argumentHint` | grey hint after the name in typeahead (`<path>`, `[on\|off]`) |
| `isEnabled()` | runtime gate (feature flag, env, platform) |
| `isHidden` | hidden from typeahead/help, still invokable |
| `availability[]` | `'claude-ai' \| 'console'` auth gating (`src/commands.ts:407`) |
| `whenToUse` | long "use this when…" text shown to the model |
| `version` | skill version |
| `disableModelInvocation` | model may not call it, user may |
| `userInvocable` | `false` → hidden from `/` (`isHidden = !userInvocable`) |
| `loadedFrom` | `commands_DEPRECATED \| skills \| plugin \| managed \| bundled \| mcp` |
| `source` | `policySettings \| userSettings \| projectSettings \| builtin \| mcp \| plugin \| bundled` |
| `kind` | `'workflow'` — badges it in autocomplete |
| `immediate` | bypass the queue, run now |
| `isSensitive` | redact args from history |
| `userFacingName()` | display-name override (plugin prefix stripping) |

`PromptCommand` adds `allowedTools[]`, `model`, `argNames[]`, `hooks`, `skillRoot`, `context: 'inline'|'fork'`, `agent`, `effort`, `paths[]`, `progressMessage`, `contentLength`, `pluginInfo` (`src/types/command.ts:23-45`).

**AxCode:** `proto:cmd` for the discriminated union, `engine:cmd` for the registry, `ui:palette` consuming name/description/argumentHint/aliases.

---

## 2. Built-in slash commands

Registry: `src/commands.ts:258` (`COMMANDS`, memoized). Names are the exact `name` strings; the UI adds `/`.

### 2.1 Context & conversation

| command | aliases | args | type | purpose | source | AxCode |
|---|---|---|---|---|---|---|
| `clear` | `reset`, `new` | — | local | clear history, free context | `src/commands/clear/index.ts:11` | `engine:cmd` |
| `compact` | — | `[custom summarization instructions]` | local | compact the transcript | `src/commands/compact/index.ts:5` | `engine:cmd` |
| `context` | — | — | local-jsx / local | colored grid of context usage | `src/commands/context/index.ts:5,13` | `ui:dialog` |
| `cost` | — | — | local | session cost + duration | `src/commands/cost/index.ts:9` | `engine:cmd` |
| `files` | — | — | local | files currently in context | `src/commands/files/index.ts:4` | `engine:cmd` |
| `rewind` | `checkpoint` | — | local | restore code/conversation to a point | `src/commands/rewind/index.ts:4` | `engine:cmd` |
| `resume` | `continue` | `[conversation id or search term]` | local-jsx | resume a previous conversation | `src/commands/resume/index.ts:4` | `ui:dialog` |
| `rename` | — | `[name]` | local-jsx | rename current conversation | `src/commands/rename/index.ts:4` | `engine:cmd` |
| `export` | — | `[filename]` | local-jsx | export conversation to file/clipboard | `src/commands/export/index.ts:4` | `cli:cmd` |
| `copy` | — | — | local-jsx | copy last message / pick a block | `src/commands/copy/index.ts:8` | `ui:dialog` |
| `branch` | `fork` (when `FORK_SUBAGENT` off) | `[name]` | local-jsx | branch conversation here | `src/commands/branch/index.ts:5-10` | `engine:cmd` |
| `tag` | — | `<tag-name>` | local-jsx | toggle a searchable session tag | `src/commands/tag/index.ts:4` | `engine:cmd` |
| `btw` | — | `<question>` | local-jsx | side question without polluting context | `src/commands/btw/index.ts:4` | `engine:cmd` |
| `summary` | — | — | internal | summarize conversation | `src/commands.ts:250` | `engine:cmd` |
| `insights` | — | — | prompt (lazy) | session-analytics report | `src/commands.ts:190` | `engine:cmd` |
| `think-back` | — | — | local-jsx | year-in-review | `src/commands/thinkback/index.ts:5` | — |
| `thinkback-play` | — | — | local | replay the animation | `src/commands/thinkback-play/index.ts:7` | — |

### 2.2 Model, effort, mode

| command | aliases | args | type | purpose | source | AxCode |
|---|---|---|---|---|---|---|
| `model` | — | `[model]` | local-jsx | pick model | `src/commands/model/index.ts:6` | `ui:dialog` |
| `effort` | — | `[low\|medium\|high\|max\|auto]` | local-jsx | thinking effort | `src/commands/effort/index.ts:5` | `engine:cmd` |
| `fast` | — | `[on\|off]` | local-jsx | fast mode | `src/commands/fast/index.ts:9` | `engine:cmd` |
| `plan` | — | `[open\|<description>]` | local-jsx | plan mode / view plan | `src/commands/plan/index.ts:4` | `engine:cmd` |
| `advisor` | — | `[<model>\|off]` | local | configure advisor model | `src/commands/advisor.ts:97` | `engine:cmd` |
| `output-style` | — | — | local-jsx | deprecated → `/config` | `src/commands/output-style/index.ts:4` | — |
| `permissions` | `allowed-tools` | — | local-jsx | allow/deny tool rules | `src/commands/permissions/index.ts:4` | `ui:dialog` |
| `sandbox` | — | `exclude "command pattern"` | local-jsx | sandbox toggle | `src/commands/sandbox-toggle/index.ts:6,38` | `engine:cmd` |
| `vim` | — | — | local | toggle vim editing | `src/commands/vim/index.ts:4` | `ui:palette` |
| `voice` | — | — | local | voice mode (`VOICE_MODE`) | `src/commands/voice/index.ts:8` | — |
| `brief` | — | — | local-jsx | brief-only mode (`KAIROS`) | `src/commands/brief.ts:48` | — |

### 2.3 Config, settings, UI

| command | aliases | args | type | purpose | source | AxCode |
|---|---|---|---|---|---|---|
| `config` | `settings` | — | local-jsx | config panel | `src/commands/config/index.ts:4` | `ui:dialog` |
| `theme` | — | — | local-jsx | change theme | `src/commands/theme/index.ts:4` | `ui:dialog` |
| `color` | — | `<color\|default>` | local-jsx | prompt-bar color for the session | `src/commands/color/index.ts:8` | `ui:dialog` |
| `keybindings` | — | — | local | open/create keybindings file | `src/commands/keybindings/index.ts:5` | `ui:palette` |
| `statusline` | — | — | prompt | set up status line | `src/commands/statusline.tsx:5` | `ui:palette` |
| `hooks` | — | — | local-jsx | view hook configs for tool events | `src/commands/hooks/index.ts:4` | `ui:dialog` |
| `memory` | — | — | local-jsx | edit memory files | `src/commands/memory/index.ts:4` | `engine:cmd` |
| `privacy-settings` | — | — | local-jsx | privacy settings | `src/commands/privacy-settings/index.ts:5` | `ui:dialog` |
| `terminal-setup` | — | — | local-jsx | terminal keybinding setup | `src/commands/terminalSetup/index.ts:13` | `cli:cmd` |
| `add-dir` | — | `<path>` | local-jsx | add a working directory | `src/commands/add-dir/index.ts:4` | `engine:cmd` |
| `remote-env` | — | — | local-jsx | default remote env | `src/commands/remote-env/index.ts:6` | — |
| `remote-control` | `rc` | `[name]` | local-jsx | connect terminal for remote control (`BRIDGE_MODE`) | `src/commands/bridge/index.ts:13` | `ui:dialog` |
| `session` | `remote` | — | local-jsx | remote session URL + QR | `src/commands/session/index.ts:5` | `ui:dialog` |
| `mobile` | `ios`, `android` | — | local-jsx | QR to mobile app | `src/commands/mobile/index.ts:4` | — |
| `desktop` | `app` | — | local-jsx | continue in Claude Desktop | `src/commands/desktop/index.ts:14` | `ui:dialog` |
| `status` | — | — | local-jsx | install/account status | `src/commands/status/index.ts:4` | `engine:cmd` |
| `doctor` | — | — | local-jsx | diagnose install + settings | `src/commands/doctor/index.ts:5` | `cli:cmd` |
| `release-notes` | — | — | local | changelog | `src/commands/release-notes/index.ts:4` | — |
| `upgrade` | — | — | local-jsx | upgrade to Max | `src/commands/upgrade/index.ts:6` | — |
| `usage` | — | — | local-jsx | plan usage limits | `src/commands/usage/index.ts:4` | `engine:cmd` |
| `stats` | — | — | local-jsx | usage statistics | `src/commands/stats/index.ts:4` | `engine:cmd` |
| `passes` | — | — | local-jsx | guest passes | `src/commands/passes/index.ts:8` | — |
| `extra-usage` | — | — | local-jsx / local | overage config | `src/commands/extra-usage/index.ts:14,22` | — |
| `rate-limit-options` | — | — | local-jsx | options at rate limit | `src/commands/rate-limit-options/index.ts:5` | — |
| `feedback` | `bug` | `[report]` | local-jsx | submit feedback | `src/commands/feedback/index.ts:7` | — |
| `stickers` | — | — | local | order stickers | `src/commands/stickers/index.ts:4` | — |
| `heapdump` | — | — | local | dump JS heap to ~/Desktop | `src/commands/heapdump/index.ts:4` | — |

### 2.4 Integrations

| command | aliases | args | type | purpose | source | AxCode |
|---|---|---|---|---|---|---|
| `mcp` | — | `[enable\|disable [server-name]]` | local-jsx | manage MCP servers | `src/commands/mcp/index.ts:4` | `ui:dialog` |
| `ide` | — | `[open]` | local-jsx | IDE integrations + status | `src/commands/ide/index.ts:4` | `engine:cmd` |
| `chrome` | — | — | local-jsx | Claude-in-Chrome beta settings | `src/commands/chrome/index.ts:5` | — |
| `install-github-app` | — | — | local-jsx | GitHub Actions setup | `src/commands/install-github-app/index.ts:5` | — |
| `install-slack-app` | — | — | local | install Slack app | `src/commands/install-slack-app/index.ts:4` | — |
| `pr-comments` | — | — | local | GitHub PR comments | `src/commands/pr_comments/index.ts:4` | — |
| `login` | — | — | local-jsx | sign in (hidden under 3P services, `src/commands.ts:337`) | `src/commands/login/index.ts:7` | `cli:cmd` |
| `logout` | — | — | local-jsx | sign out | `src/commands/logout/index.ts:5` | `cli:cmd` |
| `web-setup` | — | — | local-jsx | remote (CCR) setup (`CCR_REMOTE_SETUP`) | `src/commands/remote-setup/index.ts:6` | — |

### 2.5 Code work

| command | aliases | args | type | purpose | source | AxCode |
|---|---|---|---|---|---|---|
| `init` | — | — | prompt | scaffold CLAUDE.md + skills | `src/commands/init.ts:227` | `engine:cmd` |
| `review` | — | — | prompt | review a pull request | `src/commands/review.ts:34` | `engine:cmd` |
| `ultrareview` | — | — | local-jsx | ~10-20 min remote bug hunt | `src/commands/review.ts:49` | — |
| `security-review` | — | — | prompt | security review of pending changes | `src/commands/security-review.ts:199` | `engine:cmd` |
| `diff` | — | — | local-jsx | uncommitted + per-turn diffs | `src/commands/diff/index.ts:4` | `ui:dialog` |
| `tasks` | `bashes` | — | local-jsx | background tasks | `src/commands/tasks/index.ts:4` | `ui:dialog` |
| `agents` | — | — | local-jsx | manage agent configs | `src/commands/agents/index.ts:4` | `ui:dialog` |
| `skills` | — | — | local-jsx | list available skills | `src/commands/skills/index.ts:4` | `ui:dialog` |
| `plugin` | `plugins`, `marketplace` | — | local-jsx | manage plugins/marketplaces | `src/commands/plugin/index.tsx:3` | `ui:dialog` |
| `reload-plugins` | — | — | local | activate pending plugin changes | `src/commands/reload-plugins/index.ts:8` | `engine:cmd` |
| `install` | — | `[options]` | local-jsx | install native build | `src/commands/install.tsx:280` | `cli:cmd` |
| `exit` | `quit` | — | local-jsx | leave the REPL | `src/commands/exit/index.ts:4` | `ui:palette` |
| `help` | — | — | local-jsx | help + command list | `src/commands/help/index.ts:4` | `ui:palette` |

### 2.6 Feature-flagged built-ins (`feature()` from `bun:bundle`)

| command | flag | source |
|---|---|---|
| `proactive` | `PROACTIVE` / `KAIROS` | `src/commands.ts:63` |
| `brief` | `KAIROS` / `KAIROS_BRIEF` | `src/commands.ts:67` |
| `assistant` | `KAIROS` | `src/commands.ts:70` |
| `remote-control` (bridge) | `BRIDGE_MODE` | `src/commands.ts:73` |
| `remote-control-server` | `DAEMON` + `BRIDGE_MODE` | `src/commands.ts:77` |
| `voice` | `VOICE_MODE` | `src/commands.ts:80` |
| `force-snip` | `HISTORY_SNIP` | `src/commands.ts:83` |
| `workflows` | `WORKFLOW_SCRIPTS` | `src/commands.ts:86` |
| `web-setup` | `CCR_REMOTE_SETUP` | `src/commands.ts:91` |
| `subscribe-pr` | `KAIROS_GITHUB_WEBHOOKS` | `src/commands.ts:101` |
| `ultraplan` | `ULTRAPLAN` | `src/commands.ts:104` |
| `torch` | `TORCH` | `src/commands.ts:107` |
| `peers` | `UDS_INBOX` | `src/commands.ts:108` |
| `fork` | `FORK_SUBAGENT` | `src/commands.ts:113` |
| `buddy` | `BUDDY` | `src/commands.ts:118` |

`INTERNAL_ONLY_COMMANDS` (`src/commands.ts:225-273`, gated on `USER_TYPE === 'ant'` and `!IS_DEMO`): `backfill-sessions`, `break-cache`, `bughunter`, `commit`, `commit-push-pr`, `ctx_viz`, `good-claude`, `issue`, `init-verifiers`, `force-snip`, `mock-limits`, `bridge-kick`, `version`, `ultraplan`, `subscribe-pr`, `reset-limits`, `onboarding`, `share`, `summary`, `teleport`, `ant-trace`, `perf-issue`, `env`, `oauth-refresh`, `debug-tool-call`, `agents-platform`, `autofix-pr`.

`REMOTE_SAFE_COMMANDS` (`src/commands.ts:619`) — allowed under `--remote`: `session, exit, clear, help, theme, color, vim, cost, usage, copy, btw, feedback, plan, keybindings, statusline, stickers, mobile`.

`BRIDGE_SAFE_COMMANDS` (`src/commands.ts:651`) — `local` commands allowed inbound over the remote-control bridge: `compact, clear, cost, summary, release-notes, files`. `local-jsx` always blocked inbound, `prompt` always allowed (`isBridgeSafeCommand`, `src/commands.ts:672`).

---

## 3. Assembly, precedence, caching

`getCommands(cwd)` (`src/commands.ts:476`) merges, in this order (`loadAllCommands`, `src/commands.ts:449`):

1. bundled skills (`src/skills/bundledSkills.ts`)
2. built-in plugin skills (`src/plugins/builtinPlugins.ts`)
3. disk skills (`~/.claude/skills`, `<proj>/.claude/skills`, managed, `--add-dir`)
4. workflow commands (`src/tools/WorkflowTool/createWorkflowCommand.ts`)
5. plugin commands (`src/utils/plugins/loadPluginCommands.ts`)
6. plugin skills
7. `COMMANDS()` — built-ins last

Dynamic (file-triggered) skills are inserted **before** the built-ins (`src/commands.ts:506`).

Filters run in order `meetsAvailabilityRequirement` → `isCommandEnabled`, re-evaluated every call (auth changes after `/login` take effect immediately); only disk loads are memoized.

`clearCommandMemoizationCaches` (`src/commands.ts:523`), `clearCommandsCache` (`src/commands.ts:534`, also clears plugin + skill caches and the skill-search index).

`findCommand` matches `name`, `getCommandName(cmd)`, or any alias (`src/commands.ts:688`). A miss throws `ReferenceError` listing every command and alias (`src/commands.ts:704`).

**AxCode:** `engine:cmd` — one async `listCommands()` with the same memoize-then-filter split.

---

## 4. Custom slash commands (file-based)

### 4.1 Formats

| shape | accepted in | name derived | source |
|---|---|---|---|
| `<dir>/<name>.md` | `commands/` | filename; subdirs become `:` namespaces | `src/skills/loadSkillsDir.ts:545` |
| `<dir>/<name>/SKILL.md` | `commands/` **and** `skills/` | parent directory name | `src/skills/loadSkillsDir.ts:452` |

`skills/` accepts **only** the directory form — a bare `.md` in `~/.claude/skills` is ignored (`src/skills/loadSkillsDir.ts:425-433`). `commands/` accepts both; a directory containing `SKILL.md` contributes only that file, named after the directory (`transformSkillFiles`, `src/skills/loadSkillsDir.ts:493`).

Legacy `commands/` entries load as `loadedFrom: 'commands_DEPRECATED'` with `user-invocable` defaulting to true (`src/skills/loadSkillsDir.ts:216`).

### 4.2 Directories searched

| scope | path | source |
|---|---|---|
| managed / policy | `<managed>/.claude/{skills,commands}` | `src/skills/loadSkillsDir.ts:78` (`getSkillsPath`) |
| user | `~/.claude/{skills,commands}` | same |
| project | `<dir>/.claude/{skills,commands}` for cwd and every parent **up to the git root**, stopping at `$HOME` | `getProjectDirsUpToHome`, `src/utils/markdownConfigLoader.ts:234` |
| additional | `<--add-dir>/.claude/{skills,commands}` | `src/skills/loadSkillsDir.ts:713` |
| plugin | `<plugin>/skills`, `<plugin>/commands` | `src/utils/plugins/loadPluginCommands.ts` |

The upward walk stops at the nearest `.git` (or `$HOME` outside a repo) so `~/projects/.claude` does not leak into `~/projects/repo` (`src/utils/markdownConfigLoader.ts:52-75`), with a widened boundary for nested/submodule repos (`resolveStopBoundary`, `src/utils/markdownConfigLoader.ts:191`). Worktrees fall back to the main repo's `.claude/<subdir>` only when the worktree lacks one (`src/utils/markdownConfigLoader.ts:326`).

Collision precedence: **managed > user > project**, because files concatenate in that order (`src/utils/markdownConfigLoader.ts:378`). Physical duplicates removed by `realpath` / `dev:ino` (`src/skills/loadSkillsDir.ts:731`, `src/utils/markdownConfigLoader.ts:405`).

Discovery: ripgrep `--files --hidden --follow --no-ignore --glob *.md` with a 3 s timeout, or a native fs walk under `CLAUDE_CODE_USE_NATIVE_FILE_SEARCH` (`src/utils/markdownConfigLoader.ts:558`). Symlinks followed, cycles detected by inode.

### 4.3 Frontmatter keys

YAML between `---` fences (`FRONTMATTER_REGEX`, `src/utils/frontmatterParser.ts:123`), with a retry pass that quotes YAML-special values so globs like `**/*.{ts,tsx}` parse (`src/utils/frontmatterParser.ts:85`).

| key | type | meaning | source |
|---|---|---|---|
| `name` | string | display-name override | `src/skills/loadSkillsDir.ts:239` |
| `description` | string | help text; falls back to first non-empty line (header stripped, truncated at 100 chars) | `src/utils/markdownConfigLoader.ts:52` |
| `allowed-tools` | string or list | tools permitted while it runs; `*` = all; absent = none | `src/utils/markdownConfigLoader.ts:132` |
| `argument-hint` | string | grey typeahead hint | `src/skills/loadSkillsDir.ts:246` |
| `arguments` | string or list | named args → `$name` placeholders | `src/utils/argumentSubstitution.ts:50` |
| `when_to_use` | string | appended after description in the model-facing listing | `src/skills/loadSkillsDir.ts:252` |
| `version` | string | skill version | `src/skills/loadSkillsDir.ts:253` |
| `model` | string | model alias/name; `inherit` = parent model | `src/skills/loadSkillsDir.ts:222` |
| `effort` | `low\|medium\|high\|max` or int | thinking effort | `src/skills/loadSkillsDir.ts:228` |
| `disable-model-invocation` | bool | model may not call it | `src/skills/loadSkillsDir.ts:255` |
| `user-invocable` | bool | default true; false hides it from `/` | `src/skills/loadSkillsDir.ts:216` |
| `hide-from-slash-command-tool` | string-bool | legacy visibility switch for the SlashCommand tool | `src/utils/frontmatterParser.ts:22` |
| `hooks` | HooksSettings | hooks registered for the duration of the invocation, validated by `HooksSchema` | `src/skills/loadSkillsDir.ts:136` |
| `context` | `inline\|fork` | `fork` runs in a sub-agent with its own context | `src/skills/loadSkillsDir.ts:260` |
| `agent` | string | agent type used with `context: fork` (`Bash`, `general-purpose`, custom) | same |
| `paths` | string / list | gitignore globs; visible only after a matching file is touched | `src/skills/loadSkillsDir.ts:159` |
| `shell` | `bash\|powershell` | shell for `!`-blocks in this file only | `src/utils/frontmatterParser.ts:57` |

The system documents its own minimal skill shape (`src/commands/init.ts:175`):

```markdown
---
name: <skill-name>
description: <what the skill does and when to use it>
---

<instruction body>
```

### 4.4 Argument interpolation

`substituteArguments` (`src/utils/argumentSubstitution.ts:94`):

| token | expansion |
|---|---|
| `$ARGUMENTS` | full raw argument string |
| `$ARGUMENTS[0]`, `$ARGUMENTS[1]` … | positional, shell-quote parsed (`parseArguments`, `:24`) |
| `$0`, `$1` … | shorthand positional (numeric `arguments` entries rejected to avoid the clash) |
| `$name` | named argument declared in `arguments:`, mapped positionally |

No placeholder + args supplied → `\n\nARGUMENTS: <args>` appended (`src/utils/argumentSubstitution.ts:141`). Quoted args survive via shell-quote; a parse failure degrades to whitespace split.

`generateProgressiveArgumentHint` (`:76`) renders remaining `[arg2] [arg3]` while typing.

### 4.5 Bash interpolation

Executed before the body reaches the model (`src/utils/promptShellExecution.ts:69`):

```markdown
Inline:  !`git rev-parse --abbrev-ref HEAD`
Block:   ```!
         git log --oneline -5
         ```
```

- Inline pattern `/(?<=^|\s)!`([^`]+)`/gm` requires whitespace or line start before `!`, so inline-code and `$!` do not match (`:56`).
- Every command passes `hasPermissionsToUseTool` **before** execution; denial throws `MalformedCommandError` and the invocation fails (`:98`).
- Output replacement uses a function replacer so `$&`/`$$` in shell output cannot corrupt the prompt (`:131`).
- stderr preserved: block `[stderr]\n…`, inline `[stderr: …]` (`:158`).
- `shell: powershell` routes to `PowerShellTool` only when the session enables it — author frontmatter cannot override the reader's opt-out (`:81`).
- MCP-sourced skills never execute `!`-blocks; remote content is untrusted (`src/skills/loadSkillsDir.ts:374`).

Body variables: `${CLAUDE_SKILL_DIR}` (skill's own directory, backslashes normalised on Windows) and `${CLAUDE_SESSION_ID}` (`src/skills/loadSkillsDir.ts:362-367`).

### 4.6 Namespacing

`commands/deploy/staging.md` → `/deploy:staging` (`buildNamespace`, `src/skills/loadSkillsDir.ts:523`). Plugin files prefix the plugin name: `/my-plugin:deploy:staging`, or `/my-plugin:about` for a top-level file (`src/utils/plugins/loadPluginCommands.ts:63-95`).

---

## 5. Skills

A skill **is** a `prompt` command; the difference is provenance and audience. `loadedFrom: 'skills'|'bundled'|'plugin'` puts it in the model-facing Skill tool listing. Two filters decide that:

`getSkillToolCommands` (`src/commands.ts:563`) — everything the model may invoke: type `prompt`, not `disableModelInvocation`, not `builtin`, and loaded from `bundled`/`skills`/`commands_DEPRECATED` **or** carrying a user description **or** `whenToUse`.

`getSlashCommandToolSkills` (`src/commands.ts:586`) — stricter: description or `whenToUse`, and `loadedFrom ∈ {skills, plugin, bundled}` **or** `disableModelInvocation`.

### 5.1 Discovery and injection

- Startup `getSkillDirCommands(cwd)` (`src/skills/loadSkillsDir.ts:638`) loads managed, user, project, `--add-dir`, and legacy commands in parallel, dedupes, then splits **conditional** vs unconditional.
- Conditional skills (`paths:` present) sit in `conditionalSkills` and are not returned until a matching file is touched (`:781`).
- `activateConditionalSkillsForPaths(filePaths, cwd)` (`:997`) matches cwd-relative paths with the `ignore` package (gitignore semantics; `/**` suffix stripped; `**` alone means always). A match moves the skill into the dynamic map and fires `skillsLoaded`.
- `discoverSkillDirsForPaths` (`:861`) walks **up** from a touched file to (excluding) cwd looking for `.claude/skills`; gitignored directories are skipped via `git check-ignore` (`:892`). Deeper directories win name collisions (`addSkillDirectories`, `:923`).
- `--bare` skips all auto-discovery and loads only explicit `--add-dir` paths (`:658`).

**Injection cost:** only `name + description + whenToUse` are token-counted at load (`estimateSkillFrontmatterTokens`, `:100`); the body is read at invocation, which prefixes `Base directory for this skill: <dir>` so bundled reference files can be Read/Grep'd (`:346`).

The model-facing list is `- <name>: <description> - <whenToUse>`; non-bundled descriptions are truncated to a budget, bundled skills always keep full text, and every command is always included (`src/tools/SkillTool/prompt.ts:43-170`).

**AxCode:** loader in `engine:cmd`, listing dialog in `ui:palette`, skill record in `proto:cmd`.

---

## 6. Bundled skills

Registered at startup by `initBundledSkills()` (`src/skills/bundled/index.ts:25`) through `registerBundledSkill()` (`src/skills/bundledSkills.ts:57`). A definition may carry `files: Record<path, content>`, extracted lazily to a per-process nonce directory on first invocation, with relative-path validation and `O_NOFOLLOW|O_EXCL` writes (`src/skills/bundledSkills.ts:137-190`).

| skill | purpose | gate | source |
|---|---|---|---|
| `update-config` | edit settings.json safely | always | `src/skills/bundled/updateConfig.ts:447` |
| `keybindings-help` | author keybindings | always | `src/skills/bundled/keybindings.ts:294` |
| `verify` | verify a change | always | `src/skills/bundled/verify.ts:18` |
| `debug` | debug an issue, arg `[issue description]` | always | `src/skills/bundled/debug.ts:14` |
| `lorem-ipsum` | filler text, arg `[token_count]` | always | `src/skills/bundled/loremIpsum.ts:240` |
| `skillify` | turn a process into a skill, arg `[description…]` | always | `src/skills/bundled/skillify.ts:164` |
| `remember` | write a memory | always | `src/skills/bundled/remember.ts:65` |
| `simplify` | simplify code | always | `src/skills/bundled/simplify.ts:57` |
| `batch` | plan + run a large change across 5–30 worktree agents, arg `<instruction>` | always, model-invocation disabled | `src/skills/bundled/batch.ts:102` |
| `stuck` | unstick the session | always | `src/skills/bundled/stuck.ts:67` |
| `dream` | memory consolidation | `KAIROS` / `KAIROS_DREAM` | `src/skills/bundled/index.ts:38` |
| `hunter` | artifact review | `REVIEW_ARTIFACT` | `src/skills/bundled/index.ts:46` |
| `loop` | repeat a prompt on an interval, arg `[interval] <prompt>` | `AGENT_TRIGGERS` | `src/skills/bundled/loop.ts:76` |
| `schedule` | schedule remote agents | `AGENT_TRIGGERS_REMOTE` | `src/skills/bundled/scheduleRemoteAgents.ts:326` |
| `claude-api` | API/build guidance | `BUILDING_CLAUDE_APPS` | `src/skills/bundled/claudeApi.ts:182` |
| `claude-in-chrome` | browser control | auto-enabled Chrome | `src/skills/bundled/claudeInChrome.ts:18` |
| `run-skill-generator` | generate a runner skill | `RUN_SKILL_GENERATOR` | `src/skills/bundled/index.ts:88` |

MCP skills: `getMcpSkillCommands` keeps `prompt` commands with `loadedFrom: 'mcp'` that are model-invocable, gated on `MCP_SKILLS` (`src/commands.ts:547`).

---

## 7. Agent / subagent definitions

Loader `src/tools/AgentTool/loadAgentsDir.ts`; markdown parser `parseAgentFromMarkdown` (`:539`).

| field | required | meaning | source |
|---|---|---|---|
| `name` | **yes** | agent type identifier | `:549` |
| `description` | **yes** | becomes `whenToUse`; `\n` escapes unescaped | `:550-565` |
| `tools` | no | allowlist; absent = all, empty = none, `*` = all | `:660`, `src/utils/markdownConfigLoader.ts:113` |
| `disallowedTools` | no | denylist | `:677` |
| `model` | no | alias/name; `inherit` keeps the parent model | `:568` |
| `effort` | no | `low\|medium\|high\|max` or int | `:624` |
| `permissionMode` | no | one of `PERMISSION_MODES` | `:635` |
| `maxTurns` | no | positive int cap | `:648` |
| `skills` | no | skill names preloaded into the agent | `:684` |
| `mcpServers` | no | array; each entry a server name or `{name: config}` inline | `:693` |
| `hooks` | no | session-scoped hooks registered when the agent starts | `:711` |
| `color` | no | agent color name | `:567` |
| `memory` | no | `user\|project\|local` persistent memory scope | `:595` |
| `background` | no | always spawn as a background task | `:576` |
| `isolation` | no | `worktree` (plus `remote` on ant builds) | `:611` |
| `initialPrompt` | no | prepended to the first user turn | `:686` |

Agents live in `.claude/agents/*.md` at the same managed/user/project scopes as commands (`CLAUDE_CONFIG_DIRECTORIES` includes `agents`, `src/utils/markdownConfigLoader.ts:29`). A file without `name` is silently skipped as co-located docs (`:554`); `name` without `description` is skipped with a debug log (`:557`).

JSON bundles also load: `AgentsJsonSchema` (`:79`) — `{ "<type>": { description, tools, disallowedTools, prompt, model, effort, permissionMode, mcpServers, hooks, maxTurns, skills, initialPrompt, memory, background, isolation } }`.

Duplicate types: later group wins (`getActiveAgentsFromList`, `:196`) — `built-in → plugin → user → project → flag → managed`.

Built-ins: `generalPurposeAgent`, `exploreAgent`, `planAgent`, `verificationAgent`, `claudeCodeGuideAgent` (`src/tools/AgentTool/built-in/`).

CLI: `claude agents [--setting-sources user,project,local]` (`src/main.tsx:4278`); in-session `/agents` (`src/commands/agents/index.ts:4`).

**AxCode:** `proto:cmd` (agent record), `engine:cmd` (loader), `ui:dialog` (editor); `rune/` needs the same frontmatter contract.

---

## 8. Plugins

### 8.1 On-disk shape

`createPluginFromPath` (`src/utils/plugins/pluginLoader.ts:1348`):

```text
my-plugin/
├── .claude-plugin/
│   └── plugin.json          # optional manifest (legacy ./plugin.json also read)
├── commands/                # *.md → slash commands
├── agents/                  # *.md → subagents
├── skills/                  # <name>/SKILL.md
├── output-styles/           # output style definitions
├── hooks/
│   └── hooks.json           # { description?, hooks: <HooksSchema> }
├── .mcp.json                # MCP servers (also manifest mcpServers)
└── .lsp.json                # LSP servers (also manifest lspServers)
```

A component directory is auto-detected only when the manifest does not declare that key (`!manifest.commands ? pathExists('commands') : false`, `:1376-1390`). Manifest path is `.claude-plugin/plugin.json` with a legacy fallback to `./plugin.json` (`:979`).

### 8.2 `plugin.json` manifest

`PluginManifestSchema` (`src/utils/plugins/schemas.ts:884`):

| key | shape | meaning |
|---|---|---|
| `name` | string, no spaces (kebab-case) | identifier used for namespacing |
| `version` | semver string | |
| `description` | string | shown in `/plugin` |
| `author` | `{name, email?, url?}` | |
| `homepage` / `repository` / `license` | url / string / SPDX | |
| `keywords` | string[] | discovery |
| `dependencies` | `("plugin" \| "plugin@market" \| {name, marketplace?})[]` | bare names resolve against the declaring plugin's marketplace (`:1446`) |
| `commands` | path / path[] / `{ "<name>": {source\|content, description?, argumentHint?, model?, allowedTools?} }` | extra commands beyond `commands/`; a mapping key becomes the command name (`/plugin:about`) (`:430-470`) |
| `agents` | path / path[] | extra agent files |
| `skills` | path / path[] | extra skill directories |
| `outputStyles` | path / path[] | extra output styles |
| `hooks` | path / HooksSettings / array of either | **additional** hooks; `hooks/hooks.json` always loads, and re-pointing at it is a hard error (`src/utils/plugins/pluginLoader.ts:1696`) |
| `mcpServers` | MCP server map | MCP servers the plugin ships |
| `lspServers` | LSP server map | `LspServerConfigSchema`, `src/utils/plugins/schemas.ts:708` |
| `channels` | channel definitions | notification channels |
| `settings` | record | merged into the settings cascade, only allowlisted keys kept (currently `agent`) (`:858`) |
| `userConfig` | option definitions | prompts for `${user_config.X}` values, stored per plugin |

Unknown top-level fields are silently stripped so a future field never bricks a plugin; nested config objects stay strict (`:876`). `claude plugin validate <path>` is the developer feedback path.

### 8.3 Plugin commands and skills as `Command`s

`createPluginCommand` (`src/utils/plugins/loadPluginCommands.ts:218`):

- name `plugin:dir:name` or `plugin:name`
- `source: 'plugin'`, `pluginInfo: {pluginManifest, repository}` — this is what lets the UI print `(my-plugin) description` (`formatDescriptionWithSource`, `src/commands.ts:737`)
- `${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}`, `${CLAUDE_SKILL_DIR}`, `${user_config.X}` substituted into the body **and** into `allowed-tools` before parsing (`src/utils/plugins/loadPluginCommands.ts:245`, `:340`)
- sensitive `userConfig` values resolve to a placeholder so secrets never enter the prompt (`:349`)
- a skill from `skills/` gets a `Base directory for this skill: …` prefix and `progressMessage: 'loading'`

### 8.4 Install-state files

| file | shape | source |
|---|---|---|
| `~/.claude/plugins/installed_plugins.json` v1 | `{version:1, plugins:{id: {version, installedAt, installPath, gitCommitSha?}}}` | `InstalledPluginsFileSchemaV1`, `src/utils/plugins/schemas.ts:1482` |
| same, v2 | `{version:2, plugins:{id: [{scope, projectPath?, installPath, version?, …}]}}` — one entry per scope | `:1562` |
| `~/.claude/plugins/known_marketplaces.json` | `{ "<name>": {source, installLocation, lastUpdated, autoUpdate?} }` | `:1592-1630` |

Readers accept v1 or v2 (`:1575`). `PluginScope` is `managed|user|project|local` (`:1506`); `--settings`/flag-scope installs are session-only and never persisted (`:1512`).

### 8.5 Directories

`getPluginsDirectory()` (`src/utils/plugins/pluginDirectories.ts:60`): `CLAUDE_CODE_PLUGIN_CACHE_DIR` (tilde-expanded) else `~/.claude/plugins` (or `~/.claude/cowork_plugins` under `--cowork` / `CLAUDE_CODE_USE_COWORK_PLUGINS`).

Layout: `marketplaces/<name>/` (cached clones), `cache/<marketplace>/<plugin>/<version>/`, `data/<plugin-id>/`. `CLAUDE_CODE_PLUGIN_SEED_DIR` layers read-only pre-baked copies (path-delimiter separated, first hit wins) (`:88`). The per-plugin data dir is `${CLAUDE_PLUGIN_DATA}`, survives updates, removed on last-scope uninstall unless `--keep-data` (`:127-186`).

### 8.6 Lifecycle operations

Core ops `src/services/plugins/pluginOperations.ts`; CLI wrappers `src/services/plugins/pluginCliCommands.ts`:

`installPlugin(plugin, scope='user')`, `uninstallPlugin(plugin, scope, keepData)`, `enablePlugin(plugin, scope?)`, `disablePlugin(plugin, scope?)`, `disableAllPlugins()`, `updatePluginCli(plugin, scope)`.

Install/enable/disable scopes come from `VALID_INSTALLABLE_SCOPES` (`managed|user|project|local`); update uses `VALID_UPDATE_SCOPES` (`src/services/plugins/pluginCliCommands.ts:39`). Without an explicit scope, enable/disable auto-detect the most specific scope for the current project.

In-session activation: `/reload-plugins` (`src/commands/reload-plugins/index.ts:8`). A plugin update prints "restart required to apply".

### 8.7 Policy gates

- `isRestrictedToPluginOnly('skills'|'agents')` — enterprise policy forcing *only* plugin-provided skills/agents (`src/skills/loadSkillsDir.ts:650`, `src/utils/settings/pluginOnlyPolicy.ts`).
- `getStrictKnownMarketplaces` / `getBlockedMarketplaces` / `isSourceAllowedByPolicy` (`src/utils/plugins/marketplaceHelpers.ts`).
- `pluginBlocklist.ts`, `pluginFlagging.ts`, `managedPlugins.ts` (managed plugins cannot be disabled), `orphanedPluginFilter.ts`.
- Official-name impersonation guard: reserved names must come from `github.com/anthropics/*`; non-ASCII names blocked outright (`src/utils/plugins/schemas.ts:19-107`).
- `CLAUDE_CODE_DISABLE_POLICY_SKILLS` disables managed skills (`src/skills/loadSkillsDir.ts:686`).

---

## 9. Marketplaces

### 9.1 `marketplace.json`

`PluginMarketplaceSchema` (`src/utils/plugins/schemas.ts:1293`):

| key | meaning |
|---|---|
| `name` | marketplace name; `inline` and `builtin` reserved (`:232-248`) |
| `owner` | `{name, email?, url?}`, **required** |
| `plugins[]` | `PluginMarketplaceEntry[]` |
| `forceRemoveDeletedPlugins` | auto-uninstall plugins dropped from the marketplace |
| `metadata.pluginRoot` | base path for relative plugin sources |
| `metadata.version` / `metadata.description` | display only |
| `allowCrossMarketplaceDependenciesOn` | marketplaces whose plugins may be auto-installed as dependencies — no transitive trust |

Entry (`PluginMarketplaceEntrySchema`, `:1254`):

| field | meaning |
|---|---|
| `name` | must match the plugin name |
| `source` | `"./relative/path"` **or** a source object (below) |
| `category` | e.g. `productivity` |
| `tags[]` | searchability |
| `strict` | default `true` — require `.claude-plugin/plugin.json`; `false` lets the entry itself be the manifest |
| any `PluginManifestSchema` key | partial — supplement/override plugin.json |

Conflict rule: both a `plugin.json` and marketplace-side component definitions is rejected — `Set strict: true … or remove component specs from one location` (`src/utils/plugins/pluginLoader.ts:2704`).

### 9.2 Where a marketplace can live

`MarketplaceSourceSchema` (`src/utils/plugins/schemas.ts:906`):

| `source` | required fields | notes |
|---|---|---|
| `url` | `url`, `headers?` | direct URL to `marketplace.json`; custom auth headers |
| `github` | `repo` (`owner/repo`), `ref?`, `path?`, `sparsePaths?` | default manifest `.claude-plugin/marketplace.json`; `sparsePaths` → cone-mode sparse checkout for monorepos |
| `git` | `url`, `ref?`, `path?`, `sparsePaths?` | no `.git` suffix requirement (Azure DevOps / CodeCommit) |
| `npm` | `package` | scoped/unscoped validated, `..` and `//` rejected (`:836`) |
| `file` | `path` | a local `marketplace.json` |
| `directory` | `path` | local dir containing `.claude-plugin/marketplace.json` |
| `settings` | `name`, `plugins[]`, `owner?` | inline marketplace declared in `settings.json`; reconciler writes a synthetic manifest to the cache (`:1000-1040`) |
| `hostPattern` | regex | allowlist-only: matches the host of any source (for `strictKnownMarketplaces`) |
| `pathPattern` | regex | allowlist-only: matches the path of `file`/`directory` sources |

### 9.3 Where a plugin inside a marketplace can live

`PluginSourceSchema` (`:1062`): a relative path string (`"./foo"`, resolved against the marketplace root — the dir *containing* `.claude-plugin/`) or an object:

| `source` | fields |
|---|---|
| `npm` | `package`, `version?`, `registry?` |
| `pip` | `package`, `version?`, `registry?` (PyPI URL) |
| `url` | `url`, `ref?`, `sha?` (40-hex lowercase) |
| `github` | `repo`, `ref?`, `sha?` |
| `git-subdir` | `url`, `path` (required), `ref?`, `sha?` — sparse clone (`--filter=tree:0`), only the subdirectory materialised |

In-session surface: `/plugin` (`/plugins`, `/marketplace`) opens `PluginSettings.tsx`, with states `browse-marketplace`, `discover-plugins`, `manage-plugins`, `manage-marketplaces`, `add-marketplace`, `marketplace-list`, plus per-plugin pages for MCP servers, MCP tools, flagged plugins, failed-plugin details, and a data-cleanup confirmation (`src/commands/plugin/ManagePlugins.tsx:79-107`, `src/commands/plugin/PluginSettings.tsx:640-720`).

**AxCode:** `plugin:manifest` for both schemas, `ui:dialog` for browse/manage, `engine:cmd` for install/update/enable, a `server` route for marketplace fetches.

---

## 10. CLI subcommands that manage this area

| command | flags | source |
|---|---|---|
| `claude plugin validate <path>` | `--cowork` (hidden) | `src/main.tsx:4149` |
| `claude plugin list` | `--json`, `--available` (needs `--json`) | `:4159` |
| `claude plugin install <plugin>` (`i`) | `-s user\|project\|local` | `:4209` |
| `claude plugin uninstall <plugin>` (`remove`, `rm`) | `-s …`, `--keep-data` | `:4220` |
| `claude plugin enable <plugin>` | `-s` (default auto-detect) | `:4232` |
| `claude plugin disable [plugin]` | `-a/--all`, `-s` | `:4243` |
| `claude plugin update <plugin>` | `-s` (default user) | `:4255` |
| `claude plugin marketplace add <source>` | `--sparse <paths…>`, `--scope user\|project\|local` | `:4172` |
| `claude plugin marketplace list` | `--json` | `:4182` |
| `claude plugin marketplace remove <name>` (`rm`) | — | `:4191` |
| `claude plugin marketplace update [name]` | updates all when unnamed | `:4199` |
| `claude mcp serve` | `-d/--debug`, `--verbose` | `:3895` |
| `claude mcp add <name> <commandOrUrl> [args…]` | `-s`, `-t stdio\|sse\|http`, `-e KEY=val…`, `-H "H: v"…`, `--client-id`, `--client-secret`, `--callback-port`, `--xaa` | `src/commands/mcp/addCommand.ts:33` |
| `claude mcp remove <name>` | `-s` | `src/main.tsx:3916` |
| `claude mcp list` / `get <name>` | — | `:3924`, `:3930` |
| `claude mcp add-json <name> <json>` | `-s`, `--client-secret` | `:3936` |
| `claude mcp add-from-claude-desktop` | `-s` (Mac/WSL) | `:3945` |
| `claude mcp reset-project-choices` | — | `:3953` |
| `claude mcp xaa setup\|login\|show\|clear` | XAA / SEP-990 IdP | `src/commands/mcp/xaaIdpCommand.ts:26-244` |
| `claude agents` | `--setting-sources user,project,local` | `src/main.tsx:4278` |
| `claude auto-mode defaults\|config\|critique` | `--model` on critique | `:4289-4304` |
| `claude doctor` | — | `:4346` |
| `claude auth login\|status\|logout` | `--email`, `--sso`, `--console`, `--claudeai`, `--json`, `--text` | `:4100-4131` |
| `claude install [target]` | `--force` | `:4395` |
| `claude update` (`upgrade`) | — | `:4362` |
| `claude setup-token` | — | `:4267` |
| `claude server` | `--port`, `--host`, `--auth-token`, `--unix`, `--workspace`, `--idle-timeout`, `--max-sessions` | `:3962` |
| `claude completion <shell>` | — | `:4492` |

`mcp add` consumes `--` natively so subprocess flags pass through: `claude mcp add my-server -- my-command --some-flag arg1` (`src/commands/mcp/addCommand.ts:96`).

**AxCode:** `cli:cmd` — mirror the `plugin` and `mcp` groups verbatim in `packages/cli`; `rune:cmd` needs the same enums.

---

## 11. Settings keys this area reads

`extraKnownMarketplaces`, `strictKnownMarketplaces`, `blockedMarketplaces`, `enabledPlugins` (values `"plugin@market"` or `{id, version?, required?, config?}` — `SettingsPluginEntrySchema`, `src/utils/plugins/schemas.ts:1408`), per-scope plugin enablement (user / project / local), `env.CLAUDE_CODE_PLUGIN_CACHE_DIR`, `env.CLAUDE_CODE_PLUGIN_SEED_DIR`.

The relationship is two-way: a plugin's `settings` key merges into the cascade but only allowlisted keys survive (`:858`), with `setPluginSettingsBase` / `clearPluginSettingsBase` managing that overlay (`src/utils/plugins/pluginLoader.ts:3241`, `:3283`).

---

## 12. Terminal UI surfacing

| surface | behaviour | source |
|---|---|---|
| `/` typeahead | `name` + `argumentHint` + description; hidden when `isHidden` / `!userInvocable` | `src/types/command.ts:194` |
| source annotation | prompt commands append `(plugin)`, `(bundled)`, `(workflow)`, or `getSettingSourceName(source)` | `src/commands.ts:728-755` |
| plugin badge | `(my-plugin) description` when `pluginInfo.pluginManifest.name` exists | `src/commands.ts:738` |
| help | `/help` renders the same list | `src/commands/help/index.ts:4` |
| unknown command | `ReferenceError` listing every command and alias, sorted | `src/commands.ts:602` |
| progressive args | grey `[remaining] [args]` while typing a command with `arguments:` | `src/utils/argumentSubstitution.ts:76` |
| model-facing skill list | `- name: description - whenToUse`, budgeted truncation, bundled kept whole | `src/tools/SkillTool/prompt.ts:43-170` |
| `/skills` | dialog listing available skills | `src/commands/skills/index.ts:4` |
| `/plugin` | marketplace/plugin browser | `src/commands/plugin/index.tsx:3` |
| failures | plugin install/validate errors print with `figures.cross` and exit 1 | `src/services/plugins/pluginCliCommands.ts:66` |

**AxCode:** `ui:palette`; the `formatDescriptionWithSource` idea — appending provenance to the description — is the single highest-value port.

---

## 13. Not present

- **No typed argument schema for slash commands** — only positional/named substitution; `argument-hint` is display-only, no flag parsing, no validation.
- **No plugin install-time code execution** — no pre/postinstall scripts; hooks and MCP servers only run when a session loads and invokes them.
- **No `claude plugin search` or registry index** — discovery is marketplace-browse only.
- **No `/commands` command** listing custom commands separately — `/help` and `/skills` cover it.
- **No per-command permission gate** — `allowed-tools` only widens `alwaysAllowRules` for the invocation's shell interpolation (`src/skills/loadSkillsDir.ts:387`); the command itself is not gated.
- **No manifest signing or checksum verification** — the only integrity record is the git SHA in `installed_plugins.json`.
- **No enforced dependency version ranges** — `version` in `SettingsPluginEntrySchema` is stored, and dependency version suffixes are explicitly stripped as "permitted-but-ignored" (`DependencyRefSchema`, `src/utils/plugins/schemas.ts:1367`: "see CC-993 for the eventual version-range design").
- **No full-body token accounting at skill load** — only frontmatter tokens are estimated; the body is `contentLength`.
- **No cross-session persistence of conditional-skill activation** — `activatedConditionalSkillNames` is in-memory per session (`src/skills/loadSkillsDir.ts:829`).