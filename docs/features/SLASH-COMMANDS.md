# SLASH-COMMANDS

This document specifies everything needed for Claude Code style slash commands to work inside our composer: a user types `/`, sees built-ins, project commands, plugin commands and skills in one list with provenance, and can install a marketplace plugin from inside the app without leaving the UI. It is built from the raw research in `docs/features/raw/`: `01-claude-commands-marketplace.md` is the primary reference (the reference product's command model, file format, plugin manifest and marketplaces), `05-openclaw-skills-extensions.md` covers the `SKILL.md` variant and install flow, `08-ours-current-surface.md` is the inventory of what our tree does today, `03-claude-ux-settings.md` covers the typeahead and `#`/`!` input modes, and `02-claude-tools-permissions.md` covers the permission gate that a `` !`cmd` `` inside a command must pass. Three registers are used throughout and never mixed: **the reference** does X (sourced to the raw report), **we do** X (sourced to `08` or to a file I read in this tree), **we would** do X (a design decision, not a claim about anyone's code).

Goal state: one command registry in the engine, one wire shape, one palette. A user types `/` in the composer, the list shows every command they can run with a badge naming where it came from (`builtin`, `project`, `plugin:my-plugin`, `mcp`, `marketplace`), args interpolate the same way whether the command came from a config entry, a `commands/*.md` file on disk, or a plugin, and a `!` shell block inside a command body passes the same permission pipeline as any other shell execution. Installing a marketplace plugin writes command files into the config directory and those commands appear in the palette without a restart.

---

## What we have today

### The current slash surface

Sources: `08-ours-current-surface.md` §5 (final paragraph) and §2 (Composer table), cross-checked against the files named below.

| Command | Handled in | Source path |
| --- | --- | --- |
| `/model` | client (runs locally, never reaches the server) | `packages/app/src/composer/commands.tsx` (`slash: "model"`), parser `packages/app/src/composer/client-slash-command.ts` |
| `/preset` | client | `packages/app/src/composer/commands.tsx` (`slash: "preset"`) |
| `/connect` | client | `packages/app/src/composer/commands.tsx` (`slash: "connect"`) |
| `/reload` | client | `packages/app/src/composer/commands.tsx` (`slash: "reload"`) |
| `/agent` | client | `packages/app/src/composer/commands.tsx` (`slash: "agent"`) |
| `/new`, `/undo`, `/redo`, `/compact`, `/fork`, `/export`, `/open`, `/mcp`, `/rename` | session UI (registered as app commands with a `slash:` field) | `packages/app/src/session/commands/use-session-commands.tsx` |
| `/init`, `/review` | server (prompt commands registered by a built-in plugin) | `packages/core/src/plugin/command.ts` |
| `/automation` | server (registered only while automations are enabled) | `packages/core/src/tool/plugin/automation.ts` |
| `/goal` | server, usage `/goal <objective> \| pause \| resume \| clear` | `packages/core/src/plugin/goal.ts` |
| `/<server>:<prompt>` | server, one command per MCP prompt, arguments validated against the prompt's declared list | `packages/core/src/plugin/command.ts` (`mcpCommandName`) |
| `commands.<name>` from config | server, resolved by name at execution time | `packages/core/src/command.ts` (`Command.execute`), `packages/core/src/session/command.ts`, schema `packages/schema/src/config/command.ts` |

The wire today carries only `{ name, description? }`: `Command.Info` in `packages/schema/src/command.ts` is exactly those two fields, and `packages/server/src/handlers/command.ts` serves it as `command.list`. The renderer's suggestion type (`ComposerSuggestion` in `packages/app/src/composer/types.ts`) has `kind: "agent" | "command" | "file" | "reference" | "resource" | "skill" | "session" | "history"`, plus `trigger`, `description` and `path` — no source, no provenance, no argument hint.

Client-side parsing is a two-function module: `parseSlashCommand(text)` splits on the first whitespace and returns `{ name, input }`; `parseClientSlashCommand(options, text)` only matches entries with `type === "builtin"` **and** `arguments` truthy. Everything else is submitted as a session command: `packages/app/src/composer/submit.ts` calls `session.api.command({ sessionID, name, text })` in `sendCommand` (~line 850).

### Which gaps are actually true

