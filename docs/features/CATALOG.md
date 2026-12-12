# CATALOG — capability inventory: Claude Code vs OpenClaw vs us

What this is: one deduplicated inventory of every user-facing and engine-facing capability found in two reference products, row by row, with a verdict on whether AxCode already ships it. Reference document, not a plan. No capability here is invented: every row is traceable to a line in one of the eight raw reports under `docs/features/raw/`.

Sources:

- **Claude Code** — the exported/decompiled tree at `D:\apps\Jewish-Code\features\claude-code-main` (1906 files, ~31 MB, 1332 `.ts` + 552 `.tsx`). The export carries no version or date stamp; it was read as-is. Cited as `claude-code: <path>:<line>`.
- **OpenClaw** — `D:\apps\Jewish-Code\features\openclaw-main`, package `openclaw` version **2026.12.10** (`package.json:2-3`). Cited as `openclaw: <path>:<line>`, or `openclaw: <path>` where the raw report cited a document heading instead of a line.
- Snapshot date for this catalog: **2026-12-13**.

## How to read the status column

`Ours today` is graded against **raw/08-ours-current-surface.md only**, which is the authority on our side. It was read from the `opencode-app` tree and names the file each claim came from. Nothing here is graded from memory, from the other two products' docs, or from what "should" exist.

- **have** — the capability exists and is reachable today. Explanation is at most four words.
- **partial** — the substrate, config key, handler or plugin exists but the named surface does not. "partial — fs handlers only" means the server can touch files; it does not mean a Read/Edit/Write tool pair ships. This grade also covers "exists in one client but not the other" and "exists as config, no UI".
- **missing** — not found in `08`. Absence in `08` is stated as absence, not inferred from silence in the other reports.

If a row's product behaviour and our behaviour disagree in kind rather than degree, the row says so.

## How to read the other columns

- **ID** — `CC-###` or `OC-###`, unique across the file. Merged rows keep the primary product's ID and list both sources.
- **Source** — the raw report's citation, verbatim. Merged rows list both, Claude Code first.
- **Landing spot** — which of our packages the capability belongs to: `packages/core`, `packages/server`, `packages/app`, `packages/cli`, `packages/schema`, `rune features/*`, or `new` for a subsystem that has no home yet.

Sections are ordered: agent tools · permissions and sandbox · commands and slash surface · skills · plugins and marketplaces · hooks and automation · context and memory · models and providers · sessions and runtime · MCP and integrations · input and transcript UI · settings, config and keybindings · sessions/files/cost UI · auth, secrets and trust · deploy, ops and diagnostics · multi-client, remote and mobile · voice and media.

---

## 1. Agent tools

### Claude Code — the tool registry

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-001 | `Agent` (legacy `Task`) | Spawns a subagent with its own prompt, tools and transcript | `claude-code: src/tools/AgentTool/AgentTool.tsx` | have — subagent jobs, depth, Continue | `packages/core` |
| CC-002 | `TaskOutput` | Blocks or snapshots a background task's output | `claude-code: src/tools/TaskOutputTool/TaskOutputTool.tsx` | have — job service and listing | `packages/core` |
| CC-003 | `Bash` | Runs a shell command foreground or detached | `claude-code: src/tools/BashTool/BashTool.tsx` | have — shell tool plus pty | `packages/core` |
| CC-004 | `PowerShell` | Native Windows shell tool parallel to Bash | `claude-code: src/tools/PowerShellTool/PowerShellTool.tsx` | missing — one shell only | `new` |
| CC-005 | `Glob` | Pattern file match, results sorted by mtime | `claude-code: src/tools/GlobTool/GlobTool.ts` | have — ripgrep-backed search tool | `packages/core` |
| CC-006 | `Grep` | ripgrep content search with glob/context/mode flags | `claude-code: src/tools/GrepTool/GrepTool.ts:33` | have — ripgrep search tool | `packages/core` |
| CC-007 | `Read` | Reads text, images, PDFs and notebooks | `claude-code: src/tools/FileReadTool/FileReadTool.ts` | have — filesystem tool path | `packages/core` |
| CC-008 | `Edit` | Exact-string replacement inside a file | `claude-code: src/tools/FileEditTool/FileEditTool.ts` | have — file mutation tool | `packages/core` |
| CC-009 | `Write` | Creates or overwrites a file | `claude-code: src/tools/FileWriteTool/FileWriteTool.ts` | have — file write tool | `packages/core` |
| CC-010 | `NotebookEdit` | Replaces, inserts or deletes a Jupyter cell | `claude-code: src/tools/NotebookEditTool/NotebookEditTool.ts` | missing — no notebook tool | `new` |
| CC-011 | `WebFetch` | Fetches a URL, converts HTML to markdown, answers a prompt over it | `claude-code: src/tools/WebFetchTool/WebFetchTool.ts` | have — html-to-markdown fetch | `packages/core` |
| CC-012 | `WebSearch` | Provider-side web search | `claude-code: src/tools/WebSearchTool/WebSearchTool.ts` | have — selectable search provider | `packages/core` |
| CC-013 | `TodoWrite` | Replaces the session todo list wholesale | `claude-code: src/tools/TodoWriteTool/TodoWriteTool.ts:13` | have — todo tool and panel | `packages/core` |
| CC-014 | Task list v2 (`TaskCreate/Get/Update/List`) | Multi-item task list that replaces TodoWrite when enabled | `claude-code: src/tools/Task*/` | missing — no task-list tool | `new` |
| CC-015 | `TaskStop` | Kills a running background task | `claude-code: src/tools/TaskStopTool/TaskStopTool.ts` | partial — job service, no stop | `packages/core` |
| CC-016 | `AskUserQuestion` | Structured multi-question prompt with per-option previews | `claude-code: src/tools/AskUserQuestionTool/AskUserQuestionTool.tsx` | partial — question dock only | `packages/app` |
| CC-017 | `Skill` | Loads a `SKILL.md` body into context and registers its hooks | `claude-code: src/tools/SkillTool/SkillTool.ts` | have — skills resolved server-side | `packages/core` |
| CC-018 | `EnterPlanMode` | Model-initiated switch into read-only plan mode | `claude-code: src/tools/EnterPlanModeTool/EnterPlanModeTool.ts` | partial — plan plugin only | `packages/core` |
| CC-019 | `ExitPlanMode` | Submits the written plan for approval, restores prior mode | `claude-code: src/tools/ExitPlanModeTool/ExitPlanModeV2Tool.ts` | missing — no plan approval | `packages/app` |
| CC-020 | `EnterWorktree` / `ExitWorktree` | Creates or leaves a git worktree sandbox | `claude-code: src/tools/EnterWorktreeTool/` | partial — worktree config and flag | `packages/core` |
| CC-021 | `Config` tool | Lets the model read and write settings | `claude-code: src/tools/ConfigTool/ConfigTool.ts` | missing — settings via CLI/UI | `new` |
| CC-022 | `LSP` | Definitions, references and diagnostics from language servers | `claude-code: src/tools/LSPTool/LSPTool.ts` | partial — lsp config, no tool | `packages/core` |
| CC-023 | `SendMessage` | Messages another agent or teammate | `claude-code: src/tools/SendMessageTool/SendMessageTool.ts` | missing — no agent messaging | `new` |
| CC-024 | `TeamCreate` / `TeamDelete` | Manages multi-agent teams | `claude-code: src/tools/TeamCreateTool/` | missing — no team model | `new` |
| CC-025 | `ToolSearch` | Keyword-searches deferred tools and loads their schemas | `claude-code: src/tools/ToolSearchTool/ToolSearchTool.ts` | partial — Code Mode catalogue | `packages/core` |
| CC-026 | `ListMcpResources` / `ReadMcpResource` | Lists and reads MCP resources across servers | `claude-code: src/tools/ListMcpResourcesTool/` | missing — resources unused | `packages/core` |
| CC-027 | `StructuredOutput` | Schema-constrained final answer for SDK/print paths | `claude-code: src/tools/SyntheticOutputTool/SyntheticOutputTool.ts:20` | missing — `--format json` only | `packages/core` |
| CC-028 | `SendUserMessage` (`Brief`) | Long-form message to the user outside the transcript | `claude-code: src/tools/BriefTool/BriefTool.ts` | missing — no out-of-band channel | `new` |
| CC-029 | `Sleep` | Explicit wait inside a turn | `claude-code: src/tools/SleepTool/` | missing — no sleep tool | `packages/core` |
| CC-030 | `CronCreate/Delete/List` | The model schedules recurring runs | `claude-code: src/tools/ScheduleCronTool/*` · `openclaw: src/agents/tools/cron-tool.ts` | have — automation tool and page | `packages/core` |
| CC-031 | `RemoteTrigger` | Triggers a remote agent run | `claude-code: src/tools/RemoteTriggerTool/` | missing — no remote trigger | `new` |
| CC-032 | `REPL` | Batches many tool calls inside one VM context | `claude-code: src/tools/REPLTool/` | partial — Code Mode batching | `packages/core` |
| CC-033 | MCP tool materialisation | Each server tool becomes `mcp__server__tool` | `claude-code: src/services/mcp/mcpStringUtils.ts:40` | have — MCP tools via CodeMode | `packages/core` |
| CC-034 | Tool capability flags | Read-only, concurrency-safe, destructive, interrupt behaviour per tool | `claude-code: src/Tool.ts:402` | partial — tool schema only | `packages/schema` |
| CC-035 | Result size cap with spill | Oversized results spill to a file, model gets preview plus path | `claude-code: src/Tool.ts:466` · `claude-code: src/utils/toolResultStorage.ts` | partial — `tool_output` truncation | `packages/core` |
| CC-036 | Deferred tool loading | `shouldDefer`/`alwaysLoad` plus `searchHint` keeps schemas out of turn 1 | `claude-code: src/Tool.ts:442` | missing — all schemas loaded | `packages/core` |
| CC-037 | Bash auto-backgrounding | Blocking call moves to background after 15 s, progress UI at 2 s | `claude-code: src/tools/BashTool/BashTool.tsx:57` | partial — background jobs exist | `packages/core` |
| CC-038 | Bash timeout contract | 120 s default, 600 s ceiling, both env-overridable | `claude-code: src/utils/timeouts.ts:2` | missing — no per-call timeout | `packages/core` |
| CC-039 | Read hard limits | 2000 lines, 256 KB total, 25 000 output tokens, throw before/after | `claude-code: src/tools/FileReadTool/prompt.ts:13` | partial — generic output caps | `packages/core` |
| CC-040 | Read dedupe stub | Unchanged re-read returns a stub instead of content | `claude-code: src/tools/FileReadTool/prompt.ts:10` | missing — always re-reads | `packages/core` |
| CC-041 | Edit safety contract | Requires a prior read, enforces uniqueness, detects staleness | `claude-code: src/tools/FileEditTool/prompt.ts:5` | missing — no pre-read gate | `packages/core` |
| CC-042 | Write refuses unread overwrite | Will not clobber a file the model has not read | `claude-code: src/tools/FileWriteTool/FileWriteTool.ts` | missing — overwrites freely | `packages/core` |
| CC-043 | WebFetch cache and redirects | 15-minute per-URL cache, cross-host redirects reported not followed | `claude-code: src/tools/WebFetchTool/prompt.ts:11` | missing — no fetch cache | `packages/core` |
| CC-044 | Shell security analysis | AST parse, command splitting, path and sed validation before permission | `claude-code: src/utils/bash/ast.ts` | partial — shell parse and scan | `packages/core` |

### OpenClaw — the agent toolbox

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-001 | Session tools | create, list, search, history, send, spawn, yield, status, control, handoff | `openclaw: src/agents/tools/sessions-create-tool.ts` | partial — session API, no tools | `packages/core` |
| OC-002 | `message` tool | Sends into channels with threading, idempotency and scheduled send | `openclaw: src/agents/tools/message-tool-execution.ts` | partial — Telegram/Discord bots | `packages/server` |
| OC-003 | `web_search` / `web_fetch` | Guarded fetch with thin-content retry and citation redirect | `openclaw: src/agents/tools/web-guarded-fetch.ts` | partial — fetch, no guard | `packages/core` |
| OC-004 | `terminal` tool | PTY-backed terminal the model drives | `openclaw: src/agents/tools/terminal-tool.ts` | have — pty and persistent-pty | `packages/core` |
| OC-005 | Process management | Exec runner, bounded queues, cgroups, kill-tree, orphan reaping | `openclaw: src/process/exec.ts` | partial — shell exec only | `packages/core` |
| OC-006 | Computer-use and screen tools | Screen snapshot and pointer/keyboard control | `openclaw: src/agents/tools/computer-tool.ts` | missing — no computer use | `new` |
| OC-007 | Browser tools | Browser lifecycle plus CDP through a browser plugin | `openclaw: src/browser-lifecycle-cleanup.ts` | partial — browser pane plugin | `packages/gui-plugins` |
| OC-008 | Media generation tools | Image, video and music generation as tools | `openclaw: src/agents/tools/image-generate-tool.ts` | partial — `generate` handler only | `packages/core` |
| OC-009 | `pdf` tool | Native PDF reading and document extraction | `openclaw: src/agents/tools/pdf-tool.ts` | missing — no pdf tool | `packages/core` |
| OC-010 | Gateway / nodes / portal tools | Model drives gateway methods, node commands and previews | `openclaw: src/agents/tools/gateway-tool.ts` | partial — machine and panel CLIs | `packages/core` |
| OC-011 | Interaction tools | ask-user, decision, progress card, task suggestions | `openclaw: src/agents/tools/ask-user-tool.ts` | partial — question dock only | `packages/app` |
| OC-012 | Agent and plugin tools | agents list/wait, skill library, plugins reload, delegate | `openclaw: src/agents/tools/agents-list-tool.ts` | missing — no agent tools | `new` |
| OC-013 | Secrets / identity / TTS / theme / presence tools | Model-facing wrappers over host subsystems | `openclaw: src/agents/tools/secrets-tool.ts` | missing — no such tools | `new` |
| OC-014 | No first-class file tools | File read/write/edit/git are delegated to coding backends instead | `openclaw: src/agents/cli-runner` | have — native file tools instead | `packages/core` |
| OC-015 | Tool substrate in the plugin SDK | file access, SSRF, exec approvals, concurrency, async lock, delivery queue, cron store, websocket | `openclaw: packages/plugin-sdk/src/core.ts` | partial — plugin effect registries | `packages/core` |
| OC-016 | Tool-call repair | Repairs malformed model tool calls before dispatch | `openclaw: packages/tool-call-repair/src/index.ts` | missing — no repair pass | `packages/core` |
| OC-017 | Dispatcher tools | One tool that fans out to other tools | `openclaw: packages/agent-core/src/dispatch-call.ts` | missing — no dispatcher | `packages/core` |
| OC-018 | Tool repeat guard | Notes the third identical call, blocks the twentieth, ends the turn | `openclaw: packages/agent-core/src/tool-repeat-guard.ts` | missing — no repeat guard | `packages/core` |
| OC-019 | Assistant repetition guard | Detects degenerate looping output | `openclaw: packages/agent-core/src/assistant-repetition-guard.ts` | missing — no such guard | `packages/core` |
| OC-020 | Tool interruption registry | Only admitted calls are interruptible; raises on new user message | `openclaw: packages/agent-core/src/tool-interruption.ts:56` | partial — abort signal only | `packages/core` |

---

## 2. Permissions and sandbox

