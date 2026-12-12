# Claude Code — tool surface, permissions, hooks, MCP, and model-facing machinery

Source read: `D:\apps\Jewish-Code\features\claude-code-main` (1906 files, ~31 MB, 1332 `.ts` + 552 `.tsx`).
This is a decompiled/exported TypeScript tree, not the public repo, so some modules named by the registry are absent (see **Not present**). Everything below is taken from the source; inference from a comment or schema is marked as such.

AxCode destinations refer to `D:\apps\Jewish-Code\opencode-app\packages\{core,server,cli,protocol,schema,desktop,app}`.

---

## 0. Orientation

| Layer | File | Notes |
|---|---|---|
| Tool contract | `src/Tool.ts:362` | `Tool<Input, Output, P>` — every capability the model sees is an object of this shape |
| Tool factory | `src/Tool.ts:783` | `buildTool()`; fills defaults from `TOOL_DEFAULTS` (fail-closed: `isConcurrencySafe`/`isReadOnly` default **false**, `checkPermissions` defaults to allow) |
| Tool registry | `src/tools.ts:193` | `getAllBaseTools()` — authoritative list of everything that can exist |
| Tool filtering | `src/tools.ts:271`, `src/tools.ts:345` | `getTools()` (mode/env filtering), `assembleToolPool()` (built-ins + MCP, sorted for prompt-cache stability) |
| Deny-rule prefilter | `src/tools.ts:262` | `filterToolsByDenyRules()` — a blanket deny rule removes the tool from the model's list entirely, before it is ever sent |
| Permission types | `src/types/permissions.ts` | modes, rule sources, `PermissionResult`, `PermissionDecisionReason` |
| Permission engine | `src/utils/permissions/permissions.ts` (1487 lines) | ordered decision pipeline, `hasPermissionsToUseToolInner()` at `:1158` |
| Hooks engine | `src/utils/hooks.ts` (5023 lines) | all 27 events, process spawning, JSON contract |
| Hook settings model | `src/utils/hooks/hooksSettings.ts` | which settings file a hook came from, matcher ordering |
| MCP | `src/services/mcp/*` | config, transports, OAuth, connection lifecycle |
| Memory | `src/utils/claudemd.ts` (1480 lines) | CLAUDE.md discovery, `@` imports, rules dirs |
| Compaction | `src/services/compact/*` | thresholds, summarisation, micro-compaction |
| Subagents | `src/tools/AgentTool/*` | `Agent` tool, built-in agent types, fork/resume |
| Background tasks | `src/tasks/*`, `src/utils/task/*` | `LocalShellTask`, `LocalAgentTask`, output files |

Tool names are plain strings on `tool.name`; legacy aliases exist via `tool.aliases` and `toolMatchesName()` (`src/Tool.ts:348`), e.g. `Agent` is matched under the legacy name `Task` (`src/tools/AgentTool/constants.ts:2`).

---

## 1. Every tool the model can call

### 1.1 The list

From `getAllBaseTools()` (`src/tools.ts:193`). "Gate" is the condition under which the tool exists at all.

| Tool name | One-line purpose | Source | Gate / trigger |
|---|---|---|---|
| `Agent` (alias `Task`) | Spawn a subagent with its own prompt, tools and transcript | `src/tools/AgentTool/AgentTool.tsx`, name `src/tools/AgentTool/constants.ts:1` | always |
| `TaskOutput` | Fetch output/status of a background task (shell or agent) | `src/tools/TaskOutputTool/TaskOutputTool.tsx` | always |
| `Bash` | Run a shell command, foreground or background | `src/tools/BashTool/BashTool.tsx`, name `src/tools/BashTool/toolName.ts:2` | always |
| `PowerShell` | Windows-native shell tool, parallel to Bash | `src/tools/PowerShellTool/PowerShellTool.tsx`, name `toolName.ts:2` | `isPowerShellToolEnabled()` (`src/utils/shell/shellToolUtils.ts`) |
| `Glob` | File pattern match, results sorted by mtime | `src/tools/GlobTool/GlobTool.ts` | absent when the binary embeds bfs/ugrep (`hasEmbeddedSearchTools()`, `src/tools.ts:201`) |
| `Grep` | ripgrep-backed content search | `src/tools/GrepTool/GrepTool.ts` | same embedded-tool gate |
| `Read` | Read file (text, image, PDF, notebook) | `src/tools/FileReadTool/FileReadTool.ts`, name `prompt.ts:5` | always |
| `Edit` | Exact-string replacement in a file | `src/tools/FileEditTool/FileEditTool.ts`, name `constants.ts:4` | always |
| `Write` | Create/overwrite a file | `src/tools/FileWriteTool/FileWriteTool.ts`, name `prompt.ts:3` | always |
| `NotebookEdit` | Replace/insert/delete a Jupyter cell | `src/tools/NotebookEditTool/NotebookEditTool.ts` | always |
| `WebFetch` | Fetch URL, convert HTML to markdown, answer a prompt over it | `src/tools/WebFetchTool/WebFetchTool.ts` | always |
| `WebSearch` | Server-side web search | `src/tools/WebSearchTool/WebSearchTool.ts` | always |
| `TodoWrite` | Replace the session todo list | `src/tools/TodoWriteTool/TodoWriteTool.ts` | always |
| `TaskStop` | Kill a background task | `src/tools/TaskStopTool/TaskStopTool.ts` | always |
| `AskUserQuestion` | Ask the user a structured multiple-choice question | `src/tools/AskUserQuestionTool/AskUserQuestionTool.tsx` | always |
| `Skill` | Load and run a skill (`SKILL.md`) | `src/tools/SkillTool/SkillTool.ts` | always |
| `EnterPlanMode` | Model-initiated switch into plan mode | `src/tools/EnterPlanModeTool/EnterPlanModeTool.ts` | always |
| `ExitPlanMode` | Present a plan for approval and leave plan mode | `src/tools/ExitPlanModeTool/ExitPlanModeV2Tool.ts` | always |
| `TaskCreate` / `TaskGet` / `TaskUpdate` / `TaskList` | Task list v2 (replaces TodoWrite when on) | `src/tools/Task*/` | `isTodoV2Enabled()` (`src/utils/tasks.ts`) |
| `EnterWorktree` / `ExitWorktree` | Create/leave a git worktree sandbox | `src/tools/EnterWorktreeTool/`, `ExitWorktreeTool/` | `isWorktreeModeEnabled()` |
| `Config` | Read/write user settings from the model | `src/tools/ConfigTool/ConfigTool.ts` | `USER_TYPE === 'ant'` |
| `LSP` | Language-server queries (definitions, references, diagnostics) | `src/tools/LSPTool/LSPTool.ts`, name `prompt.ts:1` | `ENABLE_LSP_TOOL` env |
| `SendMessage` | Message another agent/teammate | `src/tools/SendMessageTool/SendMessageTool.ts` | always |
| `TeamCreate` / `TeamDelete` | Multi-agent team management | `src/tools/TeamCreateTool/`, `TeamDeleteTool/` | `isAgentSwarmsEnabled()` |
| `ToolSearch` | Keyword-search for deferred tools and load their schemas | `src/tools/ToolSearchTool/ToolSearchTool.ts` | `isToolSearchEnabledOptimistic()` |
| `ListMcpResourcesTool` | List MCP resources across servers | `src/tools/ListMcpResourcesTool/` | always, but excluded from `getTools` and added separately (`src/tools.ts:301`) |
| `ReadMcpResourceTool` | Read one MCP resource by server+uri | `src/tools/ReadMcpResourceTool/` | same |
| `StructuredOutput` | Synthetic tool for schema-constrained output | `src/tools/SyntheticOutputTool/SyntheticOutputTool.ts:20` | non-interactive/SDK paths |
| `SendUserMessage` (legacy `Brief`) | Long-form message to the user outside the transcript | `src/tools/BriefTool/BriefTool.ts`, `prompt.ts:1` | always |
| `Sleep` | Explicit wait | `src/tools/SleepTool/` | `feature('PROACTIVE')` or `KAIROS` |
| `CronCreate` / `CronDelete` / `CronList` | Scheduled agent runs | `src/tools/ScheduleCronTool/*` | `feature('AGENT_TRIGGERS')` |
| `RemoteTrigger` | Trigger a remote agent run | `src/tools/RemoteTriggerTool/` | `feature('AGENT_TRIGGERS_REMOTE')` |
| `REPL` | Batched tool calls inside a VM context | `src/tools/REPLTool/` | ant + `isReplModeEnabled()`; when on it hides Read/Write/Edit/Glob/Grep/Bash/NotebookEdit/Agent (`REPL_ONLY_TOOLS`, `src/tools/REPLTool/constants.ts`) |