| Gap | Status | Evidence |
| --- | --- | --- |
| No file-based custom commands | **True.** There is no loader for `<dir>/commands/*.md` anywhere in `packages/core`. The only custom-command source is the `commands` map in config (`packages/core/src/config/normalize.ts` line 123 decodes `input.commands`). | `08` §12 ("No server-side command authoring UI"), tree read |
| Command files are written but inert | **True, and worse than the gap above.** The marketplace installer writes `commands/<plugin>-<id>.md` into the config directory (`packages/core/src/marketplace/adapt.ts`, the `path` field of that write), and nothing loads those files. Skills installed the same way (`skills/<plugin>-<id>/SKILL.md`) *are* loaded, because skill discovery walks directories. | `packages/core/src/marketplace/adapt.ts`, `packages/core/src/skill.ts` |
| No namespacing | **Partly true.** MCP prompts are namespaced `server:prompt` with non-alphanumerics sanitised to `_`; config commands, plugin-free, and there is no plugin prefix and no subdirectory namespace. | `packages/core/src/plugin/command.ts` (`sanitize`) |
| No provenance | **True.** `Command.Info` has no source field; the composer shows `description` only. | `packages/schema/src/command.ts`, `packages/app/src/composer/types.ts` |
| No install UI | **True for the renderer, uncertain in part.** `08` §4 records marketplace `preview/install/update/remove` as working engine + CLI (`packages/core/src/marketplace/{adapt,catalog,install,scan}.ts`, `packages/cli/src/commands/handlers/marketplace/*`) and §12 states there is no browsable plugin store in the renderer. `08` does not name a renderer marketplace page; the settings Extensions page (`packages/app/src/settings/extension-load.tsx`) is for plugin loading, not marketplace install. **Marked uncertain:** whether any renderer surface calls `marketplace.*` at all was not established. |
| No argument interpolation | **True except one hard-coded case.** `append()` in `packages/core/src/plugin/command.ts` does `template.includes("$ARGUMENTS") ? replaceAll("$ARGUMENTS", value) : template + "\n\n" + value` for `/init` and `/review` only. There is no `$1`, no `$ARGUMENTS[n]`, no named args, no `argument-hint`. Config commands (`commands.<name>.template`) never substitute anything. | `packages/core/src/plugin/command.ts` |
| No `!` shell interpolation in command bodies | **True.** Nothing escapes command bodies into a shell. | tree read; `08` §7 has the permission pipeline but no command-body path |
| No `SKILL.md` accepted as a command | **Partly true.** Skills load as skills (`packages/core/src/skill.ts`), and a skill can be attached to a prompt, but a skill is not a slash command and does not appear in the composer's command list. | `08` §5 |

The unknown-command path today: `Command.execute` returns `Command.NotFoundError` with message `Command not found: <name>` (`packages/core/src/command.ts`), the client surfaces it through `notify.failed("command", error)` in `packages/app/src/composer/submit.ts`.

---

## The command model

Everything in this section is **the reference** (`01` §1, §3) unless marked otherwise.

### Kinds

Three kinds share one struct (`01` §1, from `src/types/command.ts`):

| kind | What it is | Our equivalent |
| --- | --- | --- |
| `prompt` | expands into prompt text for the model: skills, custom slash commands, plugin commands, bundled skills, MCP prompts | already exists: a `Command.Definition.execute` that calls `ctx.session.prompt(...)` |
| `local` | async fn returning `{type:'text'} \| {type:'compact'} \| {type:'skip'}` — side-effectful, no JSX | our client builtins (`/model`, `/reload`) plus app commands; no return union needed |
| `local-jsx` | renders a terminal UI node (pickers, dialogs) | our app commands that open a dialog (`/export`, `/fork`); in the renderer this is simply "runs client-side and may open UI" |

### Fields

`CommandBase` (`01` §1) — the full field list, with what it means for us:

| Field | Reference meaning | Our target |
| --- | --- | --- |
| `name` | command string without `/` | same |
| `description` | one-line help | already present (`optional`) |
| `aliases` | alternate names (`/reset` → `clear`) | new; resolve in one lookup map |
| `argumentHint` | grey hint after the name in typeahead (`<path>`, `[on\|off]`) | new; render-only |
| `isEnabled()` | runtime gate (feature flag, env, platform) | map onto `Flag.enabled` (`packages/core/src/flag.ts`) |
| `isHidden` | hidden from typeahead and help, still invokable | new; derived from `user-invocable` |
| `availability[]` | auth gating (`claude-ai` \| `console`) | not applicable; we would use provider/credential presence if ever needed |
| `whenToUse` | long "use this when…" text shown to the model | new; needed for the model-facing skill listing |
| `version` | skill version | new; carried through from frontmatter |
| `disableModelInvocation` | model may not call it, user may | new; matters once skills are callable by the model |
| `userInvocable` | `false` → hidden from `/` (`isHidden = !userInvocable`) | new |
| `loadedFrom` | `commands_DEPRECATED \| skills \| plugin \| managed \| bundled \| mcp` | new; this is the provenance axis for the badge |
| `source` | `policySettings \| userSettings \| projectSettings \| builtin \| mcp \| plugin \| bundled` | new; the second provenance axis (where in the settings cascade) |
| `kind` | `'workflow'` — badges it in autocomplete | optional; we would badge plugin/marketplace instead |
| `immediate` | bypass the queue, run now | defer: our queue lives in `packages/core/src/session/inbox.ts` |
| `isSensitive` | redact args from history | new; our prompt history is `packages/app/src/composer/history/store.ts` |
| `userFacingName()` | display-name override (plugin prefix stripping) | new; needed so `/my-plugin:deploy` can render as `deploy` with a badge |

`PromptCommand` adds (`01` §1): `allowedTools[]`, `model`, `argNames[]`, `hooks`, `skillRoot`, `context: 'inline'|'fork'`, `agent`, `effort`, `paths[]`, `progressMessage`, `contentLength`, `pluginInfo`.

### Assembly order and precedence

`getCommands(cwd)` merges in this order (`01` §3, `loadAllCommands`, `src/commands.ts:449`), first listed = lowest precedence:

1. bundled skills
2. built-in plugin skills
3. disk skills (`~/.claude/skills`, `<proj>/.claude/skills`, managed, `--add-dir`)
4. workflow commands
5. plugin commands
6. plugin skills
7. `COMMANDS()` — **built-ins last**

Dynamic (file-triggered) skills are inserted **before** the built-ins. Filters run in order `meetsAvailabilityRequirement` → `isCommandEnabled` and are re-evaluated on every call (so a `/login` that changes auth takes effect immediately); only disk loads are memoized.