### Claude Code — modes, rules, pipeline

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-045 | Permission modes | default, acceptEdits, plan, bypassPermissions, dontAsk, auto | `claude-code: src/types/permissions.ts:32` | partial — allow/deny/ask plus `--auto` | `packages/core` |
| CC-046 | Rule syntax `Tool(content)` | Tool-wide, exact, prefix-wildcard, path-glob and domain rules | `claude-code: src/utils/permissions/permissionRuleParser.ts:85` | have — action/resource/effect rules | `packages/schema` |
| CC-047 | MCP rule forms | `mcp__server`, `mcp__server__*`, `mcp__server__tool` | `claude-code: src/utils/permissions/permissions.ts:238` | partial — same pipeline, no forms | `packages/core` |
| CC-048 | Agent deny rule | `Agent(<type>)` denies one subagent type | `claude-code: src/utils/permissions/permissions.ts:308` | missing — no agent-type rule | `packages/core` |
| CC-049 | Legacy name normalisation | Old `Task` rules still match `Agent` | `claude-code: src/utils/permissions/permissionRuleParser.ts:31` | missing — no alias layer | `packages/core` |
| CC-050 | Settings source precedence | user → project → local → flag → policy, lowest to highest | `claude-code: src/utils/settings/constants.ts:7` | have — global and project layers | `packages/core` |
| CC-051 | Evaluation pipeline | 11 ordered steps from abort check to passthrough-ask | `claude-code: src/utils/permissions/permissions.ts:1158` | partial — ordered rules, fewer steps | `packages/core` |
| CC-052 | Await-required carve-out | `requiresUserInteraction` asks even in bypass mode | `claude-code: src/utils/permissions/permissions.ts:1231` | missing — bypass wins | `packages/core` |
| CC-053 | Protected-path safety check | `.git/`, `.claude/`, shell configs always ask | `claude-code: src/utils/permissions/filesystem.ts:620` | partial — guardrail rules | `packages/core` |
| CC-054 | Decision reasons | Every decision carries rule/mode/hook/sandbox/classifier provenance | `claude-code: src/types/permissions.ts:250` | missing — no reason on reply | `packages/schema` |
| CC-055 | Dangerous-rule handling | Detects over-broad allow rules, strips them for auto mode, restores | `claude-code: src/utils/permissions/permissionSetup.ts:351` | missing — no rule audit | `packages/core` |
| CC-056 | Shadowed-rule detection | Flags allow rules made dead by a deny | `claude-code: src/utils/permissions/shadowedRuleDetection.ts` | missing — no detection | `packages/core` |
| CC-057 | Permission updates | addRules/replaceRules/removeRules/setMode/addDirectories with destinations | `claude-code: src/utils/permissions/PermissionUpdateSchema.ts:42` | partial — once/always/reject only | `packages/schema` |
| CC-058 | Suggestion generation | Per-tool suggested rules shipped on the ask decision | `claude-code: src/utils/permissions/filesystem.ts:1414` | missing — no suggestions | `packages/core` |
| CC-059 | Auto-approve mode | Anything not explicitly denied is approved | `claude-code: src/utils/permissions/PermissionMode.ts:42` | have — `--auto`, `--yolo` | `packages/cli` |
| CC-060 | Bash allow classifier | Matches a command against known-safe patterns | `claude-code: src/utils/permissions/bashClassifier.ts` | missing — no classifier | `packages/core` |
| CC-061 | Auto-mode LLM judge | Two-stage fast-then-thinking classifier over the transcript | `claude-code: src/utils/permissions/yoloClassifier.ts` | missing — no classifier mode | `new` |
| CC-062 | Denial tracking | Stops asking after N denials | `claude-code: src/utils/permissions/denialTracking.ts` | missing — asks every time | `packages/core` |
| CC-063 | Permission explainer | Risk level plus explanation shown in the prompt | `claude-code: src/utils/permissions/permissionExplainer.ts` | missing — no explanation text | `packages/app` |
| CC-064 | Workspace trust gate | Enumerates what would run code in a directory before trusting it | `claude-code: src/components/TrustDialog/utils.ts:8` | missing — no trust dialog | `packages/app` |
| CC-065 | Trust persistence | `hasTrustDialogAccepted` per project, checked before hooks run | `claude-code: src/utils/config.ts:111` | missing — no trust state | `packages/core` |
| CC-066 | Bypass kill-switch | Disables bypass mode on a signal, with its own module | `claude-code: src/utils/permissions/bypassPermissionsKillswitch.ts` | missing — no kill-switch | `packages/core` |
| CC-067 | Sandbox settings | enable, failIfUnavailable, autoAllowBashIfSandboxed, allowUnsandboxedCommands | `claude-code: src/entrypoints/sandboxTypes.ts:94` | missing — no OS sandbox | `new` |
| CC-068 | Sandbox network policy | allowed domains, unix sockets, local binding, proxy ports | `claude-code: src/entrypoints/sandboxTypes.ts:14` | missing — no network policy | `new` |
| CC-069 | Sandbox filesystem policy | allow/deny read and write merged from permission rules | `claude-code: src/entrypoints/sandboxTypes.ts:47` | missing — rules only, no mounts | `new` |
| CC-070 | Sandbox settings self-protection | Settings files are always deny-write inside the sandbox | `claude-code: src/utils/sandbox/sandbox-adapter.ts:235` | missing — no sandbox writes | `new` |
| CC-071 | Per-command sandbox decision | `shouldUseSandbox` decides per Bash call; overrides recorded | `claude-code: src/tools/BashTool/shouldUseSandbox.ts` | missing — all commands unconfined | `packages/core` |
| CC-072 | Guardrail plugin | Pre-flight stop on secret-file reads and destructive commands | `claude-code: src/entrypoints/sandboxTypes.ts` | have — guardrail plugin and config | `packages/core` |
| CC-073 | Policy layer | Provider/tool/integration access policy with managed policy support | `claude-code: src/utils/settings/managedPath.ts:8` | have — `policies` and managed policy | `packages/core` |

### OpenClaw — trust boundary, approvals, sandbox backends

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-021 | Stated trust boundary | One trust boundary per gateway; adversarial users explicitly unsupported | `openclaw: docs/gateway/security/trust-model.md` | partial — implicit single-user model | `new` |
| OC-022 | Permission mode ladder | Read only / Ask me / Auto-review / Full access | `openclaw: GLOSSARY.md:53` | partial — allow/deny/ask, no ladder | `packages/core` |
| OC-023 | Session visibility scopes | `tools.sessions.visibility` = all, agent, self, tree | `openclaw: docs/gateway/security/trust-model.md` | missing — sessions unscoped | `packages/core` |
| OC-024 | Agent-to-agent control | `tools.agentToAgent.enabled` default true, with allowlist | `openclaw: docs/gateway/security/trust-model.md` | missing — subagents cannot message | `packages/core` |
| OC-025 | Approval subsystem | CLI, Gateway RPC, in-chat approvals and auto-review in one model | `openclaw: docs/cli/approvals.md` | partial — app dock only | `packages/server` |
| OC-026 | Exec approvals | Per-command approval policy with an advanced tier | `openclaw: docs/tools/exec-approvals.md` | missing — tool-level only | `packages/core` |
| OC-027 | Elevated exec | Out-of-sandbox escape hatch, operator-gated | `openclaw: docs/tools/elevated.md` | missing — no sandbox to escape | `new` |
| OC-028 | Denial semantics as contract | A denial stops the run; retry shape is tested | `openclaw: qa/scenarios/personal/approval-denial-stop.yaml` | partial — reject returns, run continues | `packages/core` |
| OC-029 | Policy as code | Scopes, rules, findings, attestations, running checks | `openclaw: docs/cli/policy.md` | partial — `policies` config only | `packages/core` |
| OC-030 | Sandbox backend matrix | Docker, Podman, OpenShell, Crabbox, SSH behind one contract | `openclaw: docs/gateway/sandboxing/supported-capability-matrix.md` | missing — no sandbox backends | `new` |
| OC-031 | Sandbox scope and modes | Mode selection, per-agent scope, multi-mount layout | `openclaw: docs/gateway/sandboxing/modes-scope-and-backend.md` | missing — nothing to scope | `new` |
| OC-032 | What gets sandboxed | Explicit containment surface per tool and operation | `openclaw: docs/gateway/sandboxing/what-gets-sandboxed.md` | missing — no containment | `new` |
| OC-033 | Sandbox setup command | One-time `setupCommand` run per container image | `openclaw: docs/gateway/sandboxing/setup-command.md` | missing — no image provisioning | `new` |
| OC-034 | Sandbox vs policy vs elevated | Three mechanisms documented apart to stop conflation | `openclaw: docs/gateway/sandbox-vs-tool-policy-vs-elevated.md` | missing — only rules exist | `new` |
| OC-035 | Tool policy per agent | Allow/deny per tool, per agent | `openclaw: docs/gateway/security/tool-permissions.md` | have — per-agent `permissions` | `packages/core` |
| OC-036 | `$include` confinement | Config includes restricted to the config directory unless allowlisted | `openclaw: .env.example` | missing — no include mechanism | `packages/schema` |
| OC-037 | Secure file operations | Guarded JS paths; documents its own unavailable cases | `openclaw: docs/gateway/security/secure-file-operations.md` | missing — no guarded FS layer | `packages/core` |
| OC-038 | Rate limiting | Request throttling on gateway surfaces | `openclaw: docs/gateway/security/rate-limiting.md` | missing — no limiter | `packages/server` |
| OC-039 | Managed egress proxy | Secrets never handed to the model process; proxy enforced by lint | `openclaw: docs/security/network-proxy.md` | missing — direct egress | `new` |
| OC-040 | SSRF boundary | Net-policy classification plus a dedicated CodeQL boundary | `openclaw: packages/net-policy/src/index.ts:1` | missing — no SSRF guard | `packages/core` |
| OC-041 | Browser control risk surface | Separate security doc and policy for browser automation | `openclaw: docs/gateway/security/browser-control.md` | missing — no browser automation | `new` |
| OC-042 | Network exposure runbook | Pre-flight and rollback before changing remote access | `openclaw: docs/gateway/security/exposure-runbook.md` | missing — no exposure model | `new` |
| OC-043 | Hardened baseline | Documented hardened deployment baselines | `openclaw: docs/gateway/security/hardened-baseline.md` | missing — no baseline doc | `new` |
| OC-044 | Memory single-slot plugin | Only one memory plugin active at a time | `openclaw: VISION.md` | missing — no memory plugin slot | `new` |

---

## 3. Commands and slash surface

### Claude Code — built-in slash commands

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-074 | `/clear` (`reset`, `new`) | Drops history and frees context | `claude-code: src/commands/clear/index.ts:11` | have — `/new` | `packages/app` |
| CC-075 | `/compact` | Compacts the transcript, accepts custom instructions | `claude-code: src/commands/compact/index.ts:5` | have — `/compact` | `packages/core` |
| CC-076 | `/context` | Coloured grid of context usage by category | `claude-code: src/commands/context/index.ts:5` · `claude-code: src/components/ContextVisualization.tsx` | partial — usage panel only | `packages/app` |
| CC-077 | `/cost` | Session cost, duration and per-model split | `claude-code: src/commands/cost/index.ts:9` · `claude-code: src/components/StatusLine.tsx` | have — usage dialog and `stats` | `packages/app` |
| CC-078 | `/files` | Lists files currently in context | `claude-code: src/commands/files/index.ts:4` | missing — not exposed | `packages/core` |
| CC-079 | `/rewind` (`checkpoint`) | Restores code and conversation to an earlier point | `claude-code: src/commands/rewind/index.ts:4` · `claude-code: src/components/MessageSelector.tsx` | partial — revert, no file checkpoints | `packages/core` |
| CC-080 | `/rename` | Renames the current conversation | `claude-code: src/commands/rename/index.ts:4` | have — rename and title | `packages/app` |
| CC-081 | `/export` | Exports conversation to file or clipboard | `claude-code: src/commands/export/index.ts:4` | have — export dialog, CLI export | `packages/cli` |
| CC-082 | `/copy` | Copies last message or a picked block | `claude-code: src/commands/copy/index.ts:8` | partial — no copy command | `packages/app` |
| CC-083 | `/branch` (`fork`) | Branches the conversation at a point | `claude-code: src/commands/branch/index.ts:5` | have — fork dialog | `packages/core` |
| CC-084 | `/tag` | Toggles a searchable session tag | `claude-code: src/commands/tag/index.ts:4` | missing — no session tags | `packages/core` |
| CC-085 | `/btw` | Side question that does not pollute context | `claude-code: src/commands/btw/index.ts:4` | missing — no side channel | `packages/core` |
| CC-086 | `/summary` | Summarises the conversation | `claude-code: src/commands.ts:250` | partial — compaction only | `packages/core` |
| CC-087 | `/insights` | Session analytics report | `claude-code: src/commands.ts:190` | partial — `stats` CLI | `packages/cli` |
| CC-088 | `/model` | Model picker | `claude-code: src/commands/model/index.ts:6` | have — client-builtin `/model` | `packages/app` |
| CC-089 | `/effort` | Thinking effort low→max | `claude-code: src/commands/effort/index.ts:5` | partial — `--thinking` flag | `packages/core` |
| CC-090 | `/fast` | Toggles fast mode | `claude-code: src/commands/fast/index.ts:9` | partial — model speed variants | `packages/core` |
| CC-091 | `/plan` | Enters plan mode or views the plan | `claude-code: src/commands/plan/index.ts:4` | partial — plan plugin only | `packages/core` |
| CC-092 | `/advisor` | Configures a second advisor model | `claude-code: src/commands/advisor.ts:97` | missing — no advisor model | `packages/core` |
| CC-093 | `/permissions` (`allowed-tools`) | Rule editor with tabs and recent denials | `claude-code: src/commands/permissions/index.ts:4` | partial — approve/deny, no editor | `packages/app` |
| CC-094 | `/sandbox` | Toggles sandboxing, excludes commands by pattern | `claude-code: src/commands/sandbox-toggle/index.ts:6` | missing — no sandbox | `new` |
| CC-095 | `/vim` | Toggles vim editing mode | `claude-code: src/commands/vim/index.ts:4` | missing — no vim mode | `packages/app` |
| CC-096 | `/voice` | Toggles voice mode | `claude-code: src/commands/voice/index.ts:8` | have — dictation and voice call | `packages/app` |
| CC-097 | `/config` (`settings`) | Searchable settings panel | `claude-code: src/commands/config/index.ts:4` | have — settings shell and search | `packages/app` |
| CC-098 | `/theme` | Theme picker with live preview and syntax toggle | `claude-code: src/commands/theme/index.ts:4` | have — appearance page, picker | `packages/app` |
| CC-099 | `/color` | Sets the prompt bar accent per session | `claude-code: src/commands/color/index.ts:8` | missing — global theme only | `packages/app` |
| CC-100 | `/keybindings` | Opens or creates the keybindings file | `claude-code: src/commands/keybindings/index.ts:5` | have — shortcuts page | `packages/app` |
| CC-101 | `/statusline` | Sets up a command-backed status line | `claude-code: src/commands/statusline.tsx:5` | missing — no status line hook | `packages/app` |
| CC-102 | `/hooks` | Views hook configuration per tool event | `claude-code: src/commands/hooks/index.ts:4` | missing — no hook config UI | `new` |
| CC-103 | `/memory` | Edits memory files | `claude-code: src/commands/memory/index.ts:4` | partial — instructions config only | `packages/app` |
| CC-104 | `/privacy-settings` | Privacy toggles | `claude-code: src/commands/privacy-settings/index.ts:5` | missing — no privacy page | `packages/app` |
| CC-105 | `/terminal-setup` | Installs terminal keybindings and profiles | `claude-code: src/commands/terminalSetup/index.ts:13` | missing — N/A in Electron | `new` |
| CC-106 | `/add-dir` | Adds a working directory | `claude-code: src/commands/add-dir/index.ts:4` | partial — `references` config | `packages/core` |
| CC-107 | `/session` (`remote`) | Remote session URL and QR | `claude-code: src/commands/session/index.ts:5` | have — `pair`, LAN panel | `packages/cli` |
| CC-108 | `/remote-control` (`rc`) | Connects a terminal for remote control | `claude-code: src/commands/bridge/index.ts:13` | partial — panel drives sessions | `packages/server` |
| CC-109 | `/desktop` (`app`) | Continues the session in the desktop app | `claude-code: src/commands/desktop/index.ts:14` | have — desktop shell itself | `packages/app` |
| CC-110 | `/status` | Install and account status | `claude-code: src/commands/status/index.ts:4` | partial — `service status` | `packages/cli` |
| CC-111 | `/doctor` | Diagnoses install and settings | `claude-code: src/commands/doctor/index.ts:5` | missing — `debug` subcommands only | `packages/cli` |
| CC-112 | `/stats` | Usage statistics | `claude-code: src/commands/stats/index.ts:4` | have — `stats` CLI and dialog | `packages/cli` |
| CC-113 | `/mcp` | Enables, disables, reconnects MCP servers | `claude-code: src/commands/mcp/mcp.tsx:63` | partial — `mcp` commands, toggle | `packages/app` |
| CC-114 | `/login` / `/logout` | Sign in and out | `claude-code: src/commands/login/index.ts:7` | have — `auth login/logout` | `packages/cli` |
| CC-115 | `/init` | Scaffolds CLAUDE.md plus skills through subagents | `claude-code: src/commands/init.ts:227` | have — `/init` prompt command | `packages/core` |
| CC-116 | `/review` | Reviews a pull request | `claude-code: src/commands/review.ts:34` | have — `/review` prompt command | `packages/core` |
| CC-117 | `/security-review` | Security review of pending changes | `claude-code: src/commands/security-review.ts:199` | missing — no security prompt | `packages/core` |
| CC-118 | `/diff` | Uncommitted and per-turn diffs in a dialog | `claude-code: src/commands/diff/index.ts:4` | partial — timeline diffs, no dialog | `packages/app` |
| CC-119 | `/tasks` (`bashes`) | Background task list | `claude-code: src/commands/tasks/index.ts:4` | partial — activity chips | `packages/app` |
| CC-120 | `/agents` | Manages agent configs, can generate them | `claude-code: src/commands/agents/index.ts:4` | partial — agent config pages | `packages/app` |
| CC-121 | `/skills` | Lists available skills | `claude-code: src/commands/skills/index.ts:4` | partial — no skills browser | `packages/app` |
| CC-122 | `/plugin` (`plugins`, `marketplace`) | Plugin and marketplace browser | `claude-code: src/commands/plugin/index.tsx:3` | partial — Extensions page, marketplace CLI | `packages/app` |
| CC-123 | `/reload-plugins` | Activates pending plugin changes | `claude-code: src/commands/reload-plugins/index.ts:8` | partial — `/reload` | `packages/cli` |
| CC-124 | `/help` | Help screen and command list | `claude-code: src/commands/help/index.ts:4` | partial — command palette | `packages/app` |
| CC-125 | `/exit` (`quit`) | Leaves the REPL | `claude-code: src/commands/exit/index.ts:4` | have — TUI exit | `rune features/*` |
| CC-126 | Command metadata model | name, aliases, argumentHint, isEnabled, isHidden, whenToUse, availability, immediate, isSensitive | `claude-code: src/types/command.ts:186` | partial — template/description/agent/model | `packages/schema` |
| CC-127 | Three command kinds | `prompt`, `local`, `local-jsx` share one struct | `claude-code: src/types/command.ts:23` | partial — prompt and CLI builtins | `packages/schema` |
| CC-128 | Command assembly order | Bundled skills → plugin → disk → workflows → builtins last | `claude-code: src/commands.ts:449` | partial — plugins then config | `packages/core` |
| CC-129 | Availability gating | `claude-ai` vs `console` auth gating on commands | `claude-code: src/commands.ts:407` | missing — no auth-gated commands | `packages/core` |
| CC-130 | Unknown-command error | `ReferenceError` listing every command and alias | `claude-code: src/commands.ts:704` | partial — "Command not found" | `packages/core` |
| CC-131 | Source annotation in typeahead | Appends `(plugin)`, `(bundled)`, `(workflow)` to descriptions | `claude-code: src/commands.ts:728` | missing — no provenance badge | `packages/app` |
| CC-132 | Progressive argument hint | Grey `[arg2] [arg3]` while typing | `claude-code: src/utils/argumentSubstitution.ts:76` | missing — hint is static | `packages/app` |
| CC-133 | Remote-safe command sets | Separate allowlists for `--remote` and bridge ingress | `claude-code: src/commands.ts:619` | missing — no per-surface allowlist | `packages/core` |
| CC-134 | Feature-flagged builtins | 15 commands exist only under a build flag | `claude-code: src/commands.ts:63` | partial — experimental flags exist | `packages/core` |