Registry entries whose source directory is **absent** from this export: `MonitorTool`, `SendUserFileTool`, `PushNotificationTool`, `SubscribePRTool`, `SuggestBackgroundPRTool`, `TungstenTool`, `VerifyPlanExecutionTool`, `CtxInspectTool`, `TerminalCaptureTool`, `WebBrowserTool`, `SnipTool`, `ListPeersTool`, `WorkflowTool`, `OverflowTestTool` (all referenced in `src/tools.ts`).

There is one non-model tool definition: `MCPTool` (`src/tools/MCPTool/MCPTool.ts:34`, `name: 'mcp'`) — the template used to materialise every MCP server tool.

→ **AxCode:** registry in `packages/core/src/tool.ts` (`Tool` service, `RegistrationError`, `Editor.add/update/remove`) with execution and normalisation in `packages/core/src/tool/runtime.ts`; contract types in `packages/schema/src/tool.ts`.

### 1.2 Tool flags that shape model behaviour

| Member | Line | Effect |
|---|---|---|
| `isConcurrencySafe(input)` | `src/Tool.ts:402` | safe to run in parallel; default false |
| `isReadOnly(input)` | `src/Tool.ts:404` | read-only classification; drives auto-allow paths |
| `isDestructive?(input)` | `src/Tool.ts:406` | "irreversible operations (delete, overwrite, send)" |
| `interruptBehavior?()` | `src/Tool.ts:416` | `cancel` vs `block` when the user types during a call; default `block` |
| `maxResultSizeChars` | `src/Tool.ts:466` | over this the result is spilled to a file and the model gets a preview + path; `Infinity` for Read (would loop) |
| `shouldDefer` / `alwaysLoad` | `src/Tool.ts:442-449` | deferred tools ship with `defer_loading: true` and need `ToolSearch`; `alwaysLoad` (MCP `_meta['anthropic/alwaysLoad']`) forces the schema into turn 1 |
| `searchHint` | `src/Tool.ts:378` | 3–10 word phrase `ToolSearch` matches on |
| `mcpInfo` | `src/Tool.ts:455` | `{serverName, toolName}` unnormalised, present on all MCP tools |
| `strict` | `src/Tool.ts:472` | API-side strict tool use, gated by `tengu_tool_pear` |
| `backfillObservableInput` | `src/Tool.ts:481` | mutate a copy of input for observers without touching the API-bound input (prompt cache) |
| `preparePermissionMatcher` | `src/Tool.ts:514` | lets hook `if` conditions use permission-rule patterns such as `git *` |
| `isSearchOrReadCommand` | `src/Tool.ts:429` | UI collapsing of search/read/list calls |

→ **AxCode:** same fields belong on `Tool.Info` in `packages/schema/src/tool.ts`, consumed by `packages/core/src/tool.ts`.

### 1.3 Bash

Schema at `src/tools/BashTool/BashTool.tsx:227`:

| Param | Type | Behaviour |
|---|---|---|
| `command` | string | required |
| `timeout` | number (ms) | default **120 000**, max **600 000** (`src/utils/timeouts.ts:2-3`); `BASH_DEFAULT_TIMEOUT_MS` / `BASH_MAX_TIMEOUT_MS` override (`:12`, `:28`), max clamped to at least the default (`:34`) |
| `description` | string | active-voice description used in the permission prompt |
| `run_in_background` | boolean | run detached, read output later with `Read`; **the field is omitted from the schema** when `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS` is set (`:254`) |
| `dangerouslyDisableSandbox` | boolean | escape hatch out of the OS sandbox |
| `_simulatedSedEdit` | internal | pre-computed sed result, deliberately stripped from the model-facing schema so the model cannot pair a benign command with an arbitrary write (`:249-259`) |

Behaviours that matter:

- **Auto-backgrounding.** A blocking Bash call is moved to the background after **15 000 ms** in assistant mode (`ASSISTANT_BLOCKING_BUDGET_MS`, `BashTool.tsx:57`) via `backgroundExistingForegroundTask()` (`src/tasks/LocalShellTask/LocalShellTask.tsx`). `sleep` is excluded (`DISALLOWED_AUTO_BACKGROUND_COMMANDS`, `:220`).
- **Progress UI** appears after 2 000 ms (`PROGRESS_THRESHOLD_MS`, `:55`).
- **Output truncation.** Streamed into `TaskOutput` (`src/utils/task/TaskOutput.ts`), tail-truncated with `EndTruncatingAccumulator`, written under `getTaskOutputPath()` (`src/utils/task/diskOutput.ts`); oversized results are spilled by `buildLargeToolResultMessage`/`generatePreview` (`src/utils/toolResultStorage.ts`, `PREVIEW_SIZE_BYTES`).
- **Read-only classification** for UI and bypass: `isSearchOrReadBashCommand()` (`:95`) classifies single commands and pipelines of `find/grep/rg/cat/head/ls/…`, with `echo/printf/true/false/:` neutral.
- **Pre-permission security analysis**: AST parse `parseForSecurity` (`src/utils/bash/ast.ts`), command splitting (`src/utils/bash/commands.ts`), path validation (`src/tools/BashTool/pathValidation.ts`), read-only validation (`readOnlyValidation.ts`), sed preview and validation (`sedEditParser.ts`, `sedValidation.ts`), destructive-command warnings (`destructiveCommandWarning.ts`), mode validation (`modeValidation.ts`), command semantics (`commandSemantics.ts`).
- **Git safety**: `src/tools/shared/gitOperationTracking.ts`; PowerShell has its own `gitSafety.ts`.

→ **AxCode:** `packages/core/src/shell.ts` plus the shell-scan safety tests in `packages/core/test/shell-scan/{bash-safety,bash-syntax}.test.ts`; PTY execution in `packages/core/src/pty.ts` and `packages/core/src/persistent-pty.ts`.

### 1.4 Read

Schema at `src/tools/FileReadTool/FileReadTool.ts:227`: `file_path` (absolute), `offset` (line, non-negative int), `limit` (positive int), `pages` (PDF range like `"1-5"`, max **20** pages per request, `PDF_MAX_PAGES_PER_READ`).

- Default cap **2 000 lines** (`MAX_LINES_TO_READ`, `src/tools/FileReadTool/prompt.ts:13`).
- Two hard limits (`src/tools/FileReadTool/limits.ts:1-16`): `maxSizeBytes` = 256 KB checked against **total file size**, throws **before** reading; `maxTokens` = **25 000** checked on **actual output tokens**, throws after reading. Precedence for maxTokens: `CLAUDE_CODE_FILE_READ_MAX_OUTPUT_TOKENS` > GrowthBook flag `tengu_amber_wren` > 25 000 (`:38-70`). The header notes a deliberate revert: truncating at the byte cap reduced tool errors but raised mean tokens, so the throw path stayed.
- Output is `cat -n` format with 1-based line numbers (`LINE_FORMAT_INSTRUCTION`, `prompt.ts:18`).
- Re-reading an unchanged file returns `FILE_UNCHANGED_STUB` instead of content (`prompt.ts:10`) — dedupe keyed on the file-state cache.
- Also reads images (multimodal), PDFs, and `.ipynb` (all cells with outputs). It cannot list directories; the prompt tells the model to use `ls` via Bash.
- `maxResultSizeChars` is `Infinity` for Read on purpose.

→ **AxCode:** `packages/core/src/tool/read-filesystem.ts` plus `packages/core/src/filesystem.ts`, with caps in `packages/core/src/tool-output.ts`.

### 1.5 Edit and Write

`Edit` schema (`src/tools/FileEditTool/types.ts:6`): `file_path`, `old_string`, `new_string`, `replace_all` (default false).