Note the direction: this is a merge where later entries shadow earlier ones by name, and built-ins sit last — so a bundled command wins a name collision against a plugin command. Our current registry is a flat `Map<string, Definition>` where `add` overwrites (`packages/core/src/command.ts`), which gives the same "last writer wins" semantics but with no defined load order.

**We would** define one explicit order and document it once, highest precedence last:
`bundled` → `config commands.<name>` → `disk (user)` → `disk (project)` → `plugin` → `mcp` → `builtin`. Rationale: our built-ins are few and stable, and users expect their own `/review` to override a bundled one, which is the opposite of the reference's choice. This is a deliberate divergence and must be stated in the registry comment.

### Cache invalidation

The reference has two levels (`01` §3): `clearCommandMemoizationCaches()` (`src/commands.ts:523`) drops the memo of the disk load; `clearCommandsCache()` (`src/commands.ts:534`) additionally clears plugin caches and the skill-search index. Filters are never cached.

**We do** already have a generation-based reload: `State.create` with `reload`/`transform` and a `Command.Event.Updated` bus event (`packages/core/src/command.ts`), and `packages/core/src/plugin/command.ts` calls `ctx.command.reload()` whenever MCP prompts change. The renderer refreshes because `command.updated` is an ephemeral event in the schema (`packages/schema/src/command.ts`).

**We would** key the disk loader on a `{ root, mtimeMs, size }` stat cache and reload on `Config.Event.Updated` plus the marketplace install event, so an install appears without an app restart. One cache object, one invalidation point.

### Unknown command

The reference throws `ReferenceError` listing every command and alias (`01` §3, `src/commands.ts:704`).

**We do** return a typed `Command.NotFoundError`, surfaced as a toast. **We would** keep the typed error but add the closest matches: the server returns `{ command, message, suggestions }` so the composer can render "unknown command, did you mean /review?" rather than only a message.

---

## Custom commands on disk

All of this section is **the reference** (`01` §4, §5) unless marked.

### File layout and name derivation

| Shape | Accepted in | Name derived |
| --- | --- | --- |
| `<dir>/<name>.md` | `commands/` | filename; subdirectories become `:` namespaces |
| `<dir>/<name>/SKILL.md` | `commands/` **and** `skills/` | parent directory name |

`skills/` accepts **only** the directory form — a bare `.md` in `~/.claude/skills` is ignored. `commands/` accepts both; a directory containing `SKILL.md` contributes only that file, named after the directory. Legacy `commands/` entries load as `loadedFrom: 'commands_DEPRECATED'` with `user-invocable` defaulting to true.

### Directory search order

| Scope | Path |
| --- | --- |
| managed / policy | `<managed>/.claude/{skills,commands}` |
| user | `~/.claude/{skills,commands}` |
| project | `<dir>/.claude/{skills,commands}` for cwd **and every parent up to the git root**, stopping at `$HOME` |
| additional | `<--add-dir>/.claude/{skills,commands}` |
| plugin | `<plugin>/skills`, `<plugin>/commands` |

The upward walk stops at the nearest `.git` (or `$HOME` outside a repo) so `~/projects/.claude` does not leak into `~/projects/repo`, with a widened boundary for nested/submodule repos. A worktree falls back to the main repo's `.claude/<subdir>` only when the worktree lacks one.

Collision precedence inside the disk tier: **managed > user > project**, because files concatenate in that order. Physical duplicates are removed by `realpath` / `dev:ino`.

Discovery uses ripgrep `--files --hidden --follow --no-ignore --glob *.md` with a 3 s timeout (or a native walk under a flag); symlinks followed, cycles detected by inode.

### Frontmatter keys

YAML between `---` fences, with a retry pass that quotes YAML-special values so globs like `**/*.{ts,tsx}` parse. `01` §4.3 lists **17** keys (the brief said 16; the table in `01` has 17 rows, listed here in full):

| Key | Type | Meaning |
| --- | --- | --- |
| `name` | string | display-name override |
| `description` | string | help text; falls back to the first non-empty body line, header stripped, truncated at 100 chars |
| `allowed-tools` | string or list | tools permitted while it runs; `*` = all; absent = none |
| `argument-hint` | string | grey typeahead hint |
| `arguments` | string or list | named args → `$name` placeholders |
| `when_to_use` | string | appended after the description in the model-facing listing |
| `version` | string | skill version |
| `model` | string | model alias/name; `inherit` = parent model |
| `effort` | `low\|medium\|high\|max` or int | thinking effort |
| `disable-model-invocation` | bool | model may not call it |
| `user-invocable` | bool, default true | false hides it from `/` |
| `hide-from-slash-command-tool` | string-bool | legacy visibility switch |
| `hooks` | HooksSettings | hooks registered for the duration of the invocation |
| `context` | `inline\|fork` | `fork` runs in a sub-agent with its own context |
| `agent` | string | agent type used with `context: fork` |
| `paths` | string / list | gitignore globs; visible only after a matching file is touched |
| `shell` | `bash\|powershell` | shell for `!`-blocks in this file only |

The minimal documented shape:

```markdown
---
name: <skill-name>
description: <what the skill does and when to use it>
---

<instruction body>
```

### Argument interpolation

`substituteArguments` (`01` §4.4):