### OpenClaw — slash and directive surface

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-045 | Command vs directive vs shortcut | Three kinds, each with its own persistence rules | `openclaw: docs/tools/slash-commands.md` | missing — one uniform kind | `packages/core` |
| OC-046 | Directives | `/think`, `/fast`, `/verbose`, `/trace`, `/reasoning`, `/elevated`, `/exec`, `/model`, `/queue` | `openclaw: docs/tools/slash-commands.md` | partial — `/model`, `/agent` | `packages/core` |
| OC-047 | Inline shortcuts | `/help`, `/commands`, `/status`, `/whoami` | `openclaw: docs/tools/slash-commands.md` | partial — client builtins only | `packages/app` |
| OC-048 | Directive persistence rules | Directive-only messages persist, inline hints do not, except model | `openclaw: docs/tools/slash-commands.md` | missing — no distinction | `packages/core` |
| OC-049 | Command authorisation | `commands.allowFrom` then sender authorisation rules | `openclaw: docs/tools/slash-commands.md` | missing — no command authz | `packages/core` |
| OC-050 | Steering command | `/steer` to inject guidance mid-run | `openclaw: docs/cli/index.md` | partial — queue and steer | `packages/core` |
| OC-051 | Skill-derived commands | Every user-invocable skill becomes `/name` | `openclaw: src/skills/discovery/chat-commands.ts:122` | partial — skills, not slash entries | `packages/core` |
| OC-052 | Reserved command names | Skill names cannot collide with core chat commands | `openclaw: src/skills/discovery/chat-commands.ts:14` | missing — no reservation | `packages/core` |
| OC-053 | Tool dispatch commands | `command-dispatch: tool` bypasses the model into a tool | `openclaw: src/skills/types.ts:75` | missing — all commands are prompts | `packages/core` |
| OC-054 | Explicit skill references | `$skill`-style references expanded in a message | `openclaw: src/skills/discovery/chat-command-invocation.ts:87` | missing — no explicit refs | `packages/core` |
| OC-055 | Plugin CLI commands | Manifest `cliCommands` registers root CLI commands | `openclaw: docs/plugins/manifest.md` | have — plugin registers commands | `packages/cli` |
| OC-056 | Command aliases | Manifest `commandAliases` resolves alternate names | `openclaw: src/plugins/manifest-command-aliases.ts` | missing — no alias map | `packages/core` |
| OC-057 | Command scopes | Declared command scopes checked at registration | `openclaw: src/plugins/commands.required-scopes.test.ts` | missing — no command scopes | `packages/core` |
| OC-058 | Per-agent command visibility | Discovery filters commands by agent allowlist | `openclaw: src/skills/discovery/filter.ts` | partial — per-agent permissions | `packages/core` |
| OC-059 | Completion | Shell completion for the CLI | `openclaw: docs/cli/completion.md` | missing — no completion | `packages/cli` |
| OC-060 | Precomputed help | Help text baked ahead of dispatch | `openclaw: src/cli/precomputed-help-commands.ts` | partial — spec tree only | `packages/cli` |
| OC-061 | JSON output contract | `--json` reserves stdout; failures emit a typed error object | `openclaw: docs/cli/index.md` | partial — `--format json` per command | `packages/cli` |
| OC-062 | Per-command startup policy | Catalogue decides which preflight steps each command needs | `openclaw: src/cli/command-catalog.ts:44` | missing — uniform startup | `packages/cli` |

---

## 4. Skills

### Claude Code — SKILL.md and command files

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-135 | Skill file shapes | `<name>.md` or `<name>/SKILL.md`, subdirs become `:` namespaces | `claude-code: src/skills/loadSkillsDir.ts:452` | partial — folder with `SKILL.md` | `packages/core` |
| CC-136 | Discovery scopes | managed, user, project up to git root, `--add-dir`, plugin | `claude-code: src/skills/loadSkillsDir.ts:78` | partial — local dirs, config paths | `packages/core` |
| CC-137 | Upward directory walk | Walks from cwd to the git root, stopping at `$HOME` | `claude-code: src/utils/markdownConfigLoader.ts:234` | partial — AGENTS.md walk only | `packages/core` |
| CC-138 | Collision precedence | managed > user > project, resolved by concatenation order | `claude-code: src/utils/markdownConfigLoader.ts:378` | missing — no cross-scope order | `packages/core` |
| CC-139 | Frontmatter keys | name, description, allowed-tools, argument-hint, arguments, model, effort, hooks, context, agent, paths, shell | `claude-code: src/skills/loadSkillsDir.ts:239` | partial — name, description, extras | `packages/schema` |
| CC-140 | Argument interpolation | `$ARGUMENTS`, `$0`/`$1`, `$name`, appended when no placeholder | `claude-code: src/utils/argumentSubstitution.ts:94` | partial — template only | `packages/core` |
| CC-141 | Bash interpolation in skills | `!`cmd`` inline and fenced blocks run before the body reaches the model | `claude-code: src/utils/promptShellExecution.ts:69` | missing — no command substitution | `packages/core` |
| CC-142 | Skill body variables | `${CLAUDE_SKILL_DIR}` and `${CLAUDE_SESSION_ID}` expanded in the body | `claude-code: src/skills/loadSkillsDir.ts:362` | missing — no variables | `packages/core` |
| CC-143 | Conditional skills | `paths:` gitignore globs gate a skill until a matching file is touched | `claude-code: src/skills/loadSkillsDir.ts:159` | missing — all skills always visible | `packages/core` |
| CC-144 | Path-triggered discovery | Walks up from a touched file to find `.claude/skills` | `claude-code: src/skills/loadSkillsDir.ts:861` | missing — no file-triggered load | `packages/core` |
| CC-145 | Frontmatter-only token cost | Only name/description/whenToUse counted at load; body read on invoke | `claude-code: src/skills/loadSkillsDir.ts:100` | partial — skills listed in prompt | `packages/core` |
| CC-146 | Model-facing skill list | `- name: description - whenToUse` with budgeted truncation | `claude-code: src/tools/SkillTool/prompt.ts:43` | partial — embedded skill prompts | `packages/core` |
| CC-147 | Skill tool gating | Separate filters for model-invocable vs slash-invocable skills | `claude-code: src/commands.ts:563` | partial — policy filter only | `packages/core` |
| CC-148 | Bundled skills | 17 skills shipped in-binary, some flag-gated, with lazy file extraction | `claude-code: src/skills/bundledSkills.ts:57` · `openclaw: skills/1password/SKILL.md` · `openclaw: extensions/*/openclaw.plugin.json` | have — three embedded skills | `packages/core` |
| CC-149 | MCP-sourced skills | MCP prompts exposed as model-invocable skills | `claude-code: src/commands.ts:547` | partial — MCP prompts as commands | `packages/core` |
| CC-150 | `--bare` mode | Skips all auto-discovery, loads only explicit directories | `claude-code: src/skills/loadSkillsDir.ts:658` | missing — no discovery switch | `packages/cli` |
| CC-151 | Skill hooks | A skill registers hooks for the duration of its invocation | `claude-code: src/utils/hooks/registerSkillHooks.ts` | missing — no per-skill hooks | `packages/core` |
| CC-152 | `skillify` bundled skill | Turns a process into a new skill | `claude-code: src/skills/bundled/skillify.ts:164` | missing — no skill authoring | `packages/core` |

### OpenClaw — skill format, precedence, gating

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-063 | Fixed SKILL.md name | Exactly `SKILL.md` per directory, folder name organisational | `openclaw: src/skills/loading/skill-root-discovery.ts:70` | have — `SKILL.md` or `<name>.md` | `packages/core` |
| OC-064 | Nested skill scan | Up to 6 levels deep, 2 for configured roots | `openclaw: src/skills/loading/skill-root-discovery.ts:28` | partial — flat directories | `packages/core` |
| OC-065 | Skill card | Optional `skill-card.md` up to 256 KiB shipped beside the skill | `openclaw: docs/tools/skills.md` | missing — no skill card | `packages/core` |
| OC-066 | Frontmatter basics | name, description, homepage, user-invocable, disable-model-invocation | `openclaw: src/skills/loading/frontmatter.ts:131` | partial — name and description | `packages/schema` |
| OC-067 | `metadata.openclaw` block | JSON5 metadata: always, skillKey, primaryEnv, emoji, os, requires, install | `openclaw: src/skills/types.ts:23` | missing — no metadata block | `packages/schema` |
| OC-068 | Requirement gating | `requires.bins/anyBins/env/config` decide eligibility | `openclaw: src/skills/types.ts:23` | missing — no eligibility checks | `packages/core` |
| OC-069 | OS filter | `os` is a hard platform filter that `always` cannot override | `openclaw: src/skills/types.ts:23` | missing — no platform filter | `packages/core` |
| OC-070 | Install specs | brew/node/go/uv/download dependency installers declared per skill | `openclaw: src/skills/types.ts:6` | missing — no dependency installer | `new` |
| OC-071 | Nine-tier precedence | extra → plugin → bundled → custodian → workshop → managed → personal → project → workspace | `openclaw: src/skills/loading/workspace-skill-sources.ts:136` | partial — ordered paths, no tiers | `packages/core` |
| OC-072 | Collision reporting | Logs `"<winner> shadows N skills from <loser>"` once per change | `openclaw: src/skills/loading/skill-precedence.ts:12` | missing — silent shadowing | `packages/core` |
| OC-073 | XML skill catalogue | `<available_skills>` block in the system prompt with locations | `openclaw: src/skills/loading/skill-contract.ts:135` | partial — skills in prompt text | `packages/core` |
| OC-074 | Body-on-demand | Model reads the file at `<location>` only when the task matches | `openclaw: src/skills/loading/skill-contract.ts:100` | missing — bodies injected | `packages/core` |
| OC-075 | Budget ladder | 150 skills / 18 000 chars, then compact, then drop, then fewer | `openclaw: src/skills/loading/skill-prompt-limits.ts:10` | missing — no budget ladder | `packages/core` |
| OC-076 | Truncation notice | Warns `Skills truncated: included N of M` with a check command | `openclaw: src/skills/loading/skill-prompt-limits.ts:10` | missing — silent truncation | `packages/core` |
| OC-077 | Skill snapshot | Session-start snapshot with a prompt format version guard | `openclaw: src/skills/types.ts:118` | missing — no snapshot | `packages/core` |
| OC-078 | Discovery caps | 300 candidates per root, 200 skills per source, 256 KB per file | `openclaw: src/skills/loading/skill-root-discovery.ts:21` | missing — unbounded scan | `packages/core` |
| OC-079 | Symlink allowlist | Follows root symlinks only into whitelisted targets | `openclaw: src/skills/loading/workspace-skill-sources.ts:184` | missing — no symlink policy | `packages/core` |
| OC-080 | Three-state check | Inventory, readiness and visibility reported separately | `openclaw: docs/tools/skills.md` | missing — one loaded state | `packages/core` |
| OC-081 | Custodian skill tier | Four admin skills load only for the configured owner agent | `openclaw: custodian-skills/diagnose-gateway/SKILL.md` | missing — no role-gated skills | `packages/core` |
| OC-082 | Skill workshop | Review, edit and undo skills the agent learned from its work | `openclaw: docs/tools/skill-workshop/` | missing — no learned-skill loop | `new` |
| OC-083 | Learnable skill store | Workshop skills per agent directory with name validation | `openclaw: src/skills/loading/workspace-skill-sources.ts:167` | missing — no learned skills | `new` |
| OC-084 | Skill library | Per-profile ownership, team share, immutable revisions, rollback, 64 per session | `openclaw: docs/tools/skills.md` | missing — no library | `new` |
| OC-085 | Personal vs project agents dir | `~/.agents/skills` and `<workspace>/.agents/skills` | `openclaw: src/skills/loading/workspace-skill-roots.ts:63` | partial — `skills` config paths | `packages/core` |
| OC-086 | Skill env overrides | `skills.entries.<key>.{enabled,apiKey,env,config}` per skill | `openclaw: docs/tools/skills.md` | missing — no per-skill config | `packages/schema` |

---

## 5. Plugins and marketplaces

### Claude Code — plugin packages

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-153 | Plugin on-disk shape | `.claude-plugin/plugin.json` plus commands, agents, skills, hooks, `.mcp.json`, `.lsp.json` | `claude-code: src/utils/plugins/pluginLoader.ts:1348` | partial — plugin API, not folders | `packages/core` |
| CC-154 | Manifest schema | name, version, description, author, homepage, repository, license, keywords, dependencies | `claude-code: src/utils/plugins/schemas.ts:884` | partial — id, info, source, bundle | `packages/schema` |
| CC-155 | Component declaration | `commands`/`agents`/`skills` may be paths or inline definitions | `claude-code: src/utils/plugins/schemas.ts:884` | partial — registrations in code | `packages/schema` |
| CC-156 | Plugin-shipped MCP and LSP | `mcpServers` and `lspServers` maps in the manifest | `claude-code: src/utils/plugins/schemas.ts:708` | missing — MCP is user config | `packages/schema` |
| CC-157 | Plugin settings overlay | Manifest `settings` merges into the cascade, allowlisted keys only | `claude-code: src/utils/plugins/pluginLoader.ts:3241` | missing — no settings overlay | `packages/core` |
| CC-158 | `userConfig` prompts | Per-plugin option prompts substituted as `${user_config.X}` | `claude-code: src/utils/plugins/schemas.ts:884` | missing — no plugin config UI | `packages/app` |
| CC-159 | Unknown field tolerance | Unknown top-level manifest fields stripped, nested config kept strict | `claude-code: src/utils/plugins/schemas.ts:876` | missing — strict schema likely | `packages/schema` |
| CC-160 | Plugin command namespacing | `plugin:dir:name`, plugin badge in the description | `claude-code: src/utils/plugins/loadPluginCommands.ts:218` | partial — plugin commands exist | `packages/core` |
| CC-161 | Root variable substitution | `${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}`, `${CLAUDE_SKILL_DIR}` | `claude-code: src/utils/plugins/loadPluginCommands.ts:245` | missing — no plugin root vars | `packages/core` |
| CC-162 | Secret-safe config substitution | Sensitive `userConfig` values resolve to a placeholder in prompts | `claude-code: src/utils/plugins/loadPluginCommands.ts:349` | missing — no placeholder path | `packages/core` |
| CC-163 | Install-state files | `installed_plugins.json` v1/v2 plus `known_marketplaces.json` | `claude-code: src/utils/plugins/schemas.ts:1482` | partial — install lock for marketplace | `packages/core` |
| CC-164 | Install scopes | managed, user, project, local; flag-scope installs never persist | `claude-code: src/utils/plugins/schemas.ts:1506` | partial — global plugin config | `packages/core` |
| CC-165 | Plugin directory layout | `marketplaces/`, `cache/<marketplace>/<plugin>/<version>/`, `data/<id>/` | `claude-code: src/utils/plugins/pluginDirectories.ts:88` | missing — npm/git packages | `packages/core` |
| CC-166 | Seed directories | Read-only pre-baked plugin copies layered under the cache | `claude-code: src/utils/plugins/pluginDirectories.ts:88` | missing — no seed layer | `packages/core` |
| CC-167 | Lifecycle operations | install, uninstall, enable, disable, disable-all, update | `claude-code: src/services/plugins/pluginOperations.ts` | have — list/add/check/update/remove | `packages/cli` |
| CC-168 | Data directory retention | Per-plugin data survives updates, dropped on last uninstall unless kept | `claude-code: src/utils/plugins/pluginDirectories.ts:127` | missing — no per-plugin data dir | `packages/core` |
| CC-169 | Reload activation | In-session reload of pending plugin changes | `claude-code: src/commands/reload-plugins/index.ts:8` | partial — plugins reload on `/reload` | `packages/core` |
| CC-170 | Plugin-only policy | Enterprise policy forcing only plugin-provided skills and agents | `claude-code: src/utils/settings/pluginOnlyPolicy.ts` | missing — no such policy | `packages/core` |
| CC-171 | Marketplace allow/block policy | Strict known, blocked marketplaces, source allow rules | `claude-code: src/utils/plugins/marketplaceHelpers.ts` | missing — no source policy | `packages/core` |
| CC-172 | Impersonation guard | Reserved names must come from Anthropic repos; non-ASCII blocked | `claude-code: src/utils/plugins/schemas.ts:19` | missing — no name guard | `packages/core` |
| CC-173 | Marketplace manifest | name, owner, plugins[], forceRemoveDeletedPlugins, pluginRoot, cross-marketplace deps | `claude-code: src/utils/plugins/schemas.ts:1293` | have — `.claude-plugin/marketplace.json` | `packages/schema` |
| CC-174 | Marketplace entry | name, relative source, category, tags, `strict` flag, partial manifest override | `claude-code: src/utils/plugins/schemas.ts:1254` | partial — adapt to skills/commands | `packages/schema` |
| CC-175 | Marketplace source kinds | url, github, git, npm, file, directory, settings-inline, hostPattern, pathPattern | `claude-code: src/utils/plugins/schemas.ts:906` | partial — catalogs and sources | `packages/core` |
| CC-176 | Plugin source kinds | relative path, npm, pip, url, github, git-subdir sparse clone | `claude-code: src/utils/plugins/schemas.ts:1062` | partial — npm and git packages | `packages/core` |
| CC-177 | Marketplace request surface | Browse, discover, manage, add, per-plugin MCP and failure pages | `claude-code: src/commands/plugin/PluginSettings.tsx:640` | partial — CLI only, no store | `packages/app` |