- **Pre-read requirement**: errors unless the file was read earlier in the conversation (`getPreReadInstruction()`, `src/tools/FileEditTool/prompt.ts:5`).
- **Uniqueness**: fails if `old_string` is not unique unless `replace_all` (`prompt.ts:26`).
- **Staleness**: `FILE_UNEXPECTEDLY_MODIFIED_ERROR` = "File has been unexpectedly modified. Read it again before attempting to write it." (`constants.ts:10`), from the file-state cache comparison in `FileEditTool.ts`/`utils.ts`.
- Output (`types.ts:63-80`): `filePath`, `oldString`, `newString`, `originalFile`, `structuredPatch` (hunks with `oldStart/oldLines/newStart/newLines/lines`, `:36`), `userModified`, `replaceAll`, optional `gitDiff`.
- Session-scoped folder patterns: `CLAUDE_FOLDER_PERMISSION_PATTERN = '/.claude/**'` and `GLOBAL_CLAUDE_FOLDER_PERMISSION_PATTERN = '~/.claude/**'` (`constants.ts:5,8`).

`Write` (`src/tools/FileWriteTool/FileWriteTool.ts`): `file_path`, `content`; refuses to overwrite an unread existing file; the prompt tells the model to prefer `Edit` because it only sends the diff (`prompt.ts:12`).

→ **AxCode:** `packages/core/src/file-mutation.ts`, `packages/core/src/file-write.ts`; patch grammar in `packages/core/src/tool/patch.txt` and `patch-grammar.txt`.

### 1.6 Glob and Grep

`Glob` (`src/tools/GlobTool/GlobTool.ts:26`): `pattern`, `path?`. Results sorted by modification time (`prompt.ts:4`). Result cap comes from `ToolUseContext.globLimits.maxResults` (`src/Tool.ts`).

`Grep` (`src/tools/GrepTool/GrepTool.ts:33`): `pattern` (regex), `path?`, `glob?` (maps to `rg --glob`), `output_mode` in `content | files_with_matches | count` (default `files_with_matches`), `-B`/`-A`/`-C` context, `-n`, case flags, `type` (rg file types), `head_limit`, `multiline`, `offset`. The prompt forbids shelling out to `grep`/`rg` via Bash (`prompt.ts:6`).

→ **AxCode:** `packages/core/src/tool/search.ts` plus `packages/core/src/ripgrep.ts`.

### 1.7 WebFetch and WebSearch

`WebFetch` (`src/tools/WebFetchTool/WebFetchTool.ts:24`): `url` (validated URL), `prompt`.

- HTTP is silently upgraded to HTTPS; HTML becomes markdown; the markdown is processed by a **secondary small model** with the caller's prompt (`makeSecondaryModelPrompt`, `prompt.ts:39`).
- **15-minute self-cleaning cache** per URL (`prompt.ts:11`).
- Cross-host redirects are not followed silently — the tool reports the redirect URL and the model must re-request (`prompt.ts:13`).
- Preapproved domains relax the quoting rules in the secondary prompt; otherwise a 125-character quote cap and a no-lyrics rule apply (`prompt.ts:44-50`). The list is `PREAPPROVED_HOSTS` (`src/tools/WebFetchTool/preapproved.ts:14`): `platform.claude.com`, `code.claude.com`, `modelcontextprotocol.io`, `agentskills.io`, `github.com/anthropics`, plus language and framework docs (`docs.python.org`, `en.cppreference.com`, `developer.mozilla.org`, `doc.rust-lang.org`, `react.dev`, `bun.sh`, …). The header carries an explicit security rule: **the sandbox does not inherit this list** for network access, because POST/upload endpoints there (huggingface.co, kaggle.com, nuget.org) would allow exfiltration — sandbox domains need explicit user permission rules (`:1-12`).
- Output `{bytes, code, codeText, result, durationMs, url}` (`:32-44`).
- `WebFetch(domain:…)` permission rules also feed the sandbox network allowlist (`src/entrypoints/sandboxTypes.ts:22`).

`WebSearch` (`src/tools/WebSearchTool/WebSearchTool.ts:25`): `query` (min length 2), `allowed_domains?`, `blocked_domains?`. Server-side tool ("searches are performed automatically within a single API call", `prompt.ts:8`), US-only (`prompt.ts:23`), and the prompt mandates a trailing "Sources:" list (`prompt.ts:10-20`).

→ **AxCode:** `packages/core/src/websearch.ts`; HTML to markdown in `packages/core/src/tool/html-markdown.ts` and `http-body.ts`.

### 1.8 TodoWrite and Task v2

`TodoWrite` input `{ todos: TodoList }` (`src/tools/TodoWriteTool/TodoWriteTool.ts:13`), list schema `src/utils/todo/types.ts`. Output `oldTodos`, `newTodos`, optional `verificationNudgeNeeded` (`:20-26`). `maxResultSizeChars: 100_000`, `strict: true`. It renders nothing in the transcript — the todo panel is the output.

When `isTodoV2Enabled()` the registry swaps in `TaskCreate`/`TaskGet`/`TaskUpdate`/`TaskList` (`src/tools.ts:218`).

→ **AxCode:** `packages/core/src/tool/todowrite.txt` plus the todo surface in `packages/core/src/session/`.

### 1.9 NotebookEdit

`src/tools/NotebookEditTool/NotebookEditTool.ts`; prompt `prompt.ts:1-3`: `notebook_path` (absolute), `cell_number` (**0-indexed**), `new_source`, and `edit_mode` in `replace | insert | delete`.

→ **AxCode:** would sit next to `packages/core/src/tool/read-filesystem.ts`.

### 1.10 Agent (Task)

See §6. Model-facing shape: a prompt, an agent type, and in some modes a fork of the parent context. Permission syntax `Agent(<agentType>)` (`getDenyRuleForAgent`, `src/utils/permissions/permissions.ts:308`).

### 1.11 MCP tools

Materialised from each server's tool list, named `mcp__<server>__<tool>` (`src/services/mcp/mcpStringUtils.ts:40`) with `mcpInfo` preserved unnormalised. The prefix can be dropped with `CLAUDE_AGENT_SDK_MCP_NO_PREFIX` (`src/services/mcp/client.ts:1763`).

### 1.12 Everything else

| Tool | Behaviour worth knowing | Source |
|---|---|---|
| `TaskOutput` | block-and-wait or snapshot; reads the task registry | `src/tools/TaskOutputTool/TaskOutputTool.tsx` |
| `TaskStop` | `stopTask()` | `src/tasks/stopTask.ts` |
| `AskUserQuestion` | structured options; blocked in non-interactive sessions | `src/tools/AskUserQuestionTool/prompt.ts` |
| `Skill` | injects `SKILL.md`; registers per-skill hooks (`src/utils/hooks/registerSkillHooks.ts`) | `SkillTool.ts` |
| `EnterPlanMode` / `ExitPlanMode` | plan mode entry is model-initiated; ExitPlanMode returns the plan for approval | `EnterPlanModeTool.ts`, `ExitPlanModeV2Tool.ts` |
| `EnterWorktree` / `ExitWorktree` | git worktree isolation with `WorktreeCreate`/`WorktreeRemove` hooks | `src/tools/EnterWorktreeTool/` |
| `LSP` | definitions/references/diagnostics via language servers | `src/tools/LSPTool/LSPTool.ts` |
| `ToolSearch` | loads deferred tool schemas by keyword | `ToolSearchTool.ts`, `src/utils/toolSearch.ts` |
| `Config` | settings keys listed in `src/tools/ConfigTool/supportedSettings.ts` | `ConfigTool.ts` |
| `SendUserMessage` | out-of-band human message; upload path `upload.ts` | `src/tools/BriefTool/` |
| `StructuredOutput` | schema-shaped final answer in SDK/print mode | `SyntheticOutputTool.ts` |

### 1.13 Interaction and discovery tools in detail

**`AskUserQuestion`** (`src/tools/AskUserQuestionTool/AskUserQuestionTool.tsx`, prompt `prompt.ts:32`):
questions carry a `preview` field per option for side-by-side comparison of concrete artefacts — ASCII/markdown box in the terminal build, self-contained HTML fragment in the GUI build (`PREVIEW_FEATURE_PROMPT`, `prompt.ts:10-30`); previews are single-select only. Users can always pick "Other" and type. The prompt tells the model to put a recommended option first with "(Recommended)" in the label, and that plan approval is `ExitPlanMode`'s job, not a question (`prompt.ts:43`).