| Token | Expansion |
| --- | --- |
| `$ARGUMENTS` | full raw argument string |
| `$ARGUMENTS[0]`, `$ARGUMENTS[1]` … | positional, shell-quote parsed |
| `$0`, `$1` … | shorthand positional (numeric `arguments` entries are rejected to avoid the clash) |
| `$name` | named argument declared in `arguments:`, mapped positionally |

No placeholder and args supplied → `\n\nARGUMENTS: <args>` appended. Quoted args survive shell-quote parsing; a parse failure degrades to whitespace split. While typing, `generateProgressiveArgumentHint` renders the remaining `[arg2] [arg3]`.

### Bash interpolation and its permission gate

Executed before the body reaches the model (`01` §4.5; permission pipeline described in `02` §2.3):

~~~markdown
Inline:  !`git rev-parse --abbrev-ref HEAD`
Block:   ```!
         git log --oneline -5
         ```
~~~

- The inline pattern requires whitespace or line start before `!`, so inline code and `$!` do not match.
- **Every command passes `hasPermissionsToUseTool` before execution.** Denial throws `MalformedCommandError` and the invocation fails outright — the command does not run partially.
- Output replacement uses a function replacer, so `$&` / `$$` inside shell output cannot corrupt the prompt.
- stderr is preserved: block `[stderr]\n…`, inline `[stderr: …]`.
- `shell: powershell` routes to the PowerShell tool only when the session enables it; frontmatter cannot override the reader's opt-out.
- MCP-sourced skills never execute `!`-blocks — remote content is untrusted.
- Body variables: `${CLAUDE_SKILL_DIR}` (backslashes normalised on Windows) and `${CLAUDE_SESSION_ID}`.

The gate itself, from `02`: rules are `ToolName` or `ToolName(content)` (`Bash`, `Bash(npm install)`, `Bash(git *)`); the ordered decision pipeline is deny → whole-tool ask → tool-specific `checkPermissions` → content ask → safety check (protected paths) → bypass allow, with a `decisionReason` on every decision. Settings merge lowest to highest: `userSettings`, `projectSettings`, `localSettings`, `flagSettings`, `policySettings`.

**We do** have the same pipeline shape: ordered `{ action, resource, effect: allow|deny|ask }` rules in `packages/schema/src/permission.ts`, evaluated in `packages/core/src/permission/policy.ts`, with shell parse/scan in `packages/core/src/shell/permissions.ts`. A command-body shell block must go through that, not around it.

### Namespacing

`commands/deploy/staging.md` → `/deploy:staging`. Plugin files prefix the plugin name: `/my-plugin:deploy:staging`, or `/my-plugin:about` for a top-level file.

### The `SKILL.md` variant

A skill **is** a `prompt` command; the difference is provenance and audience. `loadedFrom: 'skills'|'bundled'|'plugin'` puts it in the model-facing skill listing. Two filters decide that:

- `getSkillToolCommands` — everything the model may invoke: type `prompt`, not `disableModelInvocation`, not `builtin`, and loaded from `bundled`/`skills`/`commands_DEPRECATED` **or** carrying a user description **or** `whenToUse`.
- `getSlashCommandToolSkills` — stricter: description or `whenToUse`, and `loadedFrom ∈ {skills, plugin, bundled}` **or** `disableModelInvocation`.

Injection cost is frontmatter only: `name + description + whenToUse` are token-counted at load; the body is read at invocation, prefixed with `Base directory for this skill: <dir>` so bundled reference files can be read. Conditional skills (`paths:` present) are held out until a matching file is touched; `activateConditionalSkillsForPaths` matches with gitignore semantics, `discoverSkillDirsForPaths` walks up from the touched file, and deeper directories win name collisions.

**We do** load skills from directories (`packages/core/src/skill.ts`, discovery in `packages/core/src/skill/discovery.ts`) and expose them as `skill://<id>/<file>`. **The gap is the join:** nothing today turns a skill into a composer command. **We would** register each eligible skill as a `prompt` command whose execution attaches the skill and whose body is read at invocation, not at load — reusing the skill record rather than duplicating it.

---

## Provenance in the UI

**The reference** (`01` §12):

- The typeahead row is `name` + `argumentHint` + description; hidden when `isHidden` or `!userInvocable`.
- Prompt commands append the source to the description: `(plugin)`, `(bundled)`, `(workflow)`, or the settings-source name.
- A plugin command renders `(my-plugin) description` when `pluginInfo.pluginManifest.name` exists.
- `/help` renders the same list; `/skills` is a dialog listing available skills; `/plugin` is the marketplace browser.
- Unknown command: `ReferenceError` listing every command and alias, sorted.
- Progressive args: grey `[remaining] [args]` while typing a command that declares `arguments:`.
- The model-facing list is `- <name>: <description> - <whenToUse>`, budgeted; non-bundled descriptions truncate, bundled skills keep full text.

`01` §12 closes with the judgement that matters most: "the `formatDescriptionWithSource` idea — appending provenance to the description — is the single highest-value port."

**We do** not have this: `Command.Info` is `{name, description?}` and `ComposerSuggestion` has no source field.

**We would** extend `Command.Info` to carry `source` and `plugin`, and render provenance as a right-aligned badge on the suggestion row rather than as parenthesised text inside the description — the renderer has room for a badge and parenthetical text breaks the truncation and search behaviour of the existing list. Concretely:

| Badge | Shown for |
| --- | --- |
| `builtin` | our bundled commands |
| `project` / `user` | disk commands, by which root they came from |
| `<plugin-name>` | plugin commands |
| `<server>` | MCP prompts |
| `marketplace:<source>` | anything installed through the marketplace |

Two more pieces port cleanly: the argument hint as grey text after the name (the list already renders a `description` line and a keybind, so a third short slot exists), and "unknown command → nearest matches".

Rendering lives in the suggestion list component inside `packages/app/src/composer/editor/editor.tsx` (the `items: ComposerSuggestion[]` list, ~line 1289) and in the command palette at `packages/app/src/shell/commands/palette.ts`.

---

## Plugin commands and marketplaces

### Manifest fields that matter for commands

`plugin.json` (`01` §8.2), the fields a command cares about:

| Key | Shape | Meaning |
| --- | --- | --- |
| `name` | kebab-case, no spaces | identifier used for namespacing |
| `version` | semver | |
| `description` | string | shown in the plugin browser |
| `commands` | path / path[] / `{ "<name>": { source\|content, description?, argumentHint?, model?, allowedTools? } }` | extra commands beyond `commands/`; a mapping key becomes the command name (`/plugin:about`) |
| `skills` | path / path[] | extra skill directories |
| `agents` | path / path[] | extra agent files |
| `dependencies` | `("plugin" \| "plugin@market" \| {name, marketplace?})[]` | bare names resolve against the declaring plugin's marketplace |
| `userConfig` | option definitions | prompts for `${user_config.X}`, substituted into the body **and** into `allowed-tools`; sensitive values resolve to a placeholder so secrets never enter the prompt |
| `hooks` | path / HooksSettings / array | **additional** hooks; `hooks/hooks.json` always loads |

`${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}`, `${CLAUDE_SKILL_DIR}`, `${user_config.X}` are substituted before parsing. A component directory (`commands/`, `agents/`, `skills/`, `output-styles/`) is auto-detected only when the manifest does not declare that key. Unknown top-level fields are stripped so a future field never bricks a plugin.

### Install state files

| File | Shape |
| --- | --- |
| `~/.claude/plugins/installed_plugins.json` v1 | `{version:1, plugins:{id: {version, installedAt, installPath, gitCommitSha?}}}` |
| same, v2 | `{version:2, plugins:{id: [{scope, projectPath?, installPath, version?, …}]}}` — one entry per scope; readers accept v1 or v2 |
| `~/.claude/plugins/known_marketplaces.json` | `{ "<name>": {source, installLocation, lastUpdated, autoUpdate?} }` |

`PluginScope` is `managed|user|project|local`; `--settings`/flag-scope installs are session-only and never persisted. Directories: `CLAUDE_CODE_PLUGIN_CACHE_DIR` else `~/.claude/plugins`, laid out as `marketplaces/<name>/`, `cache/<marketplace>/<plugin>/<version>/`, `data/<plugin-id>/`; `CLAUDE_CODE_PLUGIN_SEED_DIR` layers read-only pre-baked copies.

### `marketplace.json`

Top level: `name` (`inline` and `builtin` reserved), `owner` (**required**), `plugins[]`, `forceRemoveDeletedPlugins`, `metadata.{pluginRoot,version,description}`, `allowCrossMarketplaceDependenciesOn` (no transitive trust).

Entry: `name` (must match the plugin name), `source` (`"./relative/path"` or a source object), `category`, `tags[]`, `strict` (default true — require `.claude-plugin/plugin.json`; false lets the entry itself be the manifest), plus any partial `plugin.json` key. Declaring both a `plugin.json` and marketplace-side component definitions is rejected.

### Source kinds

Marketplace source: `url` (`url`, `headers?`), `github` (`repo`, `ref?`, `path?`, `sparsePaths?` — sparse checkout for monorepos), `git` (`url`, `ref?`, `path?`, `sparsePaths?`), `npm` (`package`), `file` (`path` to a `marketplace.json`), `directory` (`path` containing `.claude-plugin/marketplace.json`), `settings` (inline marketplace in settings), plus `hostPattern` / `pathPattern` which are allowlist-only.

Plugin source inside a marketplace: a relative path string, or `npm` (`package`, `version?`, `registry?`), `pip`, `url` (`url`, `ref?`, `sha?` 40-hex), `github`, `git-subdir` (`url`, `path` required, `ref?`, `sha?` — `--filter=tree:0` sparse clone, only the subdirectory materialised).

### Install → enable → namespaced commands

1. `claude plugin marketplace add <source>` registers the catalog; `marketplace list/update` maintain the clone in `marketplaces/<name>/`.
2. `claude plugin install <plugin> -s user|project|local` resolves the entry, materialises it into `cache/<marketplace>/<plugin>/<version>/`, and writes `installed_plugins.json`.
3. `enable`/`disable` write per-scope enablement; without an explicit scope they auto-detect the most specific scope for the current project.
4. Loading prefixes every command with the plugin name, so the palette gains `/<plugin>:<command>` and `/<plugin>:<dir>:<command>`, each carrying `pluginInfo` for the badge.
5. `/reload-plugins` activates pending changes in-session; a plugin **update** prints "restart required to apply".

### Trust and pinning