### OpenClaw — plugin manifests, activation, catalogs

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-087 | Two-file manifest | `openclaw.plugin.json` plus `package.json#openclaw.extensions[]` entry points | `openclaw: extensions/github/openclaw.plugin.json` | partial — package spec, in-code API | `packages/schema` |
| OC-088 | Manifest validated without executing | Native manifest checked statically before any plugin code runs | `openclaw: docs/plugins/manifest.md` | partial — schema before load | `packages/core` |
| OC-089 | Compatible bundle manifests | Auto-detects `plugin.json`, `.codex-plugin`, `.claude-plugin`, `.cursor-plugin` | `openclaw: docs/plugins/manifest.md:14` | partial — Claude marketplace adapt | `packages/core` |
| OC-090 | Multi-entry packages | A package registering several entries becomes `<id>/<entry>` | `openclaw: docs/plugins/manifest.md:248` | missing — one plugin per package | `packages/core` |
| OC-091 | Inline config schema | `configSchema` JSON Schema per plugin, strict | `openclaw: extensions/github/openclaw.plugin.json` | partial — typed plugin context | `packages/schema` |
| OC-092 | Static capability contracts | `contracts.tools[]` and `gatewayMethodDispatch[]` declared ahead of load | `openclaw: extensions/github/openclaw.plugin.json` | missing — runtime registration only | `packages/core` |
| OC-093 | Tool metadata | Per-tool profiles, replay safety, loading mode | `openclaw: extensions/github/openclaw.plugin.json` | missing — no tool metadata | `packages/schema` |
| OC-094 | UI capability declarations | `uiCapabilities`, `uiHints`, `configGroups`, recommended prompts | `openclaw: docs/plugins/manifest.md` | partial — GUI plugin registries | `packages/app` |
| OC-095 | Provider declarations | providers, providerNames, catalog entries, model support and pricing | `openclaw: docs/plugins/manifest.md` | partial — provider registration API | `packages/core` |
| OC-096 | Media provider metadata | Image, video, music and understanding provider metadata blocks | `openclaw: docs/plugins/manifest.md` | missing — no media provider slots | `new` |
| OC-097 | Channel declarations | `channels[]`, `channelConfigs`, account-key policies | `openclaw: docs/plugins/manifest.md` | missing — no channel model | `new` |
| OC-098 | Channel replacement | `preferOver` lets a plugin supersede another channel plugin | `openclaw: src/plugins/manifest-types.ts:86` | missing — no replacement rule | `new` |
| OC-099 | CLI command declarations | `cliCommands` and `commandAliases` in the manifest | `openclaw: docs/plugins/manifest.md` | partial — plugin registers commands | `packages/cli` |
| OC-100 | Exclusive slot kinds | `kind: memory` or `context-engine` fills a single slot | `openclaw: docs/plugins/manifest.md` | missing — no slot model | `new` |
| OC-101 | Plugin-declared themes | Manifest `themes` object | `openclaw: docs/plugins/manifest.md` | partial — theme tokens exist | `packages/app` |
| OC-102 | Control UI panels | `controlUi`, `dashboard`, `catalog` declarations | `openclaw: docs/plugins/manifest.md` | partial — GUI panes and embeds | `packages/app` |
| OC-103 | Doctor and QA contracts | `doctorContract`, `doctorHealthChecks`, `qaRunners` | `openclaw: docs/plugins/manifest.md` | missing — no plugin health hooks | `new` |
| OC-104 | Dependency and legacy ids | `requiresPlugins`, `legacyPluginIds`, auto-enable on provider presence | `openclaw: docs/plugins/manifest.md` | missing — no plugin dependencies | `packages/core` |
| OC-105 | Activation planner | Import only when onStartup/onProviders/onCommands/onChannels/onConfigPaths match | `openclaw: src/plugins/manifest-types.ts:175` | partial — loader generations | `packages/core` |
| OC-106 | Diagnostics code union | Closed `PluginDiagnosticCode` set instead of message matching | `openclaw: src/plugins/manifest-types.ts:54` | missing — string errors | `packages/core` |
| OC-107 | Hook phases | before-agent-start, before-model-request, before-tool-call, post-turn, run-stopped, skill, cleanup | `openclaw: src/plugins/hook-before-agent-start.types.ts` | partial — permission and tool plugins | `packages/core` |
| OC-108 | Host hooks out of process | JSON-serialisable hooks run in a separate runtime | `openclaw: src/plugins/host-hooks.ts` | missing — in-process only | `packages/core` |
| OC-109 | HTTP route registration | Plugins own HTTP routes with overlap detection | `openclaw: src/plugins/http-registry.ts` | partial — handlers, no plugin routes | `packages/server` |
| OC-110 | Gateway methods | Plugins register RPC methods with access policy | `openclaw: src/plugins/gateway-events.ts` | missing — no RPC surface | `new` |
| OC-111 | Service and lease lifecycle | Long-lived services with capability leases | `openclaw: src/plugins/lifecycle.ts` | missing — no service lifecycle | `packages/core` |
| OC-112 | Interactive surfaces | Plugins register interactive UI surfaces | `openclaw: src/plugins/interactive-registry.ts` | partial — GUI dialogs and panels | `packages/app` |
| OC-113 | Install sources | npm, npm pack, git, local path, archive, marketplace shorthand | `openclaw: src/plugins/install-source-spec.ts` | partial — npm and git only | `packages/cli` |
| OC-114 | Transactional install | Staged install with compensation and rollback | `openclaw: src/plugins/install-transaction.ts` | missing — direct install | `packages/core` |
| OC-115 | Enablement precedence | `enabledByDefault`, platform defaults, explicit entries, effective ids | `openclaw: src/plugins/default-enablement.ts` | partial — ordered enable directives | `packages/core` |
| OC-116 | Version and host floor | `min-host-version`, vendor pins, install compatibility checks | `openclaw: src/plugins/min-host-version.ts` | missing — no host floor | `packages/core` |
| OC-117 | Install security posture | allow / warn / block scan with a notice and acknowledgement | `openclaw: src/plugins/install-security-scan.ts` | missing — no install scan | `packages/core` |
| OC-118 | Signature and archive verification | Signed catalog envelope, ClawPack digest header, archive digest | `openclaw: src/plugins/official-external-install-trust.ts` | missing — no signature check | `packages/core` |
| OC-119 | Capability consent | `--accept-capabilities` for unverified sources | `openclaw: docs/cli/plugins/install.md` | missing — no capability consent | `packages/cli` |
| OC-120 | Marketplace feeds | Hosted feed with snapshots, offline read, profile and SHA-256 pin | `openclaw: docs/cli/plugins/marketplace.md` | partial — catalog sources, no snapshots | `packages/server` |
| OC-121 | Signed feeds | DSSE envelope verification with payload identity binding | `openclaw: docs/cli/plugins/marketplace.md` | missing — unsigned catalogs | `packages/server` |
| OC-122 | Skill install locators | ClawHub, skills-sh, git, local path, with digest tracking | `openclaw: docs/cli/skills.md` | partial — `skills` paths, HTTP index | `packages/cli` |
| OC-123 | Install policy acknowledgement | `warn` requires typing the skill name; `block` cannot be forced | `openclaw: docs/cli/skills.md` | missing — no install policy | `packages/cli` |
| OC-124 | Templates | A ready-made agent packaged with instructions, skills, plugins, automations | `openclaw: GLOSSARY.md:41` | missing — no template packs | `new` |
| OC-125 | Plugin SDK | Versioned authoring surface with channel, provider and tool entry points | `openclaw: packages/plugin-sdk/src/core.ts` | have — `packages/plugin` `define()` | `packages/core` |
| OC-126 | Two plugin styles | Code plugins versus bundle-style plugins, bundle preferred | `openclaw: VISION.md` | missing — code plugins only | `packages/core` |
| OC-127 | Plugin inventory command | `plugin list`, `inspect`, `doctor`, `build`, `validate`, `pack`, `init` | `openclaw: docs/cli/plugins.md` | partial — list/add/check/update | `packages/cli` |
| OC-128 | Dev reload | Bundled plugin dev reload without restart | `openclaw: src/plugins/bundled-plugin-dev-reload.ts` | partial — loader generations swap | `packages/core` |

---

## 6. Hooks and automation

### Claude Code — 27 lifecycle hook events

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-178 | `PreToolUse` hook | Can allow, deny, ask and rewrite tool input | `claude-code: src/entrypoints/sdk/coreTypes.ts:25` | missing — no lifecycle hooks | `packages/core` |
| CC-179 | `PostToolUse` hook | Runs after a successful tool, can replace MCP output | `claude-code: src/entrypoints/sdk/coreSchemas.ts:436` | missing — no lifecycle hooks | `packages/core` |
| CC-180 | `PostToolUseFailure` | Runs after a failed tool call | `claude-code: src/entrypoints/sdk/coreSchemas.ts:448` | missing — no lifecycle hooks | `packages/core` |
| CC-181 | `PermissionRequest` hook | Decides a permission prompt before it appears | `claude-code: src/entrypoints/sdk/coreSchemas.ts:425` | partial — permission hook effect | `packages/core` |
| CC-182 | `PermissionDenied` hook | Runs on denial, can request a retry | `claude-code: src/entrypoints/sdk/coreSchemas.ts:461` | missing — no denial event | `packages/core` |
| CC-183 | `UserPromptSubmit` hook | Can inject context or block a submitted prompt | `claude-code: src/entrypoints/sdk/coreSchemas.ts:484` | missing — no prompt gate | `packages/core` |
| CC-184 | `SessionStart` / `SessionEnd` | Fires on start, resume, clear, compact, and on end with a reason | `claude-code: src/entrypoints/sdk/coreSchemas.ts:493` | missing — no session hooks | `packages/core` |
| CC-185 | `Stop` / `StopFailure` | Turn completed or ended in an API error | `claude-code: src/entrypoints/sdk/coreSchemas.ts:513` | missing — no turn hooks | `packages/core` |
| CC-186 | `SubagentStart` / `SubagentStop` | Subagent lifecycle with transcript path handed to the hook | `claude-code: src/entrypoints/sdk/coreSchemas.ts:540` | missing — no subagent hooks | `packages/core` |
| CC-187 | `PreCompact` / `PostCompact` | Around compaction, with trigger and summary | `claude-code: src/entrypoints/sdk/coreSchemas.ts:569` | missing — compaction is internal | `packages/core` |
| CC-188 | `ConfigChange` hook | Fires when a settings file changes | `claude-code: src/entrypoints/sdk/coreSchemas.ts:670` | missing — no config event | `packages/core` |
| CC-189 | `FileChanged` / `CwdChanged` | Watched-file and working-directory change events | `claude-code: src/entrypoints/sdk/coreSchemas.ts:727` | partial — file watcher exists | `packages/core` |
| CC-190 | `InstructionsLoaded` | Fires when an instruction file loads, with reason and globs | `claude-code: src/entrypoints/sdk/coreSchemas.ts:695` | missing — no load event | `packages/core` |
| CC-191 | Elicitation hooks | Answers an MCP server's request for input | `claude-code: src/entrypoints/sdk/coreSchemas.ts:627` | partial — elicitation dock | `packages/core` |
| CC-192 | Worktree hooks | `WorktreeCreate`/`Remove` with name and path | `claude-code: src/entrypoints/sdk/coreSchemas.ts:709` | missing — no worktree hooks | `packages/core` |
| CC-193 | Hook exit-code contract | 0 continues, 2 blocks with stderr, other non-zero is non-fatal | `claude-code: src/utils/hooks.ts:2647` | missing — no hook protocol | `packages/core` |
| CC-194 | Hook JSON contract | continue, suppressOutput, stopReason, decision, reason, hookSpecificOutput | `claude-code: src/types/hooks.ts:41` | missing — no hook contract | `packages/schema` |
| CC-195 | Hook kinds | command, prompt, agent, http, function/callback | `claude-code: src/utils/hooks/hooksSettings.ts:40` | partial — in-process plugin hooks | `packages/core` |
| CC-196 | Hook matchers and identity | Matcher patterns, `if` conditions part of hook identity, priority sort | `claude-code: src/utils/hooks/hooksSettings.ts:44` | missing — no matcher model | `packages/core` |
| CC-197 | Async hooks | `{async:true, asyncTimeout}` detaches, result arrives later | `claude-code: src/types/hooks.ts:180` | missing — hooks synchronous | `packages/core` |
| CC-198 | Hook timeouts | 10 min for tool hooks, 1.5 s for SessionEnd, per-hook override | `claude-code: src/utils/hooks.ts:166` | missing — no timeouts | `packages/core` |
| CC-199 | Managed-only hooks | Policy disables user, project and local hooks | `claude-code: src/utils/hooks/hooksSettings.ts:96` | missing — no hook policy | `packages/core` |
| CC-200 | Hook source attribution | Each hook knows which settings file it came from | `claude-code: src/utils/hooks/hooksSettings.ts:169` | missing — no attribution | `packages/core` |
| CC-201 | Hook event stream for SDK | started/progress/response events, opt-in except session start | `claude-code: src/utils/hooks/hookEvents.ts` | missing — no hook telemetry | `packages/server` |
| CC-202 | StatusLine and FileSuggestion reuse | Same executor, event union extended | `claude-code: src/utils/hooks/hooksSettings.ts` | missing — no such hooks | `packages/app` |

### OpenClaw — automations, triggers, scheduler

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-129 | Cron automations | Persisted scheduler that wakes the agent and delivers output | `openclaw: docs/automation/index.md:58` | have — automations, at/every/cron | `packages/core` |
| OC-130 | One-shot reminders | Single precise run via `--at` | `openclaw: docs/automation/index.md` | partial — relative `at` only | `packages/core` |
| OC-131 | Scratch checklists | Small per-run checklist with a NO_REPLY convention | `openclaw: docs/cli/cron.md` | missing — no scratch list | `packages/core` |
| OC-132 | Event triggers | Push from a connected server or MCP server starts a run | `openclaw: packages/schema/src/automation.ts` | have — `event` trigger, push channel | `packages/core` |
| OC-133 | Quiet hours and idle gates | `activeHours` and `idleOnly` gate periodic monitoring | `openclaw: docs/automation/index.md` | partial — quiet windows on heartbeat | `packages/core` |
| OC-134 | Internal hooks | Handlers for command, message, session and gateway events via `HOOK.md` | `openclaw: docs/cli/hooks.md` | missing — no internal hook packs | `new` |
| OC-135 | Plugin hooks `api.on` | Typed interception inside the gateway | `openclaw: docs/plugins/hooks/` | partial — plugin effect registries | `packages/core` |
| OC-136 | Inbound webhooks | Authenticated HTTP ingress that starts an agent | `openclaw: docs/automation/cron-jobs.md#webhooks` | missing — no webhook ingress | `packages/server` |
| OC-137 | Gmail Pub/Sub trigger | Email as a trigger, auto-starts when hooks enabled | `openclaw: docs/cli/webhooks.md` | missing — no mail trigger | `new` |
| OC-138 | IMAP reader | Sender-gated isolated reader sessions | `openclaw: docs/automation/imap.md` | missing — no mail reader | `new` |
| OC-139 | MCP event triggers | Trigger a run from MCP server events | `openclaw: docs/automation/mcp-events.md` | missing — no MCP events | `packages/core` |
| OC-140 | Standing orders | Persistent instructions injected into every session | `openclaw: docs/automation/standing-orders.md` | partial — `instructions` config | `packages/core` |
| OC-141 | Heartbeat tick | Periodic liveness tick at 30 s with health refresh at 60 s | `openclaw: src/gateway/server-constants.ts` | partial — targets, no periodic tick | `packages/server` |
| OC-142 | Dreaming | Background memory review that keeps what matters | `openclaw: src/gateway/server-cron-memory-dreaming-jobs.ts` | missing — no memory review | `new` |
| OC-143 | Flow orchestration | Multi-step Lobster flows | `openclaw: src/flows/` | missing — no flow engine | `new` |
| OC-144 | Subagent background runs | Delegated runs with their own transcripts | `openclaw: docs/tools/subagents/` | have — subagent jobs | `packages/core` |
| OC-145 | Workboard | Board of work items with dispatch | `openclaw: packages/workboard-contract/src/sessions-board.ts` | missing — no work board | `new` |
| OC-146 | Scheduler contract | Durable deadlines rebuilt at startup, late wakes dispatched once, coalesced ticks | `openclaw: docs/concepts/architecture.md` | partial — automations runtime | `packages/core` |
| OC-147 | Graceful close | `beginClose()` stops admission, `stop()` joins running work | `openclaw: docs/concepts/architecture.md` | missing — no drain contract | `packages/server` |
| OC-148 | Automation authorisation | Mutations require operator.admin and a running gateway | `openclaw: docs/cli/cron.md` | missing — no role gate | `packages/core` |
| OC-149 | Automation surfaces | Active / Paused / History / Needs attention with per-run history | `openclaw: docs/web/control-ui/feature-reference.md` | partial — list and editor only | `packages/app` |
| OC-150 | Transcripts CLI | List, show and resolve stored transcripts | `openclaw: docs/cli/transcripts.md` | partial — export and search | `packages/cli` |
| OC-151 | Task flows | tasks list/audit/maintenance/show/notify/cancel plus flow list/show/cancel | `openclaw: docs/cli/index.md` | missing — no task surface | `packages/cli` |