**`ToolSearch`** (`src/tools/ToolSearchTool/ToolSearchTool.ts`, prompt `prompt.ts:27-51`): when tool-search is on, most MCP tools and any tool with `shouldDefer` ship **by name only** — no parameter schema, and therefore not callable until searched. Deferred names arrive as `<system-reminder>` attachments (or the pre-gate `<available-deferred-tools>` block). Query forms:

- `select:Read,Edit,Grep` — fetch exact tools by name
- `notebook jupyter` — keyword ranking, up to `max_results`
- `+slack send` — require "slack" in the name, rank by the rest

Results come back as `<function>{"description":…,"name":…,"parameters":{…}}</function>` lines inside a `<functions>` block, identical encoding to the top-level tool list. `alwaysLoad` (MCP `_meta['anthropic/alwaysLoad']`) wins over deferral.

→ **AxCode:** `packages/core/src/codemode/catalog.ts` is the closest existing analogue (catalogue of callables with lazy schema exposure).

**`Skill`** (`src/tools/SkillTool/SkillTool.ts`, 38 KB): loads a skill body into context, registers its hooks (`src/utils/hooks/registerSkillHooks.ts`), and tracks discovery for telemetry (`discoveredSkillNames`, `src/Tool.ts`).

**Plan mode pair**: `EnterPlanModeTool.ts` is model-initiated (`prompt.ts` explains when to enter); `ExitPlanModeV2Tool.ts` (17 KB) submits the plan for approval and restores `prePlanMode`. Plan mode can be entered from bypass mode, which stays bypass-eligible for the 2a allow path (`src/utils/permissions/permissions.ts:1268`).

---

## 2. Permission system

### 2.1 Modes

`src/types/permissions.ts:32` (`EXTERNAL_PERMISSION_MODES`) and `:39` (`INTERNAL_PERMISSION_MODES`):

| Mode | Section title | Symbol | Meaning |
|---|---|---|---|
| `default` | Default | none | normal prompting |
| `acceptEdits` | Accept edits | ⏵⏵ | file edits auto-approved |
| `plan` | Plan Mode | pause icon | read-only planning; ExitPlanMode to leave |
| `bypassPermissions` | Bypass Permissions | ⏵⏵ red | no prompts, kill-switchable (§2.5) |
| `dontAsk` | Don't Ask | ⏵⏵ red | prompts auto-denied instead of shown |
| `auto` | Auto mode | ⏵⏵ warning | internal/ant, gated by `feature('TRANSCRIPT_CLASSIFIER')`; a classifier decides |
| `bubble` | — | — | internal only (`isExternalPermissionMode` returns false) |

Titles and symbols: `src/utils/permissions/PermissionMode.ts:42`. Transitions: `transitionPermissionMode()` (`src/utils/permissions/permissionSetup.ts:597`), `src/utils/permissions/getNextPermissionMode.ts`. `prePlanMode` stores what to restore on exit (`src/Tool.ts:137`).

→ **AxCode:** `packages/core/src/permission.ts`, policy in `packages/core/src/permission/policy.ts`, persisted rules in `packages/core/src/permission/saved.ts`.

### 2.2 Rule syntax

A rule is `ToolName` or `ToolName(content)`; parentheses in content are escaped `\(` `\)` (`src/utils/permissions/permissionRuleParser.ts:85-133`).

- `Bash` — the whole tool.
- `Bash(npm install)` — exact command content.
- `Bash(git *)` — prefix/wildcard form; prefix extraction in `src/utils/permissions/shellRuleMatching.ts` and `permissionRuleExtractPrefix` in `bashPermissions.ts`.
- `Bash()` and `Bash(*)` collapse to the tool-wide rule (`permissionRuleParser.ts:126`).
- `Edit(/path/**)`, `Read(./secrets/**)`, `~/.claude/**` — path patterns.
- `WebFetch(domain:example.com)` — domain rule, also feeds sandbox network policy.
- `mcp__server1` matches every tool on that server; `mcp__server1__*` likewise; `mcp__server1__tool` one tool (`toolMatchesRule`, `src/utils/permissions/permissions.ts:238-269`).
- `Agent(Explore)` denies one subagent type (`:308`).

Legacy names normalise through `normalizeLegacyToolName()` (`permissionRuleParser.ts:31`), so old `Task` rules still match `Agent`.

Settings merge order, lowest to highest precedence: `userSettings`, `projectSettings`, `localSettings`, `flagSettings`, `policySettings` (`src/utils/settings/constants.ts:7`). Permission rules additionally carry `cliArg`, `command`, `session` (`src/types/permissions.ts:60-68`).

→ **AxCode:** `packages/core/src/permission/saved.ts` and `policy.ts`.

### 2.3 Evaluation order (the real pipeline)

`hasPermissionsToUseToolInner()` (`src/utils/permissions/permissions.ts:1158`):

1. abort check (`:1163`).
2. **1a** whole-tool deny rule → deny (`:1171`).
3. **1b** whole-tool ask rule → ask, unless Bash sandboxing would auto-allow it (`:1184-1206`).
4. **1c** delegate to `tool.checkPermissions(parsedInput, ctx)` (`:1216`); a parse failure is logged and treated as passthrough (`:1217-1223`).
5. **1d** tool said deny → deny (`:1226`).
6. **1e** `requiresUserInteraction()` plus ask → ask even in bypass (`:1231`).
7. **1f** content-specific ask rule from the tool (e.g. `Bash(npm publish:*)`) → ask even in bypass (`:1244`).
8. **1g** `safetyCheck` decision — protected paths `.git/`, `.claude/`, `.vscode/`, shell configs → ask even in bypass (`:1255`; produced by `checkPathSafetyForAutoEdit`, `src/utils/permissions/filesystem.ts:620`).
9. **2a** `bypassPermissions` (also plan mode entered from bypass) → allow (`:1268`).
10. **2b** whole-tool allow rule → allow (`:1284`).
11. **3** `passthrough` → `ask` (`:1300`).

Before this, permission-request hooks can decide (`PermissionRequest`), and headless agents route through `runPermissionRequestHooksForHeadlessAgent()` (`:400`).

Every decision carries a `decisionReason` for UI and telemetry: `rule | mode | subcommandResults | permissionPromptTool | hook | asyncAgent | sandboxOverride | classifier | workingDir | safetyCheck | other` (`src/types/permissions.ts:250-300`).

→ **AxCode:** ordering belongs in `packages/core/src/permission.ts`; UI half in `packages/desktop` / `packages/app`.

### 2.4 Settings keys and paths

| Source | Path | Source |
|---|---|---|
| user | `~/.claude/settings.json` (or `cowork_settings.json` in cowork mode) | `src/utils/settings/settings.ts:264-282` |
| project | `<project>/.claude/settings.json` | `:298-306` |
| local | `<project>/.claude/settings.local.json` | `:305` |
| flag | `--settings <path>` | `:292` |
| policy/managed | `managed-settings.json` + `managed-settings.d/*.json` | `src/utils/settings/managedPath.ts:8-34`; Windows `C:\Program Files\ClaudeCode`, macOS `/Library/Application Support/ClaudeCode`, Linux `/etc/claude-code` (`:17-24`) |

Permission-relevant keys read in `permissionSetup.ts`: `permissions.defaultMode` (`:743`), `permissions.additionalDirectories` (`:995`), plus the allow/ask/deny lists loaded per source by `src/utils/permissions/permissionsLoader.ts:64`. Others seen: `allowManagedHooksOnly` (`src/utils/hooks/hooksSettings.ts:98`), `sandbox.*` (`src/entrypoints/sandboxTypes.ts`), `enabledPlugins`, `xaaIdp` (`src/services/mcp/types.ts:41`).

CLI side: `parseBaseToolsFromCLI` (`permissionSetup.ts:652`), `parseToolListFromCLI` (`:813`), `initialPermissionModeFromCLI` (`:689`).

Dangerous-rule handling: `isDangerousBashPermission` (`:94`), `isOverlyBroadBashAllowRule` (`:351`), `removeDangerousPermissions` (`:472`), `stripDangerousPermissionsForAutoMode` (`:510`), `restoreDangerousPermissions` (`:561`); shadowed-rule detection in `src/utils/permissions/shadowedRuleDetection.ts`.