- Trusted: the official catalog and bundled plugins. Arbitrary sources (npm, `npm-pack:`, git, local path/archive, marketplace) warn and confirm; non-interactive requires `--force`.
- `--force` confirms the source and overwrites the target; it does **not** bypass the install policy or remaining safety checks.
- `--pin` pins the resolved npm version; unversioned installs stay unversioned so updates follow releases.
- `--no-enable` installs and records without touching enablement.
- `--accept-capabilities` is capability consent for local/unverified sources.
- `--acknowledge-install-policy-warning` is the non-interactive approval of policy warnings; `block` cannot be overridden by `--force`.
- Policy gates: plugin-only restrictions for skills/agents, strict/blocked marketplace lists, a plugin blocklist, managed plugins that cannot be disabled, and an official-name impersonation guard (reserved names must come from `github.com/anthropics/*`; non-ASCII names blocked).
- **No manifest signing or checksum verification** — the only integrity record is the git SHA in `installed_plugins.json`.
- **No enforced dependency version ranges** — a dependency's version suffix is stored and ignored.

### Update path

`updatePluginCli(plugin, scope)` (`01` §8.6) re-resolves the catalog entry and re-materialises; `plugin check` reports what moved. Enablement and `data/<plugin-id>/` (that is `${CLAUDE_PLUGIN_DATA}`) survive updates; the data directory is removed on last-scope uninstall unless `--keep-data`.

**We do** have most of the plumbing: `packages/core/src/marketplace.ts` with `{adapt,catalog,install,scan}.ts`, `packages/schema/src/marketplace.ts` (`Kind = skill|command|agent|hook|mcp`, `Scope = global|project`, an install lock with `files`, `mcp`, `at`), CLI `marketplace list/search/preview/install/update/remove/status` (`packages/cli/src/commands/handlers/marketplace/*`), and `packages/server/src/handlers/marketplace.ts`.

**What is missing for commands specifically:** `adapt.ts` writes command files with only `description` in frontmatter and flattens the id (`commands/<plugin>-<id>.md`, slashes replaced with dashes) — so namespacing by `:` is lost and nothing loads the file anyway. **We would** change the target to `commands/<plugin>/<id>.md` (preserving the directory shape that becomes the `:` namespace), write the full frontmatter (`name`, `description`, `argument-hint` when present), and record the marketplace source and plugin name in `metadata` exactly as `adapt.ts` already does for skills (`metadata: { marketplace, plugin, version }`) — which is also what the provenance badge reads.

---

## Our implementation plan

Ordered by dependency. Every path is real in this tree; every step names the Rune counterpart.

### 1. Shared contract — the wire shape

- **`packages/schema/src/command.ts`** — grow `Command.Info` from `{ name, description? }` to `{ name, description?, kind, source, plugin?, argumentHint?, aliases?, hidden, loadedFrom? }`. `kind: "prompt" | "local" | "local-jsx"`; `source: "builtin" | "config" | "user" | "project" | "plugin" | "mcp" | "marketplace"`; `aliases` and `argumentHint` are display-and-dispatch only. Follow the schema package rules (`Schema.Literals` for closed sets, same-name interfaces, `optional(...)` for optional props).
- **`packages/core/src/command.ts`** — the `Info.make` projection at the `State.create` site must forward the new fields; `Definition` gains `aliases`, `argumentHint`, `source`, `kind`, `plugin`, and the lookup must resolve aliases (`state.get(name)` → name, then alias map).
- This one change reaches both shells for free: the server already serves `command.list` (`packages/server/src/handlers/command.ts`) and the event is already published as `command.updated`.

### 2. Config keys

- **`packages/schema/src/config/command.ts`** — `ConfigCommand.Info` today is `{ template, description?, agent?, model?, subagent?, subtask? }`. Add `argument-hint`, `aliases` (string or list), `allowed-tools`, `user-invocable`, `disable-model-invocation`, `context`, `paths`. Keep `subtask` as the deprecated alias it already is.
- **`packages/schema/src/config/marketplace.ts`** — no new key needed for commands; confirm `scope` covers where command files land.
- **`packages/core/src/config/normalize.ts`** — line 123 already decodes `input.commands`; the new fields flow through the same decode.

### 3. The disk loader (the core of the work)

New directory **`packages/core/src/command/`**, matching the existing `marketplace/` and `skill/` shape:

- `discovery.ts` — walk the roots in order, `ripgrep --files` style through the existing ripgrep wrapper (`packages/core/src/ripgrep.ts`) with a bounded timeout, stop the upward walk at the git root, dedupe by realpath. Roots: `<config dir>/commands`, `<project>/.axcode/commands`, every `<--add-dir>`, and `<plugin>/commands`.
- `frontmatter.ts` — reuse `ConfigMarkdown.parseOption` (`packages/core/src/config/markdown.ts`, already used by `packages/core/src/marketplace/scan.ts`) rather than a second YAML path. Validate into a schema, drop the file with a logged reason when it fails (never throw).
- `name.ts` — directory name → `:` namespace, plugin prefix, collision rule.
- `substitute.ts` — `$ARGUMENTS`, `$ARGUMENTS[n]`, `$0`/`$1`, `$name`, the `\n\nARGUMENTS: …` fallback, shell-quote parse with whitespace fallback, and the progressive hint. Pure functions; no I/O.
- `shell.ts` — `!`-block extraction (inline + fenced), execution through the existing shell tool path, and the permission check in step 4.