---

## 7. Context and memory

### Claude Code — instruction files and compaction

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-203 | Managed CLAUDE.md | Always loaded from the managed path | `claude-code: src/utils/claudemd.ts:803` | missing — no managed bundle | `packages/core` |
| CC-204 | User CLAUDE.md | `~/.claude/CLAUDE.md` when user settings are enabled | `claude-code: src/utils/claudemd.ts:826` | have — global CLAUDE.md fallback | `packages/core` |
| CC-205 | Project CLAUDE.md walk | Root down to cwd, including `.claude/rules/*.md` | `claude-code: src/utils/claudemd.ts:886` | partial — AGENTS.md upward only | `packages/core` |
| CC-206 | `CLAUDE.local.md` | Per-directory local instructions | `claude-code: src/utils/claudemd.ts:922` | missing — no local file tier | `packages/core` |
| CC-207 | Rules directories | `~/.claude/rules/*.md` and managed rules | `claude-code: src/utils/claudemd.ts:813` | missing — no rules directory | `packages/core` |
| CC-208 | `@` import graph | Imports inserted before the importer, cycles tracked, missing ignored | `claude-code: src/utils/claudemd.ts:18` | missing — no imports | `packages/core` |
| CC-209 | External import consent | Approving imports outside the workspace as a separate consent | `claude-code: src/utils/claudemd.ts:800` | missing — no consent flow | `packages/app` |
| CC-210 | Instruction excludes | `claudeMdExcludes` globs skip files | `claude-code: src/utils/settings/types.ts:1053` | missing — no excludes | `packages/schema` |
| CC-211 | Worktree dedupe | Nested worktrees skip checked-in main-repo files | `claude-code: src/utils/claudemd.ts:859` | missing — duplicate loading possible | `packages/core` |
| CC-212 | `/init` minimal-file doctrine | Every line must justify itself; proposes rules and hook targets | `claude-code: src/commands/init.ts:97` | partial — `/init` prompt exists | `packages/core` |
| CC-213 | Auto-compact thresholds | Effective window minus reserve, 13 000/20 000/3 000 buffers | `claude-code: src/services/compact/autoCompact.ts:62` | partial — compaction config only | `packages/core` |
| CC-214 | Compact circuit breaker | Stops auto-compaction after 3 consecutive failures | `claude-code: src/services/compact/autoCompact.ts:70` | missing — no breaker | `packages/core` |
| CC-215 | Micro-compaction | Cheaper partial summarisation strategies | `claude-code: src/services/compact/microCompact.ts` | partial — one compaction prompt | `packages/core` |
| CC-216 | Context breakdown analysis | Per-category occupancy behind `/context` | `claude-code: src/utils/analyzeContext.ts` | missing — no breakdown | `packages/app` |
| CC-217 | Auto-memory | Background memory writes with a configurable directory | `claude-code: src/utils/settings/types.ts:938` | missing — no auto-memory | `new` |
| CC-218 | Memory consolidation (dream) | Background pass over stored memory | `claude-code: src/skills/bundled/index.ts:38` | missing — no memory store | `new` |
| CC-219 | `remember` skill | Writes a memory entry on request | `claude-code: src/skills/bundled/remember.ts:65` | missing — no memory write path | `new` |
| CC-220 | Extra context via `--add-dir` | Additional directories contribute their CLAUDE.md and rules | `claude-code: src/utils/claudemd.ts:936` | partial — `references` config | `packages/core` |
| CC-221 | Compaction summary reserve | Reserves `min(maxOutput, 20 000)` for the summary | `claude-code: src/services/compact/autoCompact.ts:30` | partial — fixed reserve | `packages/core` |

### OpenClaw — memory engine, wiki, knowledge

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-152 | Memory host SDK | Embeddings, vector store, chunking and recall metadata | `openclaw: packages/memory-host-sdk/src/host` | missing — no memory engine | `new` |
| OC-153 | Memory FTS schema | Full-text search tables with reconcile and migration | `openclaw: packages/memory-host-sdk/src/host/memory-schema-fts.ts` | missing — no memory index | `new` |
| OC-154 | Memory provenance | Per-record provenance and admission schema | `openclaw: packages/memory-host-sdk/src/host/memory-schema-provenance.ts` | missing — no provenance | `new` |
| OC-155 | Memory CLI | `memory status / index / search` | `openclaw: docs/cli/memory.md` | missing — no memory CLI | `new` |
| OC-156 | Memory Wiki | status, doctor, init, compile, lint, ingest, search, bridge to Obsidian | `openclaw: docs/cli/wiki.md` | missing — no wiki layer | `new` |
| OC-157 | Active memory | Memory plugin that injects at request time | `openclaw: extensions/active-memory` | missing — no memory injection | `new` |
| OC-158 | Knowledge store | Ingestion, provenance and retrieval as a plugin | `openclaw: docs/plugins/knowledge` | missing — no knowledge store | `new` |
| OC-159 | Memory tab | Dreaming status, Dream Diary and import in the UI | `openclaw: docs/web/control-ui/feature-reference.md` | missing — no memory UI | `new` |
| OC-160 | Standing intents | Persistent session-start intent injection | `openclaw: docs/concepts/standing-intents.md` | partial — `instructions` paths | `packages/core` |
| OC-161 | Agent workspace identity files | AGENTS.md, SOUL.md, IDENTITY.md, USER.md, BOOTSTRAP.md | `openclaw: docs/cli/agents.md` | partial — AGENTS.md only | `packages/core` |
| OC-162 | Context engine slot | Exclusive `context-engine` plugin kind | `openclaw: docs/plugins/manifest.md` | missing — fixed context assembly | `new` |
| OC-163 | Prompt caching keys | Per-request cache keys and cache-aware continuation | `openclaw: packages/ai/src/providers/openai-completions.ts` | partial — `prompt-cache-key` plugin | `packages/core` |
| OC-164 | Context token estimate | `estimateTokens`/`calculateContextTokens` with a per-image constant | `openclaw: packages/agent-core/src/harness/compaction/compaction.ts` | partial — context caps exist | `packages/core` |
| OC-165 | Compaction cut points | `findCutPoint`, `findTurnStartIndex`, branch summarisation | `openclaw: packages/agent-core/src/harness/compaction/compaction.ts` | partial — rolling summary | `packages/core` |
| OC-166 | Transcript hygiene | Documented rules for what a transcript may contain | `openclaw: docs/reference/transcript-hygiene.md` | missing — no hygiene rules | `packages/core` |

---

## 8. Models and providers

### Claude Code — model selection and usage

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-222 | Model allowlist | Enterprise `availableModels` restricts what may be picked | `claude-code: src/utils/settings/types.ts:380` | partial — `policies` config | `packages/core` |
| CC-223 | Model overrides | Maps a model id to a provider id (e.g. a Bedrock ARN) | `claude-code: src/utils/settings/types.ts:391` | partial — provider base URL overrides | `packages/schema` |
| CC-224 | Effort level | Persisted low/medium/high/max thinking effort | `claude-code: src/utils/settings/types.ts:703` | partial — `--thinking` flag | `packages/core` |
| CC-225 | Fast mode | Toggles a faster model path, per-session opt-in | `claude-code: src/utils/settings/types.ts:716` | partial — speed variants | `packages/core` |
| CC-226 | Advisor model | A second model consulted server-side | `claude-code: src/utils/settings/types.ts:712` | missing — no advisor | `packages/core` |
| CC-227 | Output styles | Named response styles applied to the system prompt | `claude-code: src/utils/settings/types.ts:639` | partial — agent system prompts | `packages/core` |
| CC-228 | Response language | Single setting drives replies and dictation language | `claude-code: src/utils/settings/types.ts:643` | partial — i18n package | `packages/ui` |
| CC-229 | Retry with backoff | Exponential backoff with jitter on 429/5xx, honours retry-after, 5-minute cap | `claude-code: src/services/api/withRetry.ts:96` | have — model retry policy | `packages/core` |
| CC-230 | Per-call retry budgets | Different max-retries per call site, 0 where a manual loop owns it | `claude-code: src/services/api/claude.ts:544` | partial — one global policy | `packages/core` |
| CC-231 | Cost tracker | Per-session cost, duration and per-model rollups | `claude-code: src/cost-tracker.ts` | have — usage and stats | `packages/core` |
| CC-232 | Cost normalisation | Flat per-token pricing in Claude Code where OpenClaw tiers by range | `claude-code: src/utils/modelCost.ts` | partial — flat per-token pricing | `packages/schema` |
| CC-233 | Rate-limit banner | Inline warning, blocking banner, wait/switch/upgrade options | `claude-code: src/components/messages/RateLimitMessage.tsx` | partial — usage-exceeded dialogs | `packages/app` |
| CC-234 | Plan usage view | Limits, reset windows, retry state | `claude-code: src/components/Settings/Usage.tsx` | have — usage panel, Go meter | `packages/app` |
| CC-235 | Overage configuration | Extra-usage settings at the limit | `claude-code: src/commands/extra-usage/index.ts:14` | missing — no overage config | `packages/app` |
| CC-236 | Network preflight | Connectivity, proxy and CA detection before the first request | `claude-code: src/utils/preflightChecks.tsx` | missing — no preflight probe | `packages/cli` |
| CC-237 | API error surfacing | Typed in-transcript API errors instead of a crash | `claude-code: src/components/messages/SystemAPIErrorMessage.tsx` | have — session error panel | `packages/app` |

### OpenClaw — provider layer and catalog

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-167 | Provider adapters | anthropic-messages, openai-completions, openai-responses, azure, chatgpt, google, vertex, mistral | `openclaw: packages/ai/src/providers/register-builtins.ts:25` | partial — openai/anthropic/google families | `packages/core` |
| OC-168 | Lazy adapter registration | Providers import on first use but return a stream synchronously | `openclaw: packages/ai/src/providers/register-builtins.ts:25` | partial — provider plugins | `packages/core` |
| OC-169 | Source-scoped registry | Each registration keeps a source id so a plugin can unregister its own | `openclaw: packages/ai/src/api-registry.ts:72` | partial — plugin generations swap | `packages/core` |
| OC-170 | Canonical model keys | Canonical refs, provider-id normalisation, alias resolution | `openclaw: packages/model-catalog-core/src/canonical-model-key.ts` | have — `provider/model#variant` | `packages/schema` |
| OC-171 | Remote catalog bundle | Catalog data shipped and refreshed as a bundle | `openclaw: packages/model-catalog-core/src/index.ts:1` | have — models.dev catalogue | `packages/core` |
| OC-172 | Tiered pricing | Per-token input/output/cacheRead/cacheWrite with token-range tiers | `openclaw: packages/llm-core/src/usage-cost.ts` | missing — flat per-token | `packages/schema` |
| OC-173 | Model fallbacks | Ordered failover with typed failover reasons on the wire | `openclaw: packages/gateway-protocol/src/failover-reasons.ts` | partial — retry, no model failover | `packages/core` |
| OC-174 | Server-side fallback | Anthropic-side server fallback handling | `openclaw: packages/ai/src/providers/anthropic-server-fallback.ts` | missing — no server fallback | `packages/core` |
| OC-175 | Reasoning replay | Thinking blocks replayed back to the provider | `openclaw: packages/ai/src/providers/anthropic.ts` | partial — reasoning parts stored | `packages/core` |
| OC-176 | Refusal mapping | Provider refusals mapped into a typed outcome | `openclaw: packages/llm-core/src/utils/provider-refusal.ts` | missing — refusal unmapped | `packages/core` |
| OC-177 | Capability decisions | Route and answer capability checks per model | `openclaw: packages/model-catalog-core/src/decision-route-capabilities.ts` | partial — model compatibility data | `packages/core` |
| OC-178 | Model aliases CLI | `models aliases list / add / remove` | `openclaw: docs/cli/models.md` | missing — no alias command | `packages/cli` |
| OC-179 | Fallback CLI | `models fallbacks` and `image-fallbacks` subcommands | `openclaw: docs/cli/models.md` | missing — no fallback config | `packages/cli` |
| OC-180 | Model scan | Probes configured providers for usable models | `openclaw: docs/cli/models.md` | partial — model list per provider | `packages/cli` |
| OC-181 | Auth ordering | `models auth order get / set / clear` | `openclaw: docs/cli/models.md` | missing — no credential ordering | `packages/core` |
| OC-182 | Local model services | Ollama, LM Studio, vLLM and SGLang provider plugins | `openclaw: extensions/ollama` | have — local provider plugins | `packages/core` |
| OC-183 | Embedding providers | Separate embedding provider surface and CLI | `openclaw: docs/cli/infer.md` | missing — no embedding provider | `new` |
| OC-184 | Per-provider usage hooks | Plugin contract for pulling provider usage | `openclaw: packages/plugin-sdk/src/provider-usage.ts` | partial — ChatGPT plan usage only | `packages/core` |
| OC-185 | Prompt-cache key clamp | Provider-specific cache key length handling | `openclaw: packages/ai/src/providers/openai-completions.ts` | partial — `prompt-cache-key` plugin | `packages/core` |
| OC-186 | Request header control | Shared request-header construction per provider | `openclaw: packages/llm-core/src/utils/request-headers.ts` | partial — provider headers config | `packages/core` |
| OC-187 | Token and cost normalisation | `normalizeModelCostConfig`, `normalizeResolvedPricing` | `openclaw: packages/llm-core/src/usage-cost.ts` | partial — token usage per message | `packages/core` |
| OC-188 | Model run CLI | `infer model run / list / inspect / providers` | `openclaw: docs/cli/infer.md` | partial — `models` list only | `packages/cli` |

---

## 9. Sessions and runtime

### Claude Code — transcript storage and turn machinery

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-238 | JSONL transcripts | Append-only `<sessionId>.jsonl` at mode 0600 | `claude-code: src/utils/sessionStorage.ts:204` | partial — SQLite event log instead | `packages/core` |
| CC-239 | Agent transcripts | Separate `agent-<id>.jsonl` with `.meta.json` sidecars | `claude-code: src/utils/sessionStorage.ts:257` | partial — subagent events in log | `packages/core` |
| CC-240 | Session recovery | Restores a half-written conversation after a crash | `claude-code: src/utils/conversationRecovery.ts` | have — claimed-session recovery | `packages/core` |
| CC-241 | Cross-project resume | Resume a session from another project | `claude-code: src/utils/crossProjectResume.ts` | missing — project-scoped only | `packages/core` |
| CC-242 | Concurrent session registry | Detects other instances and warns on write conflicts | `claude-code: src/utils/concurrentSessions.ts` | partial — write-ahead claims | `packages/core` |
| CC-243 | File checkpointing | Per-turn file history behind `/rewind` | `claude-code: src/utils/fileHistory.ts` | partial — `snapshots` config only | `packages/core` |
| CC-244 | Mid-stream steering | New input steers a running turn rather than waiting | `claude-code: src/tools/AgentTool/AgentTool.tsx` | have — inbox with steer | `packages/core` |
| CC-245 | Interrupt behaviour per tool | Cancel or block when the user types during a call | `claude-code: src/Tool.ts:416` | missing — uniform behaviour | `packages/core` |
| CC-246 | Background cannot prompt | Auto-denies permission prompts from background work | `claude-code: src/Tool.ts:133` | missing — background may prompt | `packages/core` |
| CC-247 | Agent auto-backgrounding | Agents move to background after 120 s under a flag | `claude-code: src/tools/AgentTool/AgentTool.tsx:72` | partial — subagent jobs always async | `packages/core` |
| CC-248 | Session fork at message | Branch a session from any message point | `claude-code: src/commands/branch/index.ts` | have — fork dialog and API | `packages/core` |
| CC-249 | Session tags | Searchable tags attached to sessions | `claude-code: src/commands/tag/index.ts` | missing — no tags | `packages/core` |
| CC-250 | Session title rules | Auto title plus `/rename` owning the terminal title | `claude-code: src/utils/sessionTitle.ts` | have — generated, regenerable titles | `packages/core` |
| CC-251 | Share modes | manual, auto, disabled plus an enterprise service URL | `claude-code: src/utils/settings/types.ts` | have — `share` config, enterprise URL | `packages/core` |
| CC-252 | Config write lock | Lockfile plus backups and an auth-loss write guard | `claude-code: src/utils/config.ts:1163` | partial — transactional writes | `packages/core` |
| CC-253 | Session memory compaction | Compaction strategy driven by session memory | `claude-code: src/services/compact/sessionMemoryCompact.ts` | missing — one strategy only | `packages/core` |
| CC-254 | Compact post-cleanup | Re-arms memory loading and hooks after compaction | `claude-code: src/services/compact/postCompactCleanup.ts:53` | missing — no re-arm step | `packages/core` |
| CC-255 | Session end reasons | Typed reasons: clear, resume, logout, exit, bypass-disabled | `claude-code: src/entrypoints/sdk/coreTypes.ts:55` | missing — no end reasons | `packages/schema` |
| CC-256 | Turn duration display | "Cooked for 1m 6s" under a completed turn | `claude-code: src/utils/config.ts:235` | missing — no turn timing | `packages/app` |