→ **AxCode:** config schema in `packages/schema/src/config.ts` and `packages/core/src/config.ts`; managed override already exists at `packages/core/src/managed-policy.ts`.

### 2.5 Workspace trust

- Trust prompt: `src/components/TrustDialog/`. Before asking, it enumerates what in this directory would run code: `getHooksSources()` returns `.claude/settings.json` / `.claude/settings.local.json` when either has hooks, a `statusLine` or a `fileSuggestion` (`src/components/TrustDialog/utils.ts:8-43`), and `getBashPermissionSources()` lists sources that already grant Bash allow rules (`:58-72`).
- Persisted as `hasTrustDialogAccepted` in project config, checked before hooks run (`src/utils/hooks.ts:39 checkHasTrustDialogAccepted`).
- CLAUDE.md imports outside the working directory are a separate consent: `hasClaudeMdExternalIncludesApproved` (`src/utils/claudemd.ts:800`), dialog `src/components/ClaudeMdExternalIncludesDialog.tsx:62`.
- Bypass kill-switch: `src/utils/permissions/bypassPermissionsKillswitch.ts`, `shouldDisableBypassPermissions()` (`permissionSetup.ts:1265`), `checkAndDisableBypassPermissions` (`:1411`).

→ **AxCode:** `packages/core/src/workspace.ts` plus the trust surface in `packages/desktop`.

### 2.6 Sandboxing

Schema: `src/entrypoints/sandboxTypes.ts`.

| Key | Effect |
|---|---|
| `sandbox.enabled` | master switch (`:94`) |
| `sandbox.failIfUnavailable` | hard-fail at startup instead of warning and running unsandboxed (`:99`) |
| `enabledPlatforms` | undocumented passthrough, e.g. `["macos"]` (`:105`) |
| `autoAllowBashIfSandboxed` | sandboxed Bash auto-allows, skipping ask rules (`:112`; consumed at `permissions.ts:1191`) |
| `allowUnsandboxedCommands` | if false, `dangerouslyDisableSandbox` is ignored entirely (`:113`) |
| `network.allowedDomains`, `allowManagedDomainsOnly`, `allowUnixSockets`, `allowAllUnixSockets`, `allowLocalBinding`, `httpProxyPort`, `socksProxyPort` | network policy through a proxy (`:14-40`) |
| `filesystem.allowWrite`/`denyWrite`/`denyRead`/`allowRead`/`allowManagedReadPathsOnly` | merged with `Edit(...)` and `Read(...)` rules (`:47-85`) |

Enforcement: `SandboxManager` (`src/utils/sandbox/sandbox-adapter.ts`), which converts settings plus permission rules into a runtime config (`convertToSandboxRuntimeConfig`, `:172`) and always protects the settings files themselves:

- `allowWrite` seeds with `'.'` and the claude temp dir (`:225`).
- `denyWrite` always includes every settings file (`:235`), the managed drop-in dir (`:236`), `<cwd>/.claude/settings.json` and `settings.local.json` (`:243-244`), and `.claude/skills` (`:252-254`).
- Per-command decision: `shouldUseSandbox(input)` (`src/tools/BashTool/shouldUseSandbox.ts`).
- A `sandboxOverride` decision reason records commands that ran unsandboxed by exclusion or by `dangerouslyDisableSandbox` (`src/types/permissions.ts:283`).

The schema comments describe macOS/Linux mechanisms (seccomp cannot filter socket paths, `:27`); no Windows sandbox path is visible in this export.

→ **AxCode:** nearest existing pieces are `packages/core/src/space.ts` / `worktree.ts` for filesystem isolation and `packages/core/src/permission/policy.ts` for rule merging.

### 2.7 Automation instead of prompting

| Mechanism | File | What it does |
|---|---|---|
| Bash allow classifier | `src/utils/permissions/bashClassifier.ts` | matches a command against known-safe patterns |
| Auto-mode classifier | `src/utils/permissions/yoloClassifier.ts` (52 KB) | LLM judge over the transcript, 2 stages fast→thinking (`YoloClassifierResult.stage` in `src/types/permissions.ts`) |
| Classifier input per tool | `Tool.toAutoClassifierInput` (`src/Tool.ts:556`) | security-relevant tools override it; `''` skips |
| Denial tracking | `src/utils/permissions/denialTracking.ts` | after N denials stop asking |
| Dangerous patterns | `src/utils/permissions/dangerousPatterns.ts` | static risky-command list |
| Explainer | `src/utils/permissions/permissionExplainer.ts` | risk level plus explanation for the prompt |

### 2.8 Where a decision gets saved

Every prompt can return a `PermissionUpdate` — the "yes, and remember it" half of the system (`src/utils/permissions/PermissionUpdateSchema.ts:42`):

| `type` | Payload |
|---|---|
| `addRules` / `replaceRules` / `removeRules` | `rules: [{toolName, ruleContent?}]`, behavior `allow` / `deny` / `ask`, `destination` |
| `setMode` | `mode` (external modes only) |
| `addDirectories` / `removeDirectories` | `directories: string[]` |

`destination` (`:27`): `userSettings | projectSettings | localSettings | session | cliArg` — i.e. "always" writes to a file, "this session" writes to memory. Apply/persist helpers: `applyPermissionRulesToPermissionContext` (`src/utils/permissions/permissions.ts:1408`), `syncPermissionRulesFromDisk` (`:1419`), `deletePermissionRule` (`:1329`), `convertRulesToUpdates` (`:1375`). Suggestions are computed per tool (`generateSuggestions`, `src/utils/permissions/filesystem.ts:1414`) and shipped on the ask decision (`PermissionAskDecision.suggestions`, `src/types/permissions.ts`). The `/permissions` command (`src/commands/permissions/`) is the user-facing editor for the same rules.

---

## 3. Hooks

### 3.1 Events (27)

`HOOK_EVENTS`, `src/entrypoints/sdk/coreTypes.ts:25`.

| Event | Fires when | Payload beyond the base | Schema |
|---|---|---|---|
| `PreToolUse` | before a tool runs; can allow/deny/ask and rewrite input | `tool_name`, `tool_input`, `tool_use_id` | `coreSchemas.ts:414` |
| `PostToolUse` | after a successful tool run | `tool_name`, `tool_input`, `tool_response`, `tool_use_id` | `:436` |
| `PostToolUseFailure` | after a failed tool run | `tool_name`, `tool_input`, `tool_use_id`, `error`, `is_interrupt?` | `:448` |
| `PermissionRequest` | a permission prompt is about to appear | `tool_name`, `tool_input`, `permission_suggestions?` | `:425` |
| `PermissionDenied` | a call was denied | `tool_name`, `tool_input`, `tool_use_id`, `reason` | `:461` |
| `Notification` | a UI/OS notification | `message`, `title?`, `notification_type` | `:473` |
| `UserPromptSubmit` | user submits a prompt; can inject context or block | `prompt` | `:484` |
| `SessionStart` | session begins | `source` in `startup` / `resume` / `clear` / `compact`, `agent_type?`, `model?` | `:493` |
| `SessionEnd` | session ends | `reason` in `clear` / `resume` / `logout` / `prompt_input_exit` / `other` / `bypass_permissions_disabled` (`coreTypes.ts:55`) | `:758` |
| `Stop` | assistant finished a turn; can block | `stop_hook_active`, `last_assistant_message?` | `:513` |
| `StopFailure` | turn ended in an API error | `error`, `error_details?`, `last_assistant_message?` | `:529` |
| `SubagentStart` | subagent spawned | `agent_id`, `agent_type` | `:540` |
| `SubagentStop` | subagent finished | `stop_hook_active`, `agent_id`, `agent_transcript_path`, `agent_type`, `last_assistant_message?` | `:550` |
| `PreCompact` | before compaction | `trigger` in `manual` / `auto`, `custom_instructions` (nullable) | `:569` |
| `PostCompact` | after compaction | `trigger`, `compact_summary` | `:579` |
| `Setup` | setup/maintenance run | `trigger` in `init` / `maintenance` | `:504` |
| `TeammateIdle` | a teammate goes idle | `teammate_name`, `team_name` | `:591` |
| `TaskCreated` | task item created | `task_id`, `task_subject`, `task_description?`, `teammate_name?`, `team_name?` | `:601` |
| `TaskCompleted` | task item completed | same | `:614` |
| `Elicitation` | MCP server asks for input; hook can answer | `mcp_server_name`, `message`, `mode?`, `url?`, `elicitation_id?`, `requested_schema?` | `:627` |
| `ElicitationResult` | after the user answers | `mcp_server_name`, `action` accept/decline/cancel, `content?` | `:645` |
| `ConfigChange` | a settings file changed | `source` in `user_settings` / `project_settings` / `local_settings` / `policy_settings` / `skills`, `file_path?` | `:670` |
| `WorktreeCreate` | worktree created | `name` | `:709` |
| `WorktreeRemove` | worktree removed | `worktree_path` | `:718` |
| `InstructionsLoaded` | an instruction file was loaded | `file_path`, `memory_type` in `User` / `Project` / `Local` / `Managed`, `load_reason` in `session_start` / `nested_traversal` / `path_glob_match` / `include` / `compact`, `globs?`, `trigger_file_path?`, `parent_file_path?` | `:695` |
| `CwdChanged` | working directory changed | `old_cwd`, `new_cwd` | `:727` |
| `FileChanged` | a watched file changed | `file_path`, `event` in `change` / `add` / `unlink` | `:737` |