- **`packages/core/src/plugin/command.ts`** — register the loaded disk commands through the same `ctx.command.transform` the built-ins already use, in the documented precedence order, and reload them when the config reloads. This file is the single registration point today (`editor.add` for `init`, `review`, MCP prompts), so it is the right place and avoids a second registry.

### 4. Bash interpolation and the permission gate

- **`packages/core/src/command/shell.ts`** calls the same check the tools use: `packages/core/src/permission.ts` with policy from `packages/core/src/permission/policy.ts`, action `shell`, resource being the parsed command (`packages/core/src/shell/parse.ts`, `shell/permissions.ts`). A `deny` fails the invocation; an `ask` raises the normal permission dock (`packages/app/src/session/requests/session-permission-dock.tsx`) rather than running inline — a command body must never be a way to approve by typing.
- Execution itself reuses `packages/core/src/shell.ts` (or the persistent PTY for long blocks). Substitution of `${CLAUDE_SKILL_DIR}`, `${CLAUDE_SESSION_ID}`, `${CLAUDE_PLUGIN_ROOT}`, `${user_config.X}` belongs here.

### 5. Plugin manifest and loader

- **`packages/plugin/src/effect/command.ts`** — the registration API a plugin uses; ensure it accepts `aliases`, `argumentHint`, `kind` and a `plugin` identity so the command carries provenance.
- **`packages/core/src/marketplace/adapt.ts`** — command files get the directory namespace (`commands/<plugin>/<id>.md`), the full frontmatter, and `metadata: { marketplace, plugin, version }` (the pattern already in the skill branch).
- **`packages/core/src/marketplace/install.ts`** — after writing files, publish `command.updated` so the palette refreshes; the install lock (`Marketplace.Installed`, already storing `files`) then records what is running.
- **`packages/core/src/marketplace/scan.ts`** — already reads `commands/*.md` with `allowed-tools: Read, Grep` style frontmatter (see `packages/core/src/marketplace.test.ts` line 40); keep it the scanner and let `adapt` decide targets.
- **`packages/core/src/marketplace.ts`** — the fail-closed rule stays: hooks are never installed because they run command lines on every tool call. Commands are markdown and safe; `!` blocks inside them are not, which is why step 4 must exist before any plugin command file is loaded.

### 6. Composer parse and submit

- **`packages/app/src/composer/client-slash-command.ts`** — `parseSlashCommand` already splits name and input; keep it and add the `:`-aware name so `my-plugin:deploy:staging` parses whole. `parseClientSlashCommand` currently requires `type === "builtin" && option.arguments` — that flag is also being used to mean "accepts args", so separate the two concepts: `runsLocally` and `takesArguments`.
- **`packages/app/src/composer/submit.ts`** — `sendCommand` (~line 850) already sends `{ name, text }` through `session.api.command`. No change needed for args; the server substitutes. The `notify.failed("command", …)` path stays the error surface.
- **`packages/app/src/composer/commands.tsx`** — the `slash:` field on client commands stays; add `argumentHint` where a client command takes input.

### 7. Palette and typeahead

- **`packages/app/src/composer/suggestions/machine.ts`** — the command popover is `popover.type === "command-menu"` with a query; the filter is fed by `popover.filter`. Add a source filter dimension (e.g. typing `/plugin:` narrows) without changing the event union shape.
- **`packages/app/src/composer/editor/editor.tsx`** — the suggestion list (~line 1289, `items: ComposerSuggestion[]`) renders label, description and keybind; add the provenance badge and the argument hint to the row.
- **`packages/app/src/composer/types.ts`** — `ComposerSuggestion` gains `source`, `plugin`, `argumentHint`.
- **`packages/app/src/shell/commands/palette.ts`** — the palette uses the same suggestions; provenance shows there too, from the same field.
- i18n: badge labels and empty states go through `language.t`; add English source keys only.

### 8. Rune

- **`rune/features/composer-input/`** — the composer input and its popover; the slash popover must read the same `command.list` payload and render the same badge.
- **`rune/crates/opencode-plugin-spec`** — the plugin spec contract (`contract.json`, checked by `scripts/tables-check.sh`) needs the command fields if plugins declare commands.
- **`rune/docs/parity.md`** — a row for "slash command palette with provenance" and "marketplace install from the app", marked behind until the Rune build ran.

### What must be shared in the engine

Everything that decides *what a command is* and *what it expands to* lives in core, so both shells get it for free:

1. The registry and its precedence order (`packages/core/src/command.ts` + `command/discovery.ts`).
2. Frontmatter parsing and validation (`command/frontmatter.ts` over `config/markdown.ts`).
3. Argument and bash substitution (`command/substitute.ts`, `command/shell.ts`), including the permission gate.
4. The wire shape (`packages/schema/src/command.ts`), which the Rune shell consumes through the HTTP API exactly as the web renderer does.

The renderer only decides how a row looks and where the popover opens. No client may implement its own substitution, or the two shells will disagree about `$ARGUMENTS`.

---

## Test cases

Twelve to twenty acceptance checks a human can run against the app. Each states what must be true; none prescribes an implementation.