### OpenClaw — agent loop, cancellation, storage

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-189 | Turn driver | persist → drain steering → stream → tools → repeat, abort checked at every await | `openclaw: packages/agent-core/src/agent-loop.ts:147` | partial — one turn loop | `packages/core` |
| OC-190 | Turn events | `message_start`, `message_end`, `turn_end` plus tool events | `openclaw: packages/agent-core/src/agent-loop.ts:187` | have — event log and stream | `packages/core` |
| OC-191 | In-memory conversation | The loop never writes to disk; persistence is a caller-owned sink | `openclaw: packages/agent-core/src/agent-loop.ts` | partial — store writes inline | `packages/core` |
| OC-192 | Stream steering | `control.steer(userMessages)` mid-response with message reservation | `openclaw: packages/agent-core/src/stream-steering.ts:5` | partial — steers at step boundary | `packages/core` |
| OC-193 | Responses continuation | Continues a Responses-API run without resending history | `openclaw: packages/agent-core/src/agent-loop.responses-continuation.test.ts` | missing — no continuation | `packages/core` |
| OC-194 | Canonical aborted message | Writes a zero-usage aborted message so post-processing has a record | `openclaw: packages/agent-core/src/turn-interruption.ts:5` | missing — no synthetic record | `packages/core` |
| OC-195 | Pending message queue | Modes all/single, commit on message_end, drain stops at submitted messages | `openclaw: packages/agent-core/src/pending-message-queue.ts:4` | have — inbox queue | `packages/core` |
| OC-196 | Queue context separation | Operator/system context never starts a turn | `openclaw: packages/agent-core/src/pending-message-queue.ts:99` | missing — no context channel | `packages/core` |
| OC-197 | Checkpoint drain points | Steering drained before request, mid-tools, after batch, before agent_end | `openclaw: packages/agent-core/src/agent-loop.ts:262` | partial — step-boundary steering | `packages/core` |
| OC-198 | Tool batch execution | Sequential vs parallel batches with admission and a batch context | `openclaw: packages/agent-core/src/agent-loop.ts:553` | partial — tool runtime batching | `packages/core` |
| OC-199 | Turn taint | Marks an aborted turn for post-processing | `openclaw: packages/agent-core/src/turn-taint.ts` | missing — no taint flag | `packages/core` |
| OC-200 | Operator messages | System-update messages ordered and kept out of user input | `openclaw: packages/agent-core/src/operator-messages.ts` | missing — no operator channel | `packages/core` |
| OC-201 | Session identity helpers | `buildSessionContext` and `uuidv7` exported for callers | `openclaw: packages/agent-core/src/index.ts:14` | partial — session ids exist | `packages/core` |
| OC-202 | Tool/result pairing | Pairing facts keep calls and results aligned in the transcript | `openclaw: packages/agent-core/src/harness/session/tool-result-pairing.ts` | partial — projector pairs parts | `packages/core` |
| OC-203 | Dual database engines | SQLite or Postgres per family (state, agent, workboard, logbook) | `openclaw: package.json` | partial — SQLite only | `packages/core` |
| OC-204 | Schema versions in the contract | `schemaVersions {state:42, agent:48}` gates runtime activation | `openclaw: package.json` | missing — no schema version gate | `packages/schema` |
| OC-205 | Runtime admission | Refuses to start on unsupported Node or a known-bad `node:sqlite` | `openclaw: node-sqlite.mjs:8` | missing — Bun target, no probe | `packages/cli` |
| OC-206 | Session pruning | Documented pruning and session-state lifecycle | `openclaw: docs/concepts/session-pruning.md` | partial — manual delete only | `packages/core` |
| OC-207 | Session URL contract | Deep-link grammar with focus params and public share links | `openclaw: packages/session-url-contract/src/grammar.ts` | partial — `axcode://` deep links | `packages/app` |
| OC-208 | Session handoff | Move a live session between placements | `openclaw: src/agents/tools/sessions-spawn-tool.ts` | have — session handoff and move | `packages/core` |
| OC-209 | Session snooze and wake | Park a session and restore it later | `openclaw: docs/web/control-ui/feature-reference.md` | partial — archive instead | `packages/app` |
| OC-210 | Session goal and review | Session-level goal and provider-review state on the wire | `openclaw: packages/gateway-protocol/src/schema/sessions-*.ts` | partial — `goal` config exists | `packages/schema` |
| OC-211 | Viewer presence | Presence and reactions on a session | `openclaw: packages/gateway-protocol/src/schema/presence*.ts` | missing — no presence | `packages/server` |

---

## 10. MCP and integrations

### Claude Code — MCP scopes, transports, OAuth

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-257 | MCP scopes | local, user, project, dynamic, enterprise, claudeai, managed | `claude-code: src/services/mcp/types.ts:10` | partial — global and project config | `packages/core` |
| CC-258 | `.mcp.json` project file | Written atomically with permissions preserved | `claude-code: src/services/mcp/config.ts:88` | partial — `mcp.<name>` in config | `packages/core` |
| CC-259 | Managed MCP file | `managed-mcp.json` under the managed path | `claude-code: src/services/mcp/config.ts:62` | missing — no managed MCP file | `packages/core` |
| CC-260 | Plugin-shipped MCP servers | Servers merged from plugin manifests at load | `claude-code: src/services/mcp/config.ts:22` | missing — user config only | `packages/core` |
| CC-261 | Transport set | stdio, sse, http, ws, sdk plus IDE variants | `claude-code: src/services/mcp/types.ts:23` | partial — stdio, HTTP/SSE, socket | `packages/core` |
| CC-262 | Header helper command | Runs a command to produce headers at connect time | `claude-code: src/services/mcp/headersHelper.ts` | missing — static headers only | `packages/core` |
| CC-263 | Env expansion in config | Env vars inside MCP config are expanded | `claude-code: src/services/mcp/envExpansion.ts` | partial — `environment` map | `packages/schema` |
| CC-264 | OAuth flow | Dynamic client registration, PKCE, refresh, RFC 7009 revocation | `claude-code: src/services/mcp/auth.ts:463` | partial — `mcp auth` OAuth | `packages/core` |
| CC-265 | Credential key hashing | Tokens keyed by server name and config so they never cross configs | `claude-code: src/services/mcp/auth.ts:321` | missing — per-server key only | `packages/core` |
| CC-266 | OS secure store | Tokens in the platform keychain with a cache TTL | `claude-code: src/services/mcp/auth.ts:2010` | partial — credential store | `packages/core` |
| CC-267 | Cross-app access (XAA) | SEP-990 cross-app access with shared IdP settings | `claude-code: src/services/mcp/xaa.ts` | missing — no cross-app access | `new` |
| CC-268 | Callback port selection | Picks a free OAuth callback port at login | `claude-code: src/services/mcp/oauthPort.ts` | partial — configured port | `packages/core` |
| CC-269 | Model-facing auth tool | The model can trigger an MCP login | `claude-code: src/tools/McpAuthTool/McpAuthTool.ts` | missing — user-initiated only | `packages/core` |
| CC-270 | Server approval | Project-scoped servers need explicit approval stored per project | `claude-code: src/services/mcp/types.ts:171` | partial — config is the approval | `packages/core` |
| CC-271 | Connection retry and refresh | Retry/backoff, capability negotiation, mid-session tool refresh | `claude-code: src/services/mcp/useManageMCPConnections.ts:1` | have — resilience and lifecycle | `packages/core` |
| CC-272 | Connection state machine | Explicit UI states per connection | `claude-code: src/services/mcp/MCPConnectionManager.tsx` | partial — status model in schema | `packages/app` |
| CC-273 | Elicitation | Server asks for input, routed to a handler and to hooks | `claude-code: src/Tool.ts` | partial — elicitation dock | `packages/core` |
| CC-274 | Structured content passthrough | `structuredContent` and `_meta` reach SDK consumers | `claude-code: src/Tool.ts:332` | missing — results normalised flat | `packages/core` |
| CC-275 | MCP prompts as commands | Each prompt becomes `/<server>:<prompt>` with validated args | `claude-code: src/commands/mcp/mcp.tsx` | have — `/<server>:<prompt>` | `packages/core` |
| CC-276 | MCP CLI group | add, remove, list, get, add-json, add-from-desktop, reset-choices, serve | `claude-code: src/commands/mcp/addCommand.ts:33` | partial — list/add/auth/logout | `packages/cli` |

### OpenClaw — MCP, ACP and external protocols

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-212 | MCP server management | `mcp serve / list / show / set / unset` plus UI editing of `mcp.servers` | `openclaw: docs/cli/mcp.md` | partial — list/add/auth/logout | `packages/cli` |
| OC-213 | MCP relay plugin | Relays MCP servers through the gateway | `openclaw: extensions/mcp-relay` | missing — direct connections only | `packages/core` |
| OC-214 | MCP event triggers | MCP server events can start automations | `openclaw: extensions/mcp-events` | missing — no MCP events | `packages/core` |
| OC-215 | ACP support | Agent Client Protocol server and client sessions | `openclaw: docs/cli/acp.md` | have — `acp` command and `src/acp` | `packages/cli` |
| OC-216 | ACP contracts package | Session identity, lineage, interaction mode, auth redaction | `openclaw: packages/acp-core/src/session.ts` | partial — ACP server only | `packages/schema` |
| OC-217 | Coding-harness backends | codex, copilot, opencode and acpx invoked as delegate backends | `openclaw: extensions/codex` | missing — no delegation backends | `new` |
| OC-218 | Harness selection | Concept for which program runs an agent's replies | `openclaw: GLOSSARY.md:92` | missing — our engine only | `new` |
| OC-219 | MCP app rendering | Renders MCP app UI inside the client | `openclaw: ui/package.json` | missing — no MCP app host | `packages/app` |
| OC-220 | CLI backends registry | Plugins register CLI backends with error handling | `openclaw: packages/plugin-sdk/src/core.ts` | missing — no CLI backend registry | `new` |
| OC-221 | OpenAI-compatible HTTP API | Gateway exposes an OpenAI-style chat API | `openclaw: docs/gateway/openai-http-api.md` | partial — internal HTTP API only | `packages/server` |
| OC-222 | Tools-invoke HTTP API | HTTP endpoint that invokes a tool directly | `openclaw: docs/gateway/tools-invoke-http-api.md` | partial — `api` command, operation id | `packages/server` |
| OC-223 | Webhooks ingress | Authenticated HTTP ingress starting agent work | `openclaw: docs/cli/webhooks.md` | missing — no ingress | `packages/server` |
| OC-224 | Directory and DNS helpers | Peer, group and member lookups plus DNS utilities | `openclaw: docs/cli/directory.md` | missing — no directory model | `new` |
| OC-225 | Bonjour discovery | Finds nearby gateways on the LAN | `openclaw: extensions/bonjour` | partial — `pair` with explicit URL | `packages/server` |

---

## 11. Input and transcript UI

### Claude Code — prompt input

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-277 | Multiline editing | Enter submits, newline only via an explicit binding | `claude-code: src/components/PromptInput/PromptInput.tsx:1313` | have — contenteditable composer | `packages/app` |
| CC-278 | Cursor-first history | Up moves the cursor inside a multiline buffer before walking history | `claude-code: src/components/PromptInput/PromptInput.tsx:924` | partial — history store, no cursor | `packages/app` |
| CC-279 | Reverse history search | Ctrl+R incremental search with accept/execute/cancel | `claude-code: src/components/PromptInput/HistorySearchInput.tsx` | missing — no history search | `packages/app` |
| CC-280 | Large-paste folding | Pastes over 10 000 chars fold into a chip with a backing record | `claude-code: src/components/PromptInput/inputPaste.ts:4` | partial — attachments, no folding | `packages/app` |
| CC-281 | Image paste | Clipboard or drag image stored to disk as a chip, orphans pruned | `claude-code: src/components/PromptInput/PromptInput.tsx:1151` | have — attachments and dropzone | `packages/app` |
| CC-282 | Attachment strip | Arrow keys across attachments, backspace removes | `claude-code: src/keybindings/defaultBindings.ts` | partial — chips, no key navigation | `packages/app` |
| CC-283 | `@` file mentions | Fuzzy file completion inserting a path or path plus range | `claude-code: src/components/PromptInput/PromptInput.tsx:1283` | have — `@` mentions with search | `packages/app` |
| CC-284 | `!` bash mode | Input mode character runs a shell command instead of prompting | `claude-code: src/components/PromptInput/inputModes.ts:5` · `openclaw: docs/tools/slash-commands.md` | missing — no bash mode | `packages/app` |
| CC-285 | `/` completion menu | Filtered command menu with descriptions and argument hints | `claude-code: src/components/PromptInput/PromptInputFooterSuggestions.tsx` | have — suggestions menu | `packages/app` |
| CC-286 | Draft stash | Parks the draft with cursor and attachments, restores later | `claude-code: src/components/PromptInput/PromptInput.tsx:1357` | missing — no stash | `packages/app` |
| CC-287 | Command queue | Enter while busy queues; Up/ESC pulls queued text back | `claude-code: src/components/PromptInput/PromptInputQueuedCommands.tsx` | have — queue panel and steer | `packages/app` |
| CC-288 | Vim mode | Modal editing with motions, operators, text objects, undo | `claude-code: src/vim/operators.ts` | missing — no vim layer | `packages/app` |
| CC-289 | External editor handoff | Opens the buffer in an external editor, expands then re-folds chips | `claude-code: src/utils/promptEditor.ts` | missing — no editor handoff | `packages/app` |
| CC-290 | Buffer undo | Undo with two bindings for legacy and Kitty terminals | `claude-code: src/keybindings/defaultBindings.ts` | have — native undo | `packages/app` |
| CC-291 | Input mode indicator | Shows mode, model and shortcut hints in the footer | `claude-code: src/components/PromptInput/PromptInputModeIndicator.tsx` | partial — model chip only | `packages/app` |
| CC-292 | Input help menu | Contextual shortcut overlay | `claude-code: src/components/PromptInput/PromptInputHelpMenu.tsx` | partial — command palette | `packages/app` |
| CC-293 | Shimmer and placeholders | Animated placeholder and loading shimmer | `claude-code: src/components/PromptInput/ShimmeredInput.tsx` | partial — background animation only | `packages/app` |
| CC-294 | Push-to-talk voice | Hold Space to dictate with a state indicator | `claude-code: src/keybindings/defaultBindings.ts` | have — dictation in composer | `packages/app` |
| CC-295 | Early input buffering | Keystrokes typed while the REPL mounts are kept | `claude-code: src/utils/earlyInput.ts` | partial — composer mounts first | `rune features/*` |