Base payload on every event (`BaseHookInputSchema`, `coreSchemas.ts:387`): `session_id`, `transcript_path`, `cwd`, `permission_mode?`, `agent_id?` (subagent only — "use this field, not agent_type, to distinguish subagent calls"), `agent_type?`, plus the event's own `hook_event_name`.

### 3.2 Exit code and JSON contract

- **exit 0** — success; stdout may be plain text or JSON, parsed only if it starts with `{` (`parseHookOutput`, `src/utils/hooks.ts:399`).
- **exit 2** — blocking: the step is blocked and stderr (or "No stderr output") becomes the reason (`hooks.ts:2647-2661`).
- **any other non-zero** — non-blocking error, surfaced but not fatal (`hooks.ts:2670-2690`).
- **JSON shape** (`syncHookResponseSchema`, `src/types/hooks.ts:41`): `continue` (default true), `suppressOutput`, `stopReason`, `decision: approve|block`, `reason`, `systemMessage`, `hookSpecificOutput`.
- `hookSpecificOutput` per event (`types/hooks.ts:51-170`): `PreToolUse` → `permissionDecision` allow/deny/ask, `permissionDecisionReason`, `updatedInput`, `additionalContext`; `PostToolUse` → `updatedMCPToolOutput`; `SessionStart` → `initialUserMessage`, `watchPaths`; `PermissionRequest` → `decision: {behavior:allow, updatedInput?, updatedPermissions?} | {behavior:deny, message?, interrupt?}`; `PermissionDenied` → `retry`; `WorktreeCreate` → `worktreePath`; `Elicitation`/`ElicitationResult` → `action`, `content`; `CwdChanged`/`FileChanged` → `watchPaths`.
- **async hooks**: `{"async": true, "asyncTimeout": ms}` (`types/hooks.ts:180`); the hook detaches and the result arrives later (`AsyncHookRegistry`, `executeInBackground` at `hooks.ts:184`).
- A schema violation is not fatal: the validation error plus an "Expected schema" block is logged and stdout is used as plain text (`hooks.ts:399-451`).
- Timeouts: tool hooks **10 minutes** (`TOOL_HOOK_EXECUTION_TIMEOUT_MS`, `hooks.ts:166`); `SessionEnd` **1 500 ms**, overridable with `CLAUDE_CODE_SESSIONEND_HOOKS_TIMEOUT_MS` (`:175-182`); plus per-hook `timeout`.

### 3.3 Hook kinds, matchers, where they are configured

Config lives in settings files under `hooks`: `{ [event]: [ { matcher?: string, hooks: [...] } ] }`. Sources and display strings: `getAllHooks()` (`src/utils/hooks/hooksSettings.ts:92`), `hookSourceDescriptionDisplayString` (`:169`) — user/project/local settings, plugin hooks (`~/.claude/plugins/*/hooks/hooks.json`), session hooks (in-memory), built-in hooks.

Hook kinds (`isHookEqual` switch, `hooksSettings.ts:40-66`): `command` (shell, optional `shell` bash|powershell, optional `if`), `prompt`, `agent`, `http` (URL, JSON body required — `parseHttpHookOutput`, `hooks.ts:453`), `function`/`callback` (in-process, registered by plugins and skills).

- `if` is part of a hook's identity: the same command with `if=Bash(git *)` vs `if=Bash(npm *)` are different hooks (`hooksSettings.ts:44-49`), evaluated through `Tool.preparePermissionMatcher` (`src/Tool.ts:514`).
- Matcher is a tool-name pattern; ordering by source priority then matcher name (`sortMatchersByPriority`, `:230`).
- Managed-only restriction: `allowManagedHooksOnly` in policy settings disables user/project/local hooks (`hooksSettings.ts:96-104`; `shouldAllowManagedHooksOnly`, `shouldDisableAllHooksIncludingManaged` in `src/utils/hooks/hooksConfigSnapshot.ts`).
- Registration paths: plugins `src/utils/plugins/loadPluginHooks.ts`, skills `src/utils/hooks/registerSkillHooks.ts`, agent frontmatter `registerFrontmatterHooks.ts`, in-memory `sessionHooks.ts`.
- Hook execution stream for SDK consumers: `src/utils/hooks/hookEvents.ts` — `started`/`progress`/`response`; only `SessionStart` and `Setup` are always emitted, everything else needs `includeHookEvents`.
- UI and management: `/hooks` (`src/commands/hooks/`); status-line and file-suggestion hooks reuse the same executor (event union includes `'StatusLine' | 'FileSuggestion'`).

→ **AxCode:** `packages/core/src/plugin/hooks.ts` is the existing hook bus; the event set and JSON contract would map into `packages/protocol` event schemas.

---

## 4. MCP

### 4.1 Scopes and config files

`ConfigScope` (`src/services/mcp/types.ts:10`): `local | user | project | dynamic | enterprise | claudeai | managed`.

| Scope | Where | Source |
|---|---|---|
| project | `<cwd>/.mcp.json`, written atomically with permissions preserved | `src/services/mcp/config.ts:88-131` |
| user/local | global and project config objects (`getGlobalConfig` / `getCurrentProjectConfig`) | `config.ts:10-15` |
| enterprise/managed | `<managedPath>/managed-mcp.json` | `getEnterpriseMcpFilePath()`, `config.ts:62` |
| plugin | plugin manifest, merged at load | `getPluginMcpServers`, `config.ts:22` |
| claudeai | fetched from the API when eligible | `fetchClaudeAIMcpConfigsIfEligible`, `config.ts:43` |

`.mcp.json` shape: `{ "mcpServers": { "<name>": <serverConfig> } }` (`McpJsonConfigSchema`, `types.ts:171`).

### 4.2 Transports

`Transport` (`types.ts:23`): `stdio | sse | sse-ide | http | ws | sdk`; the config union adds `ws-ide` and `claudeai-proxy` (`types.ts:124-134`).

| type | Required | Optional | Schema |
|---|---|---|---|
| `stdio` | `command` | `args`, `env` | `types.ts:28` |
| `sse` | `url` | `headers`, `headersHelper`, `oauth` | `:58` |
| `http` | `url` | `headers`, `headersHelper`, `oauth` | `:89` |
| `ws` | `url` | `headers`, `headersHelper` | `:99` |
| `sdk` | `name` | in-process SDK server | `:108` |
| `claudeai-proxy` | `url`, `id` | | `:116` |

`headersHelper` runs a command to produce headers at connect time (`src/services/mcp/headersHelper.ts`); env vars inside config are expanded (`envExpansion.ts`).

### 4.3 OAuth and tokens