1. **Empty palette.** Focus the composer, type `/`. The list opens with the built-in commands (`/model`, `/reload`, `/new`, `/compact`, `/init`, `/review`), each with a badge naming its source.
2. **Project command appears.** Add `.axcode/commands/hello.md` with `description: say hello` and the body `Say hello in five words`. Reopen the palette: `/hello` is listed, badged `project`, and invoking it sends the body as a prompt.
3. **User command appears.** Put the same file under the global config `commands/` directory. It is listed, badged `user`, and both are visible when a project file of the same name also exists.
4. **Namespace.** Add `commands/deploy/staging.md`. The palette shows `/deploy:staging`; typing `/deploy` filters to it.
5. **Argument interpolation.** A command whose body contains `Fix $ARGUMENTS`. Typing `/fix the login button` sends `Fix the login button`.
6. **Positional args.** A command with body `Compare $1 with $2`. Typing `/compare left right` sends `Compare left with right`. A quoted argument containing a space stays one argument.
7. **Named args.** A command with `arguments: [file, reason]` and body `Change $file because $reason`. Typing `/x index.ts tests fail` interpolates both.
8. **No placeholder.** A command with no `$ARGUMENTS` invoked with trailing text appends the text after the body rather than dropping it.
9. **Progressive hint.** Typing a command that declares two arguments shows the remaining hints in grey as each argument is typed.
10. **Unknown command.** Typing `/definitelynotacommand` and submitting shows a single error naming the command, not a silent prompt; the composer text is restored so it can be edited.
11. **Bash interpolation runs.** A command with inline `!`echo hi`` invoked in a session whose permission rules allow `shell(echo *)` expands to `hi` in the prompt.
12. **Permission denial fails the invocation.** The same command under a session where `shell` is denied: the invocation fails with a permission error, the prompt is not sent, and nothing is executed. No partial body reaches the model.
13. **Ask, not allow.** The same command where the rule is `ask`: a permission dock appears before execution, and denying it fails the invocation.
14. **Plugin install from inside the app.** From the app's marketplace surface, preview and install a plugin that ships `commands/about.md`. The commands `/<plugin>:about` appear in the palette without an app restart, badged `marketplace:<source>`.
15. **Installed file layout.** After that install, the config directory contains `commands/<plugin>/about.md` with `metadata: { marketplace, plugin }` in its frontmatter — the namespace survives on disk.
16. **Disabled plugin hides its commands.** Disable the plugin and reopen the palette: the command is gone, and invoking it anyway reports an unknown command rather than running.
17. **Uninstall removes the commands.** Uninstall the plugin: the command files are gone, the palette no longer lists them, and no stale entry survives a reload.
18. **Project vs user collision.** A user command and a project command with the same name: the precedence documented in the registry wins, both are visibly badged, and the badge is the only thing distinguishing them.
19. **Skill as command.** A skill present in `.axcode/skills/<name>/SKILL.md` appears as `/<name>` badged `project`, and invoking it attaches the skill rather than pasting the body as text.
20. **MCP prompt unchanged.** An MCP server exposing a prompt still produces `/<server>:<prompt>`, still validates required arguments, and now carries a `<server>` badge.

---

## Open questions

Taken from what the raws do not settle, in the order they would change the design.

1. **Precedence direction.** The reference puts built-ins last, so bundled wins over a user's file. `01` §3 documents that order but not the reasoning. Do we match it, or do we put user and project files above built-ins? This decision belongs in one comment in the registry and changes test 18.
2. **`!` blocks and the queue.** `01` §4.5 establishes that a denied `!` command throws `MalformedCommandError` and the invocation fails. It does not say what happens when the session is busy and the command would queue — `02` notes background contexts "cannot prompt: `shouldAvoidPermissionPrompts` auto-denies". Whether a queued command's shell block auto-denies or waits for the dock is not established by the research.
3. **Renderer marketplace surface.** `08` establishes a working marketplace engine and CLI and states there is no browsable plugin store in the renderer, but does not establish whether any renderer page calls `marketplace.*`. Whether section 6 is "add an install button" or "build the browse UI" is unresolved, and it changes the size of the plan substantially.
4. **Whether config commands and disk commands are one thing.** We already have `commands.<name>.{template,agent,model,subagent}` resolved server-side. The reference has only files. Keeping both means two sources with overlapping fields and a precedence question inside the config tier; merging them (config entry → synthetic file) removes the duplication but breaks existing configs on the first write.
5. **`context: fork` and subagents.** `01` §4.3 lists `context: inline|fork` with `agent`, and our engine has subagent jobs (`packages/core/src/session/subagent-job.ts`) and `Command.Definition` has a `subagent` flag. The reference's exact semantics for a forked command (whether the parent sees the result, how the transcript is attached) are described only in one table row; not established by the research.
6. **Bundled-skill budget.** The reference counts only frontmatter tokens at load. `05` documents a full budget ladder for its `<available_skills>` catalog (150 skills, 18 000 chars, then truncation). Which of these applies to *commands* in a renderer with a searchable list — where the list is not in the prompt at all — is a design question neither report answers.
7. **Instruction-file discovery vs our instruction loader.** `08` §5 records that we discover `AGENTS.md` by walking up and use `CLAUDE.md` as a fallback, with extra paths from `instructions`. The reference's command discovery stops at the git root and has a worktree fallback; whether our command walk must reuse the same stop boundary as `packages/core/src/instruction-discovery.ts` (so both agree about which directory is "the project") is not established, and disagreement would show as commands appearing in one surface and not the other.
8. **Marketplace pinning and integrity.** The reference has no manifest signing, only a git SHA. Our installer has a lock with file lists and byte counts but `01` gives no checksum convention to adopt. Whether we add digests (as `05` does for skill installs with `.clawhub/lock.json` and a tree digest) is unresolved.