### Claude Code — transcript rendering

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-296 | Message component registry | One renderer per message kind | `claude-code: src/components/messages/` | have — timeline part renderers | `packages/session-ui` |
| CC-297 | Tool-call card | Icon, name, summary, expand/collapse of params and result | `claude-code: src/components/messages/AssistantToolUseMessage.tsx` · `openclaw: docs/web/control-ui/feature-reference.md` | have — tool renderers | `packages/session-ui` |
| CC-298 | Read/search collapsing | Collapses consecutive read and search calls into a summary | `claude-code: src/utils/collapseReadSearch.ts` | missing — every call renders | `packages/session-ui` |
| CC-299 | Structured diffs | Coloured unified diffs per edit plus a multi-file dialog | `claude-code: src/components/StructuredDiff/Fallback.tsx` | have — Pierre diff integration | `packages/session-ui` |
| CC-300 | Markdown and ANSI rendering | Markdown to ANSI with OSC 8 links | `claude-code: src/ink/Ansi.tsx` | have — markdown renderer | `packages/session-ui` |
| CC-301 | Thinking blocks | Collapsible thinking, redacted placeholder, optional summaries | `claude-code: src/components/messages/AssistantThinkingMessage.tsx` | have — reasoning parts | `packages/session-ui` |
| CC-302 | Full transcript view | Scrollable full transcript with expand-all and exit keys | `claude-code: src/keybindings/defaultBindings.ts` | partial — virtualised timeline | `packages/app` |
| CC-303 | Spinner with stalled detection | Verb, elapsed time, tokens, current tool, stalled state | `claude-code: src/components/Spinner/SpinnerAnimationRow.tsx` | have — activity chips and status | `packages/app` |
| CC-304 | Spinner verbs and tips | Configurable verbs, tips corpus, custom overrides | `claude-code: src/utils/settings/types.ts:664` | partial — tips queue exists | `packages/app` |
| CC-305 | Todo panel | Collapsed and expanded todo list, hidden when empty | `claude-code: src/utils/config.ts:368` | partial — no todo panel | `packages/app` |
| CC-306 | Inline system notices | Attachments, system notices, API errors, shutdown messages | `claude-code: src/components/messages/SystemTextMessage.tsx` | partial — error surface only | `packages/session-ui` |
| CC-307 | Scroll and selection | Page/line scrolling, mouse selection, copy on mouse-up | `claude-code: src/ink/selection.ts` | partial — DOM native scroll | `packages/app` |
| CC-308 | Copy semantics | Copy full response versus a picked block | `claude-code: src/utils/config.ts:462` | partial — no copy command | `packages/app` |
| CC-309 | Compact boundary marker | Visible marker for a compaction point | `claude-code: src/components/messages/CompactBoundaryMessage.tsx` | missing — no marker | `packages/session-ui` |
| CC-310 | Permission dialog shell | Framed dialog with params preview and explanation toggle | `claude-code: src/components/permissions/PermissionRequest.tsx` | partial — permission dock | `packages/app` |
| CC-311 | Per-tool permission previews | Bash sub-commands, file diffs, notebook, MCP, skill, sed variants | `claude-code: src/components/permissions/BashPermissionRequest.tsx` | missing — one generic dock | `packages/app` |
| CC-312 | Plan approval sheet | Approve, reject or edit the plan, optionally clearing context | `claude-code: src/components/permissions/ExitPlanModePermissionRequest.tsx` | missing — no plan sheet | `packages/app` |
| CC-313 | Question wizard | Multi-question flow with previews and a submit screen | `claude-code: src/components/permissions/AskUserQuestionPermissionRequest.tsx` | partial — question dock | `packages/app` |
| CC-314 | Confirmation key contract | Uniform y/n, arrows, Tab, Space, Shift+Tab across dialogs | `claude-code: src/keybindings/defaultBindings.ts` | partial — per-dialog keys | `packages/ui` |

### OpenClaw — client input and transcript

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-226 | Local queue and steering | Client-side queue with steer semantics | `openclaw: src/tui/tui-backend.ts` | have — queue and steer | `packages/app` |
| OC-227 | In-terminal image loading | Renders images inside the terminal client | `openclaw: src/tui/` | missing — text only | `rune features/*` |
| OC-228 | OSC-8 hyperlinks | Clickable links in terminal output | `openclaw: src/tui/osc8-hyperlinks.ts` | missing — plain URLs | `rune features/*` |
| OC-229 | TUI activity status | Per-turn activity line in the terminal | `openclaw: src/tui/tui-activity-status.ts` | partial — TUI exists | `rune features/*` |
| OC-230 | Session board | Columns and rows of sessions with dispatch | `openclaw: packages/workboard-contract/src/sessions-board.ts` | partial — navigation list only | `packages/app` |
| OC-231 | Portals | Live preview of an app the agent is running | `openclaw: GLOSSARY.md:17` | missing — no portal | `packages/app` |
| OC-232 | Labs page | Experimental features surfaced in the product | `openclaw: GLOSSARY.md:18` | have — experimental settings page | `packages/app` |
| OC-233 | GitHub chips and hover cards | Issue and PR context inline with warmed metadata | `openclaw: docs/web/control-ui/feature-reference.md` | missing — no GitHub surface | `new` |
| OC-234 | Rich output protocol | Structured rich output contract for clients | `openclaw: docs/reference/rich-output-protocol.md` | partial — message parts | `packages/schema` |
| OC-235 | Markdown element IR | Fences, tables, spans, reasoning parsing with streaming chunking | `openclaw: packages/markdown-core/src/index.ts:1` | partial — renderer-level parsing | `packages/session-ui` |
| OC-236 | Server-defined themes | Themes defined in the protocol rather than the client | `openclaw: packages/gateway-protocol/src/theme.ts` | partial — local theme tokens | `packages/app` |
| OC-237 | Appearance preferences on the wire | Typeface, navigation and appearance preferences | `openclaw: packages/gateway-protocol/src/schema/ui-appearance-preferences.ts` | partial — appearance page, local | `packages/schema` |
| OC-238 | Notification channels | Terminal-specific notification backends | `openclaw: docs/web/control-ui/feature-reference.md` | have — OS notifications and sounds | `packages/app` |

---

## 12. Settings, config and keybindings

### Claude Code — settings files and keys

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-315 | Layered settings files | user, project, local, flag and managed settings with a merge order | `claude-code: src/utils/settings/settings.ts:264` | have — global and project config | `packages/core` |
| CC-316 | Managed policy drop-ins | `managed-settings.json` plus a `.d` directory, platform paths | `claude-code: src/utils/settings/managedPath.ts:8` | have — `managed-policy` | `packages/core` |
| CC-317 | Passthrough schema | Unknown keys preserved, invalid values tolerated rather than fatal | `claude-code: src/utils/settings/types.ts:195` | partial — strict schema | `packages/schema` |
| CC-318 | Settings validation UX | Dismissible warnings plus doctor explanations | `claude-code: src/hooks/notifs/useSettingsErrors.tsx` | partial — inline validation | `packages/app` |
| CC-319 | Atomic config writes | Lockfile, 60 s backups, 5 rotations, mode 0600, auth-loss guard | `claude-code: src/utils/config.ts:1163` | partial — transactional writes | `packages/core` |
| CC-320 | Env injection | `env` record passed to every session | `claude-code: src/utils/settings/types.ts:333` | partial — provider, shell env only | `packages/core` |
| CC-321 | Attribution strings | Commit and PR attribution text, empty string hides | `claude-code: src/utils/settings/types.ts:337` | missing — no attribution config | `packages/core` |
| CC-322 | Git instructions toggle | Injects commit and PR workflow prompt text | `claude-code: src/utils/settings/types.ts:366` | partial — `review` prompt only | `packages/core` |
| CC-323 | Reduced motion | `prefersReducedMotion` disables shimmer and flash | `claude-code: src/utils/settings/types.ts:932` | have — animation settings | `packages/app` |
| CC-324 | Theme set | Six named palettes plus auto, two daltonised | `claude-code: src/utils/theme.ts:91` | have — theme picker, light modes | `packages/app` |
| CC-325 | Syntax highlight toggle | Per-session code highlighting switch | `claude-code: src/utils/settings/types.ts:686` · `claude-code: src/utils/cliHighlight.ts` | missing — always on | `packages/app` |
| CC-326 | Terminal title control | `/rename` can own the tab title | `claude-code: src/utils/settings/types.ts:690` | partial — desktop window title | `packages/desktop` |
| CC-327 | Status line setting | Command-backed status line rendered every frame | `claude-code: src/utils/settings/types.ts:550` | missing — no status line | `packages/app` |
| CC-328 | File suggestion source | Custom `@` suggestion command plus gitignore respect | `claude-code: src/utils/settings/types.ts:311` | partial — mention search | `packages/core` |
| CC-329 | Plans directory | Where plan files are written | `claude-code: src/utils/settings/types.ts:824` | partial — `goal` config only | `packages/core` |
| CC-330 | SSH configs | Remote SSH targets with identity files and start dirs | `claude-code: src/utils/settings/types.ts:1010` | partial — `machine add --url` | `packages/core` |
| CC-331 | Cleanup period | Transcript retention in days | `claude-code: src/utils/settings/types.ts:325` · `claude-code: src/utils/cleanup.ts` | missing — no retention | `packages/core` |
| CC-332 | Settings search index | Index and ranking over every page, row and key | `claude-code: src/components/Settings/Config.tsx:1` | have — settings search index | `packages/app` |
| CC-333 | Keybindings file | A bindings file with contexts and per-key bindings | `claude-code: src/keybindings/schema.ts:1` | have — keybind editor, overrides | `packages/schema` |
| CC-334 | Reserved shortcuts | Interrupt and exit keys cannot be rebound | `claude-code: src/keybindings/reservedShortcuts.ts` | missing — everything rebindable | `packages/app` |
| CC-335 | 18 keybinding contexts | Global, Chat, Autocomplete, Confirmation, Help, Transcript and more | `claude-code: src/keybindings/schema.ts:12` | partial — keymap layers | `packages/app` |
| CC-336 | Action-name registry | Every action has a name and a binding | `claude-code: src/keybindings/defaultBindings.ts` | have — command catalog | `packages/core` |
| CC-337 | Mode cycling key | Shift+Tab cycles permission modes | `claude-code: src/keybindings/defaultBindings.ts` | partial — auto-accept toggle | `packages/app` |
| CC-338 | Accessibility env switch | Hides the cursor block and animation for screen readers | `claude-code: src/components/TextInput.tsx` | missing — reduced motion only | `packages/app` |
| CC-339 | Bidi and RTL layout | Correct mixed-direction text layout | `claude-code: src/ink/bidi.ts` | partial — i18n package | `packages/ui` |
| CC-340 | Render error boundary | In-place error overlay instead of a crash | `claude-code: src/ink/components/ErrorOverview.tsx` | partial — error machine | `packages/app` |

### OpenClaw — config files and precedence

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-239 | Single user config file | One JSON file holds skills, agents, plugins, worktree root and install policy | `openclaw: docs/tools/skills.md` | have — `config.json` with modules | `packages/schema` |
| OC-240 | Config get/set/patch/unset | CLI editing with schema introspection and validation | `openclaw: docs/cli/config.md` | partial — `service get/set/unset` | `packages/cli` |
| OC-241 | Config schema command | Prints the live config schema | `openclaw: docs/cli/config.md` | partial — `debug config` lists sources | `packages/cli` |
| OC-242 | Hot reload | Config changes apply without a restart, including pairing policy | `openclaw: docs/gateway/configuration/hot-reload.md` | partial — `reload` command | `packages/core` |
| OC-243 | Env precedence | process env → local `.env` → home `.env` → config `env`, no override | `openclaw: .env.example` | partial — `service` env values | `packages/core` |
| OC-244 | Shell env import | Bounded import of the login shell environment | `openclaw: .env.example` | missing — no shell env import | `packages/core` |
| OC-245 | Guided configure | Re-configure one slice of an existing setup | `openclaw: docs/cli/configure.md` | partial — settings pages | `packages/cli` |
| OC-246 | Config baseline | Writes config and workspace without the guided walk | `openclaw: docs/cli/setup.md` | partial — first-run defaults | `packages/cli` |
| OC-247 | Config RPC | Config read and write over the wire protocol | `openclaw: docs/gateway/configuration/config-rpc.md` | partial — config handlers | `packages/server` |
| OC-248 | No config compatibility | Only the current schema is read; Doctor migrates old shapes | `openclaw: VISION.md` | partial — migration handlers exist | `packages/core` |
| OC-249 | Localization | CLI and app text translated, identifiers unchanged | `openclaw: VISION.md` | partial — i18n package | `packages/ui` |
| OC-250 | Telemetry and update checks | Anonymous stats opt-in, update checks on by default with opt-out | `openclaw: README.md` | partial — `update` config | `packages/core` |

---
## 13. Sessions, files and cost UI

### Claude Code — session browsing, cost and usage

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-341 | Session picker | Searchable session list with previews and resume | `claude-code: src/commands/resume/index.ts:4` · `openclaw: docs/web/control-ui/feature-reference.md` | have — session list and search | `packages/app` |
| CC-342 | Session list metadata | Date, message count, branch and directory per session | `claude-code: src/components/ResumeConversation.tsx` | partial — title and date only | `packages/app` |
| CC-343 | Session grouping | Groups by project and age buckets | `claude-code: src/components/ResumeConversation.tsx` | partial — single flat list | `packages/app` |
| CC-344 | Transcript preview | Preview pane before resuming | `claude-code: src/components/ResumeConversation.tsx` | missing — no preview | `packages/app` |
| CC-345 | Session delete | Delete from the picker with a confirmation | `claude-code: src/components/ResumeConversation.tsx` | have — `session delete` | `packages/cli` |
| CC-346 | Session export | Export as markdown or JSON to file or clipboard | `claude-code: src/commands/export/index.ts:4` | have — export dialog, CLI export | `packages/cli` |
| CC-347 | Session import | Import a transcript back into the picker | `claude-code: src/commands/import/index.ts` | have — `session import` | `packages/cli` |
| CC-348 | Cost breakdown | Per-model token and cost split | `claude-code: src/cost-tracker.ts` | partial — per-message usage | `packages/app` |
| CC-349 | Usage limits view | Plan windows, reset times, current consumption | `claude-code: src/components/Settings/Usage.tsx` · `openclaw: docs/web/control-ui/feature-reference.md` · `claude-code: src/commands/usage/index.ts:4` | have — usage panel, Go meter | `packages/app` |
| CC-350 | Stats report | Aggregate usage statistics over time | `claude-code: src/commands/stats/index.ts:4` | have — `stats` CLI and dialog | `packages/cli` |
| CC-351 | Files-in-context view | Lists which files the model currently holds | `claude-code: src/commands/files/index.ts:4` | missing — not exposed | `packages/app` |
| CC-352 | Checkpoint list | Search and pin individual file checkpoints | `claude-code: src/utils/fileHistory.ts` | missing — no checkpoint list | `packages/app` |

### OpenClaw — usage, cost accounting and history surfaces

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-251 | Usage store | Persisted usage aggregates per session and provider | `openclaw: packages/workboard-contract/src/` · `openclaw: packages/llm-core/src/usage-cost.ts` | missing — no usage store | `packages/core` |
| OC-252 | Logbook | Append-only operational log of runs and outcomes | `openclaw: package.json` | missing — no logbook | `new` |
| OC-253 | Run timeline | Per-run step timeline with tool results | `openclaw: docs/web/control-ui/feature-reference.md` | partial — timeline parts | `packages/session-ui` |
| OC-254 | Task audit | `tasks audit` and `maintenance` over stored tasks | `openclaw: docs/cli/index.md` | missing — no task audit | `packages/cli` |
| OC-255 | Transcript CLI | List, show and resolve stored transcripts | `openclaw: docs/cli/transcripts.md` | partial — export and search | `packages/cli` |
| OC-256 | File registry | Tracked files with per-session attribution | `openclaw: docs/concepts/architecture.md` | missing — no file registry | `packages/core` |
| OC-257 | Branch summarisation | Summarise a branch for the resume view | `openclaw: packages/agent-core/src/harness/compaction/compaction.ts` | partial — rolling summary | `packages/core` |

---

## 14. Auth, secrets and trust

### Claude Code — accounts, credentials, trust

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-353 | OAuth device flow login | Browser or device-code sign-in with token refresh | `claude-code: src/commands/login/index.ts:7` | have — `auth login`/`logout` | `packages/cli` |
| CC-354 | API key auth | Key-based auth as an alternative to OAuth | `claude-code: src/utils/auth.ts` | partial — provider `apiKey` config | `packages/core` |
| CC-355 | Credential store | OS keychain or file store with a cache TTL | `claude-code: src/utils/secureStorage.ts` | partial — credential store | `packages/core` |
| CC-356 | Auth status check | Reports account, subscription and expiry | `claude-code: src/commands/status/index.ts:4` | partial — `auth` state only | `packages/cli` |
| CC-357 | Account switching | Switch between accounts and orgs | `claude-code: src/commands/login/index.ts:7` | partial — single account | `packages/cli` |
| CC-358 | Org and workspace binding | Binds a session to an org and a workspace | `claude-code: src/utils/auth.ts` | missing — no org model | `packages/core` |
| CC-359 | Managed API key gate | Policy can require a specific key and block others | `claude-code: src/utils/settings/managedPath.ts:8` | partial — `policies` config | `packages/core` |
| CC-360 | Secrets redaction in prompts | Sensitive user config substituted with a placeholder | `claude-code: src/utils/plugins/loadPluginCommands.ts:349` | missing — no placeholder path | `packages/core` |
| CC-361 | Secret-file read guard | Guardrail blocks reads of known secret files | `claude-code: src/entrypoints/sandboxTypes.ts` | have — guardrail plugin | `packages/core` |
| CC-362 | Trust dialog | Enumerates the code that would run before trusting a folder | `claude-code: src/components/TrustDialog/utils.ts:8` | missing — no trust dialog | `packages/app` |
| CC-363 | Trust state persistence | Records accepted trust per project and checks before hooks | `claude-code: src/utils/config.ts:111` | missing — no trust state | `packages/core` |
| CC-364 | Trust re-validation | Re-asks when the directory contents change materially | `claude-code: src/utils/trust.ts` | missing — no trust re-check | `packages/core` |
| CC-365 | Secret scanning on install | Warns when a plugin or skill references secrets | `claude-code: src/utils/plugins/schemas.ts:876` | missing — no install scan | `packages/core` |
| CC-366 | Privacy settings | Telemetry and data-sharing toggles in the UI | `claude-code: src/commands/privacy-settings/index.ts:5` | missing — no privacy page | `packages/app` |
| CC-367 | Egress proxy | Routes provider traffic through a managed proxy | `claude-code: src/utils/settings/types.ts:1010` | missing — direct egress | `new` |