- `oauth` block (`types.ts:43`): `clientId`, `callbackPort`, `authServerMetadataUrl` (https-only), `xaa`.
- Flow in `src/services/mcp/auth.ts` (88 KB): dynamic client registration, PKCE, refresh with `invalid_grant` handling, RFC 7009 revocation with the refresh token first (`:463`), credential keys hashed from server name **and config** so tokens are not reused across differently configured servers (`:321`).
- Tokens live in the OS secure store (macOS keychain helpers, cache TTL; a 4 KB stdin limit for `security -i` is noted at `:2010`).
- Cross-App Access (XAA/SEP-990) is a per-server boolean with IdP settings shared from `settings.xaaIdp` (`types.ts:41`, `xaa.ts`, `xaaIdpLogin.ts`).
- Callback port selection: `src/services/mcp/oauthPort.ts`.
- Model-facing auth tool: `src/tools/McpAuthTool/McpAuthTool.ts`.

### 4.4 Tool naming and permission

`mcp__<server>__<tool>` with the server name normalised (`normalizeNameForMCP`, `mcpStringUtils.ts:40`). Helpers accept both `mcp__server__tool` and `server:tool` (`src/services/mcp/utils.ts:60`). Rules: `mcp__server`, `mcp__server__*`, `mcp__server__tool` (§2.2). Validation of user-written rules against real MCP tool names: `src/utils/settings/permissionValidation.ts:118-123`.

### 4.5 Server approval and lifecycle

- `src/services/mcp/useManageMCPConnections.ts` (45 KB) — connect, retry/backoff, capability negotiation, mid-session tool refresh (`refreshTools` on the tool context).
- `MCPConnectionManager.tsx` — connection state machine for the UI.
- `/mcp` (`src/commands/mcp/mcp.tsx:63`): bare `/mcp` opens the MCP settings panel; the subcommands are `/mcp reconnect <server>` (`:71`), `/mcp enable|disable <server|all>` (`:74`), and `/mcp no-redirect` (test escape from the ant-only redirect to the plugins tab, `:80`).
- `claude mcp add` (`src/commands/mcp/addCommand.ts:36`) takes `<name> <commandOrUrl> [args...]` with `-s/--scope local|user|project` (default **local**), `-t/--transport stdio|sse|http` (default stdio), `-e/--env KEY=value…`, `-H/--header …`, `--client-id`, `--client-secret` (or `MCP_CLIENT_SECRET`), `--callback-port`, and a hidden `--xaa` requiring `CLAUDE_CODE_ENABLE_XAA=1`. `--` separates the server command from its own flags.
- Project-scoped servers from `.mcp.json` require explicit approval before use; the approval is stored in project config, not in `.mcp.json`.
- MCP elicitation (`-32042`) routes to `handleElicitation` on the tool context (`src/Tool.ts`), with hooks able to answer (§3.1).
- Tool results pass `structuredContent` and `_meta` through to SDK consumers (`ToolResult.mcpMeta`, `src/Tool.ts:332`).

→ **AxCode:** `packages/core/src/mcp/` already mirrors the split — `client.ts`, `connection.ts`, `stdio.ts`, `socket-client.ts`, `oauth.ts`, `pool.ts`, `resilience.ts`, `lifecycle.ts`, `target.ts`, `instructions.ts`.

---

## 5. Memory and context

### 5.1 CLAUDE.md discovery

The file header states the contract (`src/utils/claudemd.ts:1-26`):

1. **Managed** — `<managedPath>/CLAUDE.md`, always loaded (`:803`).
2. **User** — `~/.claude/CLAUDE.md`, only if `userSettings` is enabled (`:826`).
3. **Project** — in every directory from filesystem root **down to cwd**: `CLAUDE.md`, `.claude/CLAUDE.md`, and every `.md` in `.claude/rules/` (`:886-919`); only if `projectSettings` is enabled.
4. **Local** — `CLAUDE.local.md` per directory, only if `localSettings` is enabled (`:922`).
5. **Rules dirs** also load from `~/.claude/rules/*.md` (user) and the managed rules dir (`:813-846`).
6. `--add-dir` directories contribute their CLAUDE.md, `.claude/CLAUDE.md` and rules only when `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD` is set (`:936-977`).
7. **Auto-memory** and **team-memory** entrypoints are appended when the features are on (`:979-1000`).

Ordering: files load in reverse priority order, so the nearest/latest file is last and gets the most attention. Nested git worktrees skip checked-in files from the main repo to avoid double loading (`:859-885`).

`@` imports: `@path`, `@./rel`, `@~/home`, `@/abs`; leaf text nodes only (not code blocks); included files are inserted **before** the including file; cycles tracked; missing files silently ignored (`:18-25`). External imports need consent (§2.5). Rule files can be scoped by glob (the `globs` field in `InstructionsLoaded`).

Dedupe and caches: `getMemoryFiles` is memoized (`:790`), cache cleared on compact (`resetGetMemoryFilesCache`, `:1111`); injection deduped via `loadedNestedMemoryPaths` (`src/Tool.ts:222`).

→ **AxCode:** `packages/core/src/instructions/` (`index.ts`, `agent.ts`, `builtins.ts`) plus `packages/core/src/instruction-discovery.ts` — the direct analogue.

### 5.2 `/init`

`src/commands/init.ts`, a prompt-driven flow rather than a code generator: phase 1 asks which files to create (project CLAUDE.md / personal CLAUDE.local.md / both) and whether to add skills and hooks (`:28-45`); phase 2 launches a subagent to survey manifests and conventions (`:46`); later phases write a deliberately minimal CLAUDE.md where "every line must pass: would removing this cause Claude to make mistakes?" (`:97`), add CLAUDE.local.md to `.gitignore` (`:139`), and optionally propose `.claude/rules/` splits (`:133`) and settings/hook targets (`:198`).

→ **AxCode:** a command in `packages/cli` calling into `packages/core/src/instructions`.

### 5.3 Compaction and context window

`src/services/compact/`:

- Effective window = model context window minus reserved summary output, where reserved = `min(modelMaxOutput, 20_000)` (`MAX_OUTPUT_TOKENS_FOR_SUMMARY`, `autoCompact.ts:30`); `CLAUDE_CODE_AUTO_COMPACT_WINDOW` can lower the window (`:40`).
- Thresholds (`:62-65`): `AUTOCOMPACT_BUFFER_TOKENS = 13_000`, `WARNING_THRESHOLD_BUFFER_TOKENS = 20_000`, `ERROR_THRESHOLD_BUFFER_TOKENS = 20_000`, `MANUAL_COMPACT_BUFFER_TOKENS = 3_000`.
- Auto-compact fires at `effectiveWindow − 13_000`; `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE` gives a percentage override (`:72-91`).
- Blocking limit = `effectiveWindow − 3_000`, overridable with `CLAUDE_CODE_BLOCKING_LIMIT_OVERRIDE` (`:123-136`).
- Circuit breaker: auto-compact stops after **3** consecutive failures (`:70`).
- Strategies: full summarisation (`compact.ts`), micro-compaction (`microCompact.ts`, `apiMicrocompact.ts`), session-memory compaction (`sessionMemoryCompact.ts`); summary prompt in `prompt.ts`.
- Hooks around it: `PreCompact`/`PostCompact` (`executePreCompactHooks` at `src/utils/hooks.ts:3961`, `executePostCompactHooks` at `:4034`), and `SessionStart` with `source: "compact"`.
- Post-compaction cleanup re-arms memory loading and hooks (`postCompactCleanup.ts:53-55`).
- Tool-result budget: a per-conversation `contentReplacementState` substitutes oversized results (`src/Tool.ts:292`, `src/utils/toolResultStorage.ts`).
- User-facing commands: `/compact` and `/context` (`src/commands/compact/`, `src/commands/context/`), with the breakdown computed in `src/utils/analyzeContext.ts`.

→ **AxCode:** `packages/core/src/session/` owns summarisation; artefacts sit in `packages/core/src/kv.ts` and `packages/core/src/blob-store.ts`.

---

## 6. Subagents and tasks

- **Tool**: `Agent` (`src/tools/AgentTool/AgentTool.tsx`, 233 KB), prompt in `prompt.ts`; the legacy name `Task` is still accepted (`constants.ts:2`).

Model-facing parameters (`baseInputSchema`, `AgentTool.tsx:82`):

| Param | Meaning |
|---|---|
| `description` | 3–5 word task label |
| `prompt` | the task |
| `subagent_type` | which agent definition to use; defaults to general-purpose |
| `model` | `sonnet` / `opus` / `haiku` override, beats the agent definition's frontmatter |
| `run_in_background` | detached agent; schema omits it when background tasks are disabled or fork-subagent mode is on (`:122`) |

Multi-agent / isolation extras (`fullInputSchema`, `:91`): `name` (addressable via `SendMessage({to})`), `team_name`, `mode` (permission mode for the teammate, e.g. `plan`), `isolation: 'worktree' | 'remote'` (`remote` is ant-only and always runs in the background), `cwd` (absolute, mutually exclusive with worktree isolation; hidden unless `KAIROS`).

Result statuses (`outputSchema`, `:141`): `completed` (with `prompt`), `async_launched` (`agentId`, `outputFile`, `canReadOutputFile`), and `teammate_spawned` (tmux session/window/pane, colour, `plan_mode_required`) when swarms are enabled.
- **Built-in agent types**: `general-purpose` (`built-in/generalPurposeAgent.ts`), `Explore` (`exploreAgent.ts`), `Plan` (`planAgent.ts`), `verification` (`verificationAgent.ts`, `VERIFICATION_AGENT_TYPE`), `claude-code-guide` (`claudeCodeGuideAgent.ts`), `statusline-setup` (`statuslineSetup.ts`); registry `builtInAgents.ts`.
- **One-shot agents**: `Explore` and `Plan` skip the agentId/SendMessage/usage trailer because the parent never continues them (`constants.ts:7-15`).
- **Isolation**: each agent gets `createSubagentContext`; `setAppState` is a no-op for async agents so `setAppStateForTasks` reaches the root store (`src/Tool.ts:180-192`); `localDenialTracking` replaces the shared denial counter (`src/Tool.ts:283`).
- **Spawn and run**: `runAgent.ts` (35 KB), `agentToolUtils.ts`, `agentMemory.ts` and `agentMemorySnapshot.ts` for per-agent memory, `agentColorManager.ts` for UI colour.
- **Fork/resume**: `forkSubagent.ts` reuses the parent's rendered system prompt to keep the prompt cache warm (`renderedSystemPrompt`, `src/Tool.ts:299`); `resumeAgent.ts` continues a finished agent; `src/tasks/RemoteAgentTask.tsx` is the remote variant.
- **Concurrency**: `isConcurrencySafe` gates parallel calls (`src/Tool.ts:402`); `spawnMultiAgent.ts` (`src/tools/shared/`) launches several; `TeamCreate`/`TeamDelete`/`SendMessage` plus the `TeammateIdle` hook form multi-agent ("swarm") mode.
- **Per-agent tool policy**: `src/constants/tools.ts` exports `ALL_AGENT_DISALLOWED_TOOLS`, `CUSTOM_AGENT_DISALLOWED_TOOLS`, `ASYNC_AGENT_ALLOWED_TOOLS`, `COORDINATOR_MODE_ALLOWED_TOOLS` (re-exported at `src/tools.ts:99`).
- **Definitions from disk**: `loadAgentsDir.ts` (26 KB) — markdown plus frontmatter; `/agents` generates them (`src/components/agents/generateAgent.ts`).
- **Results**: the final message becomes the tool result; the transcript path is on disk (`getAgentTranscriptPath()`) and handed to `SubagentStop` as `agent_transcript_path`.
- **Background agents**: polled with `TaskOutput`; runner `src/tasks/LocalAgentTask.tsx` (82 KB).

→ **AxCode:** `packages/core/src/agent.ts` plus `packages/core/src/tool/plugin/`; task registry in `packages/core/src/job.ts` and `packages/core/src/automation.ts`.

---

## 7. Background processes and long-running commands

- Entry points: Bash `run_in_background`; auto-backgrounding after 15 s in assistant mode (`src/tools/BashTool/BashTool.tsx:57`); agents run as tasks and auto-background after **120 000 ms** when `CLAUDE_AUTO_BACKGROUND_TASKS` or the `tengu_auto_background_agents` gate is on (`getAutoBackgroundMs()`, `src/tools/AgentTool/AgentTool.tsx:72-77`).
- Task implementations (`src/tasks/`): `LocalShellTask.tsx` (66 KB), `LocalAgentTask.tsx`, `LocalMainSessionTask.ts`, `RemoteAgentTask.tsx`, `InProcessTeammateTask.tsx`, `DreamTask.ts`; `types.ts`, `guards.ts`, `pillLabel.ts` for the UI, `killShellTasks.ts` for teardown.
- Output capture: `TaskOutput` (`src/utils/task/TaskOutput.ts`) buffers stdout/stderr, spills to disk (`spillToDisk()`, `src/utils/task/diskOutput.ts`, `getTaskOutputPath`), tail-truncates with `EndTruncatingAccumulator`.
- Retrieval: the `TaskOutput` tool (block or snapshot) and `Read` on the output file — the Bash prompt says "use Read to read the output later" (`BashTool.tsx:241`).
- Termination: `TaskStop` → `stopTask()` (`src/tasks/stopTask.ts`).
- Interrupt semantics: `interruptBehavior` decides whether a new user message cancels or waits (`src/Tool.ts:416`).
- Background contexts cannot prompt: `shouldAvoidPermissionPrompts` auto-denies (`src/Tool.ts:133`).

→ **AxCode:** `packages/core/src/job.ts`, `packages/core/src/pty.ts`, `packages/process-daemon`, and the `automation` package for scheduled work.

---

## 8. Numbers worth copying

| Constant | Value | Where |
|---|---|---|
| Bash default timeout | 120 000 ms | `src/utils/timeouts.ts:2` |
| Bash max timeout | 600 000 ms | `:3` |
| Bash auto-background budget | 15 000 ms | `BashTool.tsx:57` |
| Bash progress display | 2 000 ms | `:55` |
| Read max lines | 2 000 | `FileReadTool/prompt.ts:13` |
| Read max file size | 256 KB | `FileReadTool/limits.ts` (`MAX_OUTPUT_SIZE`) |
| Read max output tokens | 25 000 | `limits.ts:16` |
| PDF pages per Read | 20 | `FileReadTool.ts:240` |
| Hook tool timeout | 10 min | `utils/hooks.ts:166` |
| SessionEnd hook timeout | 1 500 ms | `:175` |
| Auto-compact buffer | 13 000 tokens | `autoCompact.ts:62` |
| Compaction summary reserve | 20 000 tokens | `:30` |
| Manual compaction reserve | 3 000 tokens | `:65` |
| WebFetch cache TTL | 15 min | `WebFetchTool/prompt.ts:11` |
| TodoWrite result cap | 100 000 chars | `TodoWriteTool.ts:34` |

---

## 9. Not present

Looked for, did **not** find in this export:

- **14 registry-referenced tool directories** — `MonitorTool`, `SendUserFileTool`, `PushNotificationTool`, `SubscribePRTool`, `SuggestBackgroundPRTool`, `TungstenTool`, `VerifyPlanExecutionTool`, `CtxInspectTool`, `TerminalCaptureTool`, `WebBrowserTool`, `SnipTool`, `ListPeersTool`, `WorkflowTool`, `OverflowTestTool` are named in `src/tools.ts` but their sources are compiled out of this build.
- **A `MultiEdit` tool** — edits are single `old_string`/`new_string` pairs (`FileEditTool/types.ts:6`).
- **A notebook read tool** — `Read` covers `.ipynb`.
- **A git tool** — git work goes through Bash plus `src/tools/shared/gitOperationTracking.ts`.
- **A dedicated undo/checkpoint tool** — file history is internal (`src/utils/fileHistory.ts`), reached through `/rewind`.
- **Per-tool timeout settings** — only hooks carry `timeout`; Bash timeouts are env vars.
- **JSON-Schema input definitions for built-ins** — zod only (`Tool.inputSchema`); `inputJSONSchema` exists for MCP tools (`src/Tool.ts:397`).
- **Windows sandbox enforcement** — the schema and adapter describe macOS/Linux mechanisms; no Windows path is visible.
- **A user-facing hook event for model streaming** — hooks fire at lifecycle boundaries only; the closest is `postSamplingHooks.ts`, which is internal and not in `HOOK_EVENTS`.

---

*Read-only pass on the reference tree. No builds, no commits, no edits outside this file.*