### OpenClaw — tokens, pairing, device identity

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-258 | Authentication modes | local trust, shared token, OAuth/OIDC, device identity | `openclaw: docs/gateway/security/trust-model.md` | partial — pairing tokens | `packages/server` |
| OC-259 | Pairing tokens | Time-limited tokens paired to devices with names | `openclaw: docs/cli/pairing.md` | have — `pair` and machine pairing | `packages/cli` |
| OC-260 | Device identity | Per-device keys with revocation | `openclaw: docs/gateway/security/trust-model.md` | partial — machine records | `packages/server` |
| OC-261 | Roles and scopes | operator.admin, operator.write, viewer and channel scopes | `openclaw: docs/gateway/security/trust-model.md` | missing — no role model | `packages/server` |
| OC-262 | Session scope claims | Tokens carry a scope limiting sessions and tools | `openclaw: docs/gateway/security/trust-model.md` | missing — tokens unscoped | `packages/server` |
| OC-263 | Secret references | `SecretRef` indirection so config holds references, not values | `openclaw: docs/start/why-openclaw/secrets.md` | partial — env vars for keys | `packages/schema` |
| OC-264 | Secret resolution order | Env var, then file, then keychain, with a documented order | `openclaw: docs/start/why-openclaw/secrets.md` | partial — env and config | `packages/core` |
| OC-265 | Redaction in logs | Secrets masked in logs and error output | `openclaw: docs/logging.md` | partial — credential masking | `packages/core` |
| OC-266 | Auth credential semantics | Documented rules for how credentials are chosen per provider | `openclaw: docs/auth-credential-semantics.md` | partial — per-provider credentials | `packages/core` |
| OC-267 | Credential rotation | Rotate a provider credential without restarting | `openclaw: docs/cli/auth.md` | missing — requires restart | `packages/cli` |
| OC-268 | Provider auth CLI | `auth login`, `auth list`, `auth remove` per provider | `openclaw: docs/cli/auth.md` | partial — `auth login/logout` | `packages/cli` |
| OC-269 | Pairing hot reload | Pairing policy changes take effect without restart | `openclaw: docs/gateway/configuration/hot-reload.md` | missing — restart needed | `packages/server` |
| OC-270 | Policy-as-code rationale | Written rationale for expressing policy as data | `openclaw: docs/start/why-openclaw/policy-as-code.md` | partial — `policies` config | `packages/core` |
| OC-271 | Secret scanning for config | Detects secret-shaped values committed into config | `openclaw: docs/security/` | missing — no scanner | `packages/cli` |

---

## 15. Deploy, ops and diagnostics

### Claude Code — install, doctor, diagnostics

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-368 | `/doctor` | Diagnoses install, settings and network issues | `claude-code: src/commands/doctor/index.ts:5` · `openclaw: docs/cli/doctor.md` | missing — `debug` subcommands only | `packages/cli` |
| CC-369 | `/status` install check | Install path, version and update state | `claude-code: src/commands/status/index.ts:4` | partial — `service status` | `packages/cli` |
| CC-370 | Config diagnostics | Prints resolved settings and their sources | `claude-code: src/utils/diagnostics.ts` | have — `debug config`, `debug paths` | `packages/cli` |
| CC-371 | Log recording | Optional session log file with redaction | `claude-code: src/utils/log.ts` | partial — server logs | `packages/core` |
| CC-372 | Verbose and debug flags | `--verbose`, `--debug` and per-category debug filters | `claude-code: src/entrypoints/cli.tsx` | partial — `--log-level` | `packages/cli` |
| CC-373 | Auto-update | Background update check with a channel selector | `claude-code: src/utils/autoUpdater.ts` · `openclaw: docs/updates/appcast.md` · `claude-code: src/utils/settings/types.ts:804` | partial — `update` disable/notify/auto | `packages/cli` |
| CC-374 | Minimum version floor | Refuses to run below a configured version | `claude-code: src/utils/settings/types.ts:804` | missing — no version floor | `packages/cli` |
| CC-375 | Network preflight | Proxy, CA and connectivity detection | `claude-code: src/utils/preflightChecks.tsx` | missing — no preflight probe | `packages/cli` |
| CC-376 | Crash handling | Writes a crash report and offers a restart | `claude-code: src/utils/errors.ts` | partial — error boundary | `packages/app` |
| CC-377 | Feedback channel | In-product issue reporting with context attached | `claude-code: src/commands/feedback/index.ts` | missing — no feedback path | `packages/app` |
| CC-378 | IDE bridge | Connects to an editor through a lockfile and socket | `claude-code: src/commands/ide/index.ts:4` | missing — no IDE bridge | `new` |
| CC-379 | Remote session URL | Serves a session to a browser with a token | `claude-code: src/commands/session/index.ts:5` | have — `pair`, LAN panel | `packages/server` |
| CC-380 | Headless mode | Non-interactive run for scripts and CI | `claude-code: src/entrypoints/cli.tsx` · `claude-code: src/utils/staticRender.tsx` | have — `run`, `--format` | `packages/cli` |
| CC-381 | SDK entrypoint | Programmatic session control over a typed API | `claude-code: src/entrypoints/sdk/` | have — `packages/sdk` | `packages/core` |
| CC-382 | Devcontainer support | Reference container for reproducible runs | `claude-code: .devcontainer/` | missing — no devcontainer | `new` |

### OpenClaw — deployment, health, telemetry

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-272 | Deployment matrix | Local, Docker, Compose, Fly, Render and Lightpanda targets | `openclaw: docs/vps.md` | partial — local and `serve` | `packages/server` |
| OC-273 | Container images | Documented image build and volume layout | `openclaw: docs/deployment/docker.md` | missing — no published image | `new` |
| OC-274 | Docker Compose stack | Compose file with gateway, database and volumes | `openclaw: docs/deployment/docker-compose.md` | missing — no compose file | `new` |
| OC-275 | Fly.io deploy | Machine config, volumes and secrets for Fly | `openclaw: docs/deployment/fly.md` | missing — no Fly config | `new` |
| OC-276 | Render deploy | Service descriptor and health path for Render | `openclaw: docs/deployment/render.md` | missing — no Render config | `new` |
| OC-277 | Service install | Install and run as an OS service | `openclaw: docs/cli/service.md` | have — `service install` | `packages/cli` |
| OC-278 | Health endpoints | Liveness and readiness endpoints with JSON detail | `openclaw: docs/gateway/health.md` | partial — status output only | `packages/server` |
| OC-279 | Diagnostics bundle | Collects config, logs and environment into one archive | `openclaw: docs/cli/diagnostics.md` | missing — no bundle command | `packages/cli` |
| OC-280 | Structured logging | Levelled JSON logs with per-component filters | `openclaw: docs/logging.md` | partial — server logs only | `packages/core` |
| OC-281 | OpenTelemetry export | Traces and metrics over OTLP | `openclaw: docs/telemetry/opentelemetry.md` | missing — no OTel export | `new` |
| OC-282 | Prometheus metrics | Metrics endpoint with a documented metric set | `openclaw: docs/telemetry/prometheus.md` | missing — no metrics endpoint | `packages/server` |
| OC-283 | CI policy | Required checks, CodeQL and workflow conventions | `openclaw: .github/workflows/` | partial — CI exists | `new` |
| OC-284 | Quality scenarios | Scenario files that assert behaviour end to end | `openclaw: qa/scenarios/` | missing — no scenario suite | `new` |
| OC-285 | Runtime launchers | Per-runtime `.mjs` launcher with a version gate | `openclaw: node-sqlite.mjs:8` | missing — Bun target, no probe | `packages/cli` |

---

## 16. Multi-client, remote and mobile

### Claude Code — remote control and multi-surface

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-383 | Remote session control | A terminal connects to a running session elsewhere | `claude-code: src/commands/bridge/index.ts:13` | partial — panel drives sessions | `packages/server` |
| CC-384 | Remote-safe command set | Separate allowlist for commands accepted remotely | `claude-code: src/commands.ts:619` | missing — no per-surface allowlist | `packages/core` |
| CC-385 | Multi-instance awareness | Detects other instances and warns about conflicts | `claude-code: src/utils/concurrentSessions.ts` | partial — write-ahead claims | `packages/core` |

### OpenClaw — many front-ends, channels, pairing

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-286 | Front-end matrix | CLI, TUI, Control UI, desktop, mobile and hub | `openclaw: docs/web/control-ui/feature-reference.md` | partial — CLI, TUI, app | `packages/app` |
| OC-287 | Control UI | Web UI for sessions, config, plugins and automations | `openclaw: docs/web/control-ui/feature-reference.md` | have — app shell and routes | `packages/app` |
| OC-288 | Channel accounts | Multiple accounts per channel with per-account config | `openclaw: docs/channels/` | partial — one account per channel | `packages/server` |
| OC-289 | Channel allowlists | Sender, group and thread allowlists per channel | `openclaw: docs/channels/` | missing — no allowlists | `packages/server` |
| OC-290 | Channel threading | Reply threading and idempotent send per channel | `openclaw: src/agents/tools/message-tool-execution.ts` | partial — basic threading | `packages/server` |
| OC-291 | Desktop app | Native macOS desktop client | `openclaw: GLOSSARY.md` | have — desktop app | `packages/app` |
| OC-292 | Node registration | Remote nodes advertise commands and capabilities | `openclaw: docs/gateway/nodes.md` | partial — `machine add` | `packages/server` |
| OC-293 | Remote command execution | Gateway invokes commands on a registered node | `openclaw: docs/gateway/nodes.md` | partial — `machine` CLI | `packages/server` |
| OC-294 | Mention and reply rules | Per-channel rules for when the agent responds | `openclaw: docs/channels/` | missing — no response rules | `packages/server` |
| OC-295 | Typing and presence indicators | Typing state and presence published to channels | `openclaw: docs/channels/` | missing — no presence | `packages/server` |

---

## 17. Voice and media

### Claude Code — voice and media input

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| CC-386 | Dictation | Push-to-talk transcription into the composer | `claude-code: src/commands/voice/index.ts:8` · `openclaw: docs/tools/voice.md` | have — dictation in composer | `packages/app` |
| CC-387 | Voice mode | Hands-free conversational voice session | `claude-code: src/commands/voice/index.ts:8` · `openclaw: extensions/voice` | partial — voice call mode | `packages/app` |
| CC-388 | Image input | Paste, drag or path an image into the turn | `claude-code: src/components/PromptInput/PromptInput.tsx:1151` | have — attachments and dropzone | `packages/app` |
| CC-389 | PDF input | Reads PDFs through the Read tool | `claude-code: src/tools/FileReadTool/FileReadTool.ts` · `openclaw: src/agents/tools/pdf-tool.ts` | partial — attachment, no parser | `packages/core` |
| CC-390 | Notebook input | Reads and edits `.ipynb` cells | `claude-code: src/tools/NotebookEditTool/NotebookEditTool.ts` | missing — no notebook support | `new` |
| CC-391 | Screenshot capture | Captures the terminal or window as an image | `claude-code: src/utils/screenshot.ts` · `openclaw: src/agents/tools/computer-tool.ts` | partial — screen capture plugin | `packages/app` |
| CC-392 | Clipboard image | Reads an image straight off the clipboard | `claude-code: src/components/PromptInput/PromptInput.tsx:1151` | have — clipboard paste | `packages/app` |
| CC-393 | Attachment pruning | Drops orphaned attachment files after a retention window | `claude-code: src/utils/attachments.ts` | partial — manual cleanup | `packages/core` |
| CC-394 | Media in tool results | Renders images returned by tools inline | `claude-code: src/components/messages/AssistantToolUseMessage.tsx` | have — media parts | `packages/session-ui` |

### OpenClaw — media generation, TTS, understanding

| ID | Feature | What it does | Source | Ours today | Landing spot |
| --- | --- | --- | --- | --- | --- |
| OC-296 | Text to speech | Speak replies through a configurable TTS provider | `openclaw: docs/tools/voice.md` | partial — `speak` command | `packages/core` |
| OC-297 | Wake word | Hands-free activation with a wake phrase | `openclaw: docs/tools/voice.md` | missing — no wake word | `new` |
| OC-298 | Image generation | Generate images from a prompt as a tool | `openclaw: extensions/image-gen` | partial — `generate` handler | `packages/core` |
| OC-299 | Video generation | Generate video from a prompt as a tool | `openclaw: extensions/video-gen` | partial — `generate` handler | `packages/core` |
| OC-300 | Music generation | Generate music from a prompt as a tool | `openclaw: extensions/music-gen` | missing — no music handler | `packages/core` |
| OC-301 | Image understanding | Describe and analyse images through a vision model | `openclaw: docs/tools/media.md` | partial — model vision support | `packages/core` |
| OC-302 | Video understanding | Summarise and query video content | `openclaw: docs/tools/media.md` | missing — no video analysis | `packages/core` |
| OC-303 | Audio transcription | Transcribe media files in place | `openclaw: docs/tools/media.md` | partial — dictation only | `packages/core` |
| OC-304 | TTS provider plugins | Provider-specific TTS backends | `openclaw: extensions/tts-*` | missing — one provider | `packages/core` |
| OC-305 | STT provider plugins | Provider-specific STT backends | `openclaw: extensions/stt-*` | missing — one provider | `packages/core` |
| OC-306 | Media in channels | Sends and receives media over chat channels | `openclaw: docs/channels/` | partial — attachments in bots | `packages/server` |

---

## Deliberately excluded

Capabilities present in the reference products that we are not copying, and why.

| Capability | Source product | Why not |
| --- | --- | --- |
| Session sharing by public link | OpenClaw | A public transcript URL is a data-exfiltration surface we do not want to own. |
| Anonymous telemetry | OpenClaw | Nothing leaves the machine without an explicit, visible action. |
| Bundled third-party skill pack (51 skills) | OpenClaw | Curating a vendor catalogue is a maintenance liability; install from the marketplace instead. |
| 189 bundled extension plugins | OpenClaw | Shipping every channel and provider in-binary makes the install unmaintainable. |
| Roughly 30 chat channel integrations | OpenClaw | Each channel is a permanent support contract; start with the two that carry real usage. |
| Native iOS, Android and Windows hub clients | OpenClaw | Three more clients to keep in step for no capability gain over the desktop app. |
| Tauri and swabble clients | OpenClaw | Duplicate shells around the same app; one client, done properly. |
| Nix packaging with an immutable mode | OpenClaw | Not our distribution path; the install script covers the supported platforms. |
| Multi-user gateway with roles | OpenClaw | One user per machine is the model; roles are a security fiction without real isolation. |
| Prompt-injection as a documented non-boundary | OpenClaw | We would rather keep the ambiguity unwritten than publish a stance we do not enforce. |
| LLM-judge auto-approval mode | Claude Code | A classifier deciding safety is slower and less predictable than a rule the user wrote. |
| Command-queue prompt injection from hooks | Claude Code | Hooks that rewrite user input invite silent behaviour changes. |
| Terminal setup installer | Claude Code | We are an Electron app; patching terminal profiles has no target. |
| Company startup announcements | Claude Code | Marketing copy inside the tool is noise. |
| Spinner verb packs | Claude Code | Cosmetic; the default verb set is enough. |
| Notebook editing | Claude Code | A Jupyter cell editor is a separate product surface with its own tooling. |
| Cloud-hosted execution | Claude Code | Running user work on our infrastructure changes the trust model entirely. |
| Advisor second model | Claude Code | Doubles cost per turn for a benefit we cannot measure. |
| Provider credit promo claims | OpenClaw | Promotional plumbing ages badly and is not a capability. |
| Agent-to-agent protocol (A2A) | OpenClaw | A second agent protocol before our own agent surface is stable. |
| Migration importers from other products | OpenClaw | Import fidelity is a promise we would have to keep forever. |

---

## Counts

Rows per section, with the have / partial / missing split.

| Section | Rows | have | partial | missing |
| --- | --- | --- | --- | --- |
| 1. Agent tools | 64 | 16 | 22 | 26 |
| 2. Permissions and sandbox | 53 | 6 | 10 | 37 |
| 3. Commands and slash surface | 79 | 19 | 33 | 27 |
| 4. Skills | 42 | 2 | 14 | 26 |
| 5. Plugins and marketplaces | 67 | 3 | 30 | 34 |
| 6. Hooks and automation | 48 | 3 | 12 | 33 |
| 7. Context and memory | 34 | 1 | 11 | 22 |
| 8. Models and providers | 38 | 7 | 21 | 10 |
| 9. Sessions and runtime | 42 | 8 | 18 | 16 |
| 10. MCP and integrations | 34 | 3 | 16 | 15 |
| 11. Input and transcript UI | 51 | 16 | 22 | 13 |
| 12. Settings, config and keybindings | 38 | 8 | 23 | 7 |
| 13. Sessions, files and cost UI | 19 | 6 | 6 | 7 |
| 14. Auth, secrets and trust | 29 | 3 | 13 | 13 |
| 15. Deploy, ops and diagnostics | 29 | 5 | 9 | 15 |
| 16. Multi-client, remote and mobile | 13 | 2 | 7 | 4 |
| 17. Voice and media | 20 | 4 | 10 | 6 |
| **Total** | **700** | **112** | **277** | **311** |

Rows total 700: `CC-001`–`CC-394` (394 rows) plus `OC-001`–`OC-306` (306 rows). IDs are contiguous and used once. A merged row counts once and carries both sources in its Source cell, separated by `·`. The column totals are the verdict on every row, so they sum to the row total.
