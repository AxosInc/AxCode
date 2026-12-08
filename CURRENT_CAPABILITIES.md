# Current Capabilities

What this repository already does, where each piece lives, and where the next piece plugs in.

This file is a map, not a plan. Every claim below was read out of the implementation. Where a
subsystem exists only as configuration or as a placeholder, it says so.

---

## 1. What this is

A coding agent with three shells over one engine:

| Shell | Path | What it is |
|---|---|---|
| Terminal | `packages/tui` | OpenTUI/Solid terminal interface |
| Desktop | `packages/desktop` | Electron app; loads the web UI and runs the CLI as a sidecar |
| Web UI | `packages/app` | Solid + Vite app, loaded by both the desktop shell and the browser |

All three talk to one HTTP server (`packages/server`), which hosts one engine (`packages/core`) per
Location. A Location is a project directory plus its configuration and credentials.

```
renderer (packages/app, Solid)
   │  window.electron (preload bridge)      ── desktop only
   ▼
preload ── MessagePort ──▶ main process (packages/desktop/src/main)
                              │  DesktopCli / BackgroundService
                              ▼
                        axcode  (CLI binary, packages/cli)
                              │  local HTTP + private credential
                              ▼
                        server (packages/server) ──▶ core (packages/core) ──▶ providers
```

The TUI takes the same shape without Electron: `packages/tui/src/index.tsx` connects to the server
over HTTP and renders from the same event stream.

---

## 2. Repository map

```
AxCode/
├─ opencode-app/            the whole source
│  ├─ packages/             35 TypeScript workspace packages
│  ├─ crates/               Rust crates
│  ├─ rune/                 native (Rust + WebView) shell
│  ├─ services/site/        documentation site
│  ├─ sdks/                 published SDKs
│  ├─ specs/                specifications
│  └─ script/               repo-wide build scripts
├─ docs/                    written documentation
├─ images/  langs/  themes/ screenshots, launcher translations, launcher themes
├─ release/                 release feed
├─ latest*.yml              update manifests
├─ SHA256SUMS               hashes of published files
├─ AxCode.bat          Windows terminal launcher
├─ axcode.sh           Linux terminal launcher
└─ ARCHITECTURE.md          structure and naming reference
```

### Packages

| Package | Role |
|---|---|
| `packages/schema` | Effect schemas for every wire type, config type and event. No dependencies. |
| `packages/protocol` | Public HTTP API definition + OpenAPI contract. |
| `packages/core` | The engine: sessions, prompts, tools, permissions, providers, plugins, config. |
| `packages/server` | HTTP server hosting `core` for one Location. |
| `packages/cli` | The `axcode` binary, CLI commands, and the background service. |
| `packages/tui` | Terminal interface. |
| `packages/client` | Typed client + SDK generation (`bun run generate`). |
| `packages/sdk` | Composes client, core and server for embedders. |
| `packages/util` | Cross-cutting helpers. `src/global.ts` owns every data/config/cache/state root. |
| `packages/app` | Web UI (Solid + Vite). |
| `packages/ui` | Design system: components, typography, wordmark. |
| `packages/session-ui` | Session rendering shared by app and TUI. |
| `packages/gui-plugins` | Built-in desktop GUI plugins (main + renderer halves). |
| `packages/plugin` | Plugin API surface, including the GUI plugin contract. |
| `packages/desktop` | Electron shell, packaging, updater. |
| `packages/codemode` | Code Mode sandbox runtime. |
| `packages/ai` | Provider transport layer and the AI SDK adapter. |
| `packages/process-daemon` | Detached worker processes. |
| `packages/data`, `packages/identity` | Data adapters, identity. |
| `packages/cli-rs` | Rust parity CLI used to diff behaviour against the TypeScript CLI. |
| `packages/lab` | Playwright component-lab pages. |
| `packages/nav-menus`, `theme`, `locale`, `merman`, `latex`, `patchmark`, `http-recorder`, `httpapi-codegen`, `simulation` | Supporting packages. |

Dependency direction, enforced by review:

```
schema → protocol
schema → core → server
schema, protocol → client
client, core, server → sdk
```

`client` runtime code may depend on `schema` and `protocol`, never on `core` or `server`.

---

## 3. Agent and execution loop

### Entry points

| File | Role |
|---|---|
| `packages/core/src/session/execution.ts` | Durable prompt admission, wake scheduling, interruption. |
| `packages/core/src/session/run-coordinator.ts` | Joins same-session resumes, coalesces wakeups, allows different sessions to run concurrently. |
| `packages/core/src/session/runner/index.ts` | The drain loop: steps until the session would go idle. |
| `packages/core/src/session/runner/step.ts` | One step: one `llm.stream` call, tool execution, retry classification. |
| `packages/core/src/session/runner/llm.ts` | Step orchestration, history reload, compaction hooks, title generation. |
| `packages/core/src/session/runner/retry.ts` | Retry decisions from a classified error. |
| `packages/core/src/session/runner/max-steps.ts` | Step ceiling and the prompt used when it is reached. |
| `packages/core/src/session/model-request.ts` | Builds the model request from history, instructions and tools. |
| `packages/core/src/session/model-transport.ts` | Sends it through `packages/ai`. |
| `packages/core/src/session/inbox.ts` | Durable queue of undelivered prompts. |

### Loop shape

1. `Session.prompt(...)` publishes `session.inbox.enqueued`. The projection inserts one durable
   `session_inbox` row, then schedules `SessionExecution.wake(sessionID)`.
2. Delivery publishes `session.inbox.delivered`; the projection consumes the inbox row and inserts
   the visible message in the same transaction.
3. The runner drains: one explicit `llm.stream` call per step, continuing from reloaded history. No
   in-memory tool loop.
4. Each step may return `Completed`, `Retry`, `RecoverFull`, `Compacted` or `OutputLimit`
   (`runner/step.ts`, `Outcome`).
5. A write-ahead execution claim marks a process-local busy period. Terminal completion, failure or
   user interruption releases it; shutdown interruption and process death preserve it, and startup
   recovery resumes claimed sessions with durable per-execution attempt accounting.

### Streaming

- `packages/core/src/session/runner/publish-stream-event.ts` turns provider deltas into session
  events.
- Events flow through `packages/core/src/bus.ts` into `packages/server/src/event-feed.ts` and out to
  clients over SSE / WebSocket.
- Tool call streaming is in `packages/core/src/tool.ts` plus `packages/core/src/tool-output.ts`
  (output clipping and summarising).

### Retries

- `packages/core/src/session/runner/retry.ts` classifies an `AIError` into a decision (retry, compact,
  fail).
- `packages/core/src/model-retry.ts` holds provider-level retry policy.
- `packages/core/src/session/error.ts` and `to-session-error.ts` normalise provider failures into
  `SessionError`.

### Interruption

- `SessionExecution` interruption targets the active process-local ownership chain.
- Interrupting a known but idle or locally unowned session is a no-op; the public API rejects an
  unknown session.
- `packages/core/src/tool/plugin/session-interrupt.ts` exposes `interrupt` to the model.

### Background work

- `packages/core/src/session/background.ts`, `background-result.ts` — detached session work.
- `packages/core/src/job.ts` — named jobs with results.
- `packages/core/src/process-daemon` (package) — detached workers that survive the server.

---

## 4. Providers and routing

### Provider plugins

`packages/core/src/plugin/provider.ts` registers the built-in providers:

Amazon Bedrock · Azure · Cerebras · ChatGPT · Cloudflare AI Gateway · Cloudflare Workers AI ·
Databricks · DeepAI · DigitalOcean · GitHub Copilot · OmniRoute · GitLab · Google AI Plan ·
Google Vertex · Kilo · LLM Gateway · LM Studio · Modal · Neon · Nvidia · Ollama · OpenCode ·
Snowflake Cortex · OpenAI · OpenRouter · Poe · SAP AI Core · vLLM · xAI · Zenmux · Claude Agent

Each lives in `packages/core/src/plugin/provider/<name>.ts`. Shared pieces:

| File | Role |
|---|---|
| `provider/configured.ts` | Providers declared in config. |
| `provider/dynamic.ts` | Providers loaded from npm at runtime. |
| `provider/sdk-factory.ts` | Installs/loads a provider SDK package on demand. |
| `provider/credential-settings.ts` | Which credential a provider needs. |
| `provider/refresh.ts` | Model list refresh. |
| `provider/attribution.ts` | Request attribution headers. |
| `provider/prompt-cache-key.ts` | Prompt cache key derivation. |
| `provider/openai-context-caps.ts` | Context window caps per OpenAI model. |
| `provider/openai-subscription-models.ts` | Models available on a subscription rather than an API key. |
| `provider/local.ts` | Local endpoint discovery. |

Transport lives in `packages/ai`: `packages/ai/src/effect/` for the wire layer, `aisdk.ts` and
`aisdk-native.ts` for the AI SDK adapter.

### Model catalogue

- `packages/core/src/models-dev/snapshot.txt` — a checked-in snapshot of the model catalogue
  (ids, modalities, capabilities, context limits, per-token pricing, per-API endpoints).
- `packages/core/src/models-dev.ts` and `models-dev/` — loading, refresh, and lookup.
- `packages/core/src/model.ts`, `model-resolver.ts`, `variant.ts` — resolution from config +
  catalogue + provider, including model variants and service tiers.
- `packages/schema/src/config/model.ts` — the config shape (`Selection`, request overrides).

### Tokens and cost

| File | Role |
|---|---|
| `packages/core/src/session/usage.ts` | Token normalisation and `calculateCost` (catalogue pricing, context-tier aware). |
| `packages/schema/src/token-usage.ts` | The token shape: input, output, reasoning, cache read/write. |
| `packages/schema/src/money.ts` | `Money.USD`. |
| `packages/core/src/session/stats.ts` | Per-session aggregates. |
| `packages/core/src/usage-limits.ts` | Account/provider usage limits surfaced to the UI. |
| `packages/core/src/tool/plugin/opencode.ts` → `models` | Model listing with pricing available to the model. |
| `packages/cli/src/commands/handlers/stats.ts` | `axcode stats`. |
| `packages/server/src/handlers/usage.ts` | Usage over HTTP. |

---

## 5. Built-in tools

Every tool is a plugin in `packages/core/src/tool/plugin/` and is registered in
`packages/core/src/plugin/internal.ts`. Each declares `name`, `description`, an Effect `input`/`output`
schema and an `execute` function. Permission action is shown where the tool asserts one.

| Tool | File | What it does | Permission |
|---|---|---|---|
| `read` | `read.ts` | Read a file or directory. Text with line numbers, images, PDFs. Paged via `offset`/`limit` (max 2000 lines / size cap). | `read` (`.env` asks by default) |
| `write` | `write.ts` | Create or overwrite a file. | `edit` |
| `edit` | `edit.ts` | Exact string replace; retries ignoring typographic quote/dash/space variants, then trailing whitespace. `replaceAll` supported. Preserves LF/CRLF. | `edit` |
| `patch` | `patch.ts` | Apply a structured multi-file patch. Grammar in `tool/patch-grammar.txt`, format in `tool/patch.txt`. | `edit` |
| `glob` | `glob.ts` | Path glob search. | `glob` |
| `grep` | `grep.ts` | Content search via ripgrep. | `grep` |
| `shell` | `shell.ts` | Run a shell command in the location. | `shell` |
| `webfetch` | `webfetch.ts` | Fetch a URL and convert to markdown/HTML. | `webfetch` |
| `websearch` | `websearch.ts` | Web search through a configured provider. | `websearch` |
| `todowrite` | `todo.ts` | Session todo list. Behind the `todo` flag, on by default. | — |
| `skill` | `skill.ts` | Load and run a skill. | `skill` |
| `subagent` | `subagent.ts` | Start a child session with another agent. | `subagent` |
| `question` | `question.ts` | Ask the user a structured question; blocks for a reply. | `question` |
| `cd` | `cd.ts` | Change the working directory for later steps. | — |
| `interrupt` | `session-interrupt.ts` | Interrupt the session. | — |
| `generate_image` | `image-generate.ts` | Image generation. | — |
| `generate_video` | `video-generate.ts` | Video generation. | — |
| `artifact_create` / `artifact_read` / `artifact_update` / `artifact_delete` | `artifact.ts` | Durable artifacts. Behind the `artifacts` flag. | — |
| `automation` | `automation.ts` | Create, list, pause, resume, delete automations. | — |
| `heartbeat` | `heartbeat.ts` | Inspect heartbeat targets, the alert ring, run a target now, acknowledge an alert. Requires the `heartbeat` flag. | — |
| `machine` | `machine.ts` | List, copy, move, forward, unforward on paired machines. | `machine_forward` |
| `list_mcp_events` | `mcp-events.ts` | Read MCP event history. | — |
| `list_mcp_resources` / `read_mcp_resource` | `mcp-resource.ts` | MCP resources. | — |
| `search` / `read` (session) | `session-search.ts` | Search and read past sessions. Requires the `sqlite_fts` flag. | — |
| `opencode` | `opencode.ts` | Meta tool: `rename`, `move`, `worktree_create`, `worktree_list`, `worktree_remove`, `models`. | — |

Code Mode adds `agent()` and `llm()` inside scripts (`codemode-agents.ts`,
`codemode-agents.md`), so one script can fan work out to subagents and make single model calls with
schema-checked results.

Supporting modules:

- `tool/runtime.ts` — tool execution host.
- `tool/read-filesystem.ts` — paged reads.
- `tool/model-policy.ts` — per-model tool availability.
- `tool/html-markdown.ts`, `tool/http-body.ts` — fetch conversion.
- `tool-output.ts` — clipping and summarising tool output before it re-enters context.
- `tool-input-repair.ts` (plugin) — repairs malformed tool arguments before execution.

---

## 6. Agents, modes and commands

### Agent definition

`packages/schema/src/config/agent.ts`:

```
model, request, system, description,
mode: "subagent" | "primary" | "all",
hidden, color, steps, disabled, permissions
```

Runtime agent state lives in `packages/core/src/agent.ts`; the built-in agents are added by
`packages/core/src/plugin/agent.ts`:

| Agent | Mode | Notes |
|---|---|---|
| `build` (`Agent.defaultID`) | primary | The default agent. |
| `general` | subagent | Multi-step work, cannot ask questions or spawn subagents. |
| `explore` | subagent | Read-only file search specialist; denies everything except shell, grep, glob, webfetch, websearch, read, external directories. |
| `reviewer` | subagent | Read-only review: reads, runs the project's checks, reports findings with file and line. Cannot edit, cannot start subagents, cannot ask questions. |
| `worker` | subagent | One scoped implementation task with full edit rights; cannot start subagents or ask questions. |
| `plan` | primary | Read-only planner. `packages/core/src/plugin/plan.ts`. |
| `compaction` | internal | Writes compaction summaries. |
| `title` | internal | Names conversations. |
| `summary` | internal | Writes change summaries. |

Agents can be declared in config (`agents`) or as markdown files loaded by
`packages/core/src/config/plugin/agent.ts`. `default_agent` selects the primary agent.

### Agent switching

- Model-facing: the `subagent` tool starts a child session on another agent.
- UI: agent pickers in `packages/tui/src/component/dialog-agent.tsx` and
  `packages/app/src/` session chrome.
- `packages/core/src/session/subagent-depth.ts`, `subagent-job.ts`, `subagent-completion.ts` govern
  nesting, job ownership and result delivery. A background child that stops on a free-usage limit
  reports nothing: Auto-rotate continues it and its next idle reports the real result, so the parent
  never sees a "Subagent failed" notice for a limit that is already being answered. The child's own
  status line, tab, sidebar row and inbox card hold the running/unread state for the same reason
  (`recovering(sessionID)` in `packages/app/src/shell/infinite-state.ts`).

### Slash commands

`packages/core/src/command.ts` is the command service. Three sources feed it:

| Source | Owner |
|---|---|
| Built-in `init` and `review` | `packages/core/src/plugin/command.ts` with prompts in `plugin/command/initialize.txt`, `plugin/command/review.txt` |
| Markdown commands on disk | `packages/core/src/config/plugin/command.ts` |
| MCP prompts, named `<server>:<prompt>` | `packages/core/src/plugin/command.ts` |

`Command.parseArguments` splits argument text on whitespace, keeping quoted strings and `[Image N]`
placeholders whole.

### Skills

- `packages/core/src/skill.ts` — the skill service.
- `packages/core/src/skill/discovery.ts` — remote index pull; skills are downloaded into
  `<cache>/skills/<hash>` and refreshed per version.
- `packages/core/src/config/plugin/skill.ts`, `skill-scan.ts`, `skill-file.ts` — directory and URL
  sources, watched and rescanned on change.
- `packages/core/src/config/plugin/instruction.ts` — the `.claude` / `.agents` compatibility path.
- `packages/core/src/plugin/skill/` — the built-in `opencode` skill (product documentation the agent
  can read about itself) and `report.md`.

A skill is a directory containing `SKILL.md` in the standard format. The `skill` tool loads one;
skills are also advertised in the system prompt.

---

## 7. Sessions, memory and context

### Storage

- SQLite through Drizzle: `packages/core/src/database/` (`database.ts`, `drizzle.ts`, `schema.sql.ts`,
  `migration.ts`, `migration.gen.ts`, `v1-migration.ts`).
- Engine-specific drivers: `sqlite.bun.ts`, `sqlite.node.ts`, `sqlite.workerd.ts`.
- Session tables: `packages/core/src/session/sql.ts`.
- Session service: `packages/core/src/session/store.ts`, `stored.ts`, `projector.ts`, `history.ts`,
  `message.ts`, `message-updater.ts`, `event.ts`, `info.ts`, `schema.ts`.
- Blobs: `packages/core/src/blob-store.ts` and the `blob` table; media can be stored once and
  referenced (behind the `media_blob` flag).
- Full-text session search: `session/search.ts`, `search-index.ts`, `search-build.ts`, behind the
  `sqlite_fts` flag.

Durable events are kept minimal: irreducible new facts only. Derived state is folded from the ordered
aggregate history at projection time.

### Instruction injection

- `packages/core/src/instruction-discovery.ts` — the discovery policy (`project`, `global`, `claude`)
  and the ordered file list.
- `packages/core/src/instructions/index.ts` — composable, hashed instruction sources. Identical values
  render identical bytes, so unchanged instructions do not invalidate the prompt cache.
- `packages/core/src/instructions/agent.ts`, `builtins.ts` — agent-scoped and built-in sources.
- `packages/core/src/session/instructions.ts`, `instruction-state.ts`, `instruction-entry.ts`,
  `cwd-instructions.ts` — per-session rendering and delta tracking.
- Files read: `AGENTS.md`, plus `CLAUDE.md` where no `AGENTS.md` exists (`instructions/index.ts`,
  `filenames()`). Discovery walks from the project directory upward.
- Config `instructions` adds explicit files or URLs; `packages/core/src/config/plugin/instruction.ts`
  loads them and `packages/core/src/reference.ts` resolves `@` references.

### System prompt

- `packages/core/src/session/system-prompt.ts` assembles it.
- Prompt variants live in `packages/core/src/plugin/system-prompt/`: `anthropic.txt`, `gpt.txt`,
  `gpt-6.2.txt`, `gpt-astra.txt`, `meta.txt`, `trinity.txt`, plus `AGENTS.md` describing the contract.
- `packages/core/src/plugin/verbosity.ts` and `plugin/optimize.ts` adjust instruction weight.

### Compaction

`packages/core/src/session/compaction.ts`:

- Trigger: `config.compaction.auto`, with `buffer` (a share of the window, e.g. `"20%"`, or a token
  count) and `keep.tokens`.
- `background: true` precomputes the summary as the session nears the limit so compaction does not
  block (`compaction-background.ts`).
- A shrinking ladder: `SHRINK_STEPS = [0.85, 0.7, 0.5, 0.35]`, reserve of `max(16k, 15% of window)`.
- Transcript levels, applied in order: `0` full, `1` outputs clipped, `2` outputs removed, `3`
  user-only, `4` omitted. `TRANSCRIPT_CLIP = 2000` characters.
- Image and PDF token estimates: 1500 / 2000.
- Precompute lead time 60s, cache lifetime 5 min, cache margin 30s, tail share 0.4, max 2 failures.
- Summary format and rules are in `SUMMARY_TEMPLATE` / `SUMMARY_RULES` in the same file.
- `compaction-subagents.ts` and `compaction-background.ts` keep subagent and job context across a
  checkpoint (behind the `compaction_jobs` flag).

### Personal workspace and memory

`packages/core/src/plugin/home-memory.ts`, behind the `home_memory` flag:

- A persistent personal workspace: `memory/`, `docs/`, `scripts/`, and user skills.
- `memory/projects/<name>/` for project-specific notes.
- Bounded: 4,000 chars per message, 40,000 per session, 200,000 total.
- A daily maintenance session reads recent conversations across projects and tidies it.

`packages/core/src/plugin/goal.ts` with prompts in `plugin/goal/` (`kickoff.txt`, `continuation.txt`,
`judge.txt`, `reminder.txt`) tracks a multi-turn objective and re-prompts toward it.

### Titles and summaries

`packages/core/src/session/title.ts`, `generate.ts`, and the `title` / `summary` agents.

---

## 8. MCP

`packages/core/src/mcp/`:

| File | Role |
|---|---|
| `index.ts` | Service, server registry, tool and prompt surface. |
| `client.ts` | Per-server client, tool calls, resources, prompts. |
| `connection.ts`, `stdio.ts`, `socket-client.ts` | Transports. |
| `pool.ts` | Connection pool. |
| `lifecycle.ts` | Start, stop, restart. |
| `oauth.ts` | OAuth flow for remote servers. |
| `resilience.ts` | Reconnect and cached tool listings (behind `mcp_resilience`). |
| `instructions.ts` | MCP-provided instructions merged into context. |
| `target.ts`, `errors.ts`, `event-stream.ts` | Addressing, errors, events. |

Config shape: `packages/schema/src/config/mcp.ts`; loader: `packages/core/src/config/plugin/mcp.ts`.
Servers contribute tools (`<server>_<tool>`), prompts (as slash commands), resources (through
`list_mcp_resources` / `read_mcp_resource`) and events (`list_mcp_events`).

`packages/core/src/plugin/mcp-skill.ts` loads skills from servers that implement the
`io.modelcontextprotocol/skills` extension (behind `mcp_skills`).
`packages/core/src/plugin/mcp-codemode-defaults.ts` decides which MCP tools are available inside Code
Mode.

---

## 9. Plugins and hooks

### Plugin loading

| File | Role |
|---|---|
| `packages/core/src/plugin.ts` | Plugin service: discovery, activation, transform batching. |
| `packages/core/src/plugin/module.ts` | Module loading. |
| `packages/core/src/plugin/supervisor.ts` | Supervision and reload. |
| `packages/core/src/plugin/host.ts` | Host process boundary. |
| `packages/core/src/plugin/service.ts` | Service registration. |
| `packages/core/src/plugin/source-directory.ts` | Directory sources. |
| `packages/core/src/plugin/internal.ts` | **The built-in plugin list, in activation order.** |
| `packages/core/src/plugin/promise.ts` | Deferred plugin handles. |
| `packages/core/src/plugin/warming.ts` | Warm-up work before the first prompt. |
| `packages/core/src/plugin/update.ts` | Plugin update checks. |

External plugins are declared in config (`plugins`) and loaded by
`packages/core/src/config/plugin/source.ts`. `Plugin.awaitActivation` exists, but server handlers never
wait for plugins and never turn a slow plugin into a timeout.

### Hook domains

`packages/core/src/plugin/hooks.ts` is the registry. Domains and events are declared in
`packages/plugin/src/effect/`:

| Domain | Events |
|---|---|
| `session` | `model.request`, `http.request`, `http.response`, `experimental.idle`, `experimental.model.resolve`, `experimental.ws.handshake`, `experimental.ws.receive`, `experimental.ws.send` |
| `tool` | `execute.before` (may fail with `Tool.Error` and cancel the call), `execute.after` |
| `shell` | `create.before` |
| `permission` | `evaluate`, `assert` |
| `aisdk` | SDK-level hooks |
| `push` | notification send hooks |

Only `tool.execute.before` may fail; every other domain is infallible.

### Transform surfaces

Plugins mutate state through ordered `transform` editors rather than by reaching into services:

| Surface | File |
|---|---|
| Agents | `plugin/src/effect/agent.ts` |
| Tools | `plugin/src/effect/tool.ts` (`list`, `get`, `add`, `update`, `remove`, `namespace`) |
| Commands | `plugin/src/effect/command.ts` |
| Skills | `plugin/src/effect/skill.ts` |
| MCP servers | `plugin/src/effect/mcp.ts` |
| Models | `plugin/src/effect/model.ts` |
| Providers | `plugin/src/effect/provider.ts` |
| References | `plugin/src/effect/reference.ts` |
| Web search | `plugin/src/effect/websearch.ts` |
| Worktrees | `plugin/src/effect/worktree.ts` |
| Artifacts | `plugin/src/effect/artifact.ts` |
| Integrations | `plugin/src/effect/integration.ts` |
| VCS | `plugin/src/effect/vcs.ts` |
| Storage | `plugin/src/effect/storage.ts` |
| RPC | `plugin/src/effect/rpc.ts` |

Instruction discovery has its own editor (`instruction-discovery.ts`, `Editor.add/update/remove`),
keyed by absolute path or URL, with map insertion order as render order.

### GUI plugins

`packages/plugin/src/gui/` defines the desktop plugin contract: `plugin.ts`, `host.ts`, `core.ts`,
`context.ts`, `file.ts`, `browser.ts`, `builtin.ts`, `icon-name.ts`, `host-apis.ts`.
`packages/core/src/plugin/host.ts` runs them in the main process; their renderer halves load into the
window. Built-in GUI plugins live in `packages/gui-plugins`.

---

## 10. Permissions

| File | Role |
|---|---|
| `packages/schema/src/permission.ts` | `Rule` (`action`, `resource`, `effect`), `Ruleset`, `Request`, `Reply` (`once` / `always` / `reject`), events `permission.asked` / `permission.replied`. |
| `packages/core/src/permission.ts` | The service: evaluate, assert, save, list. |
| `packages/core/src/permission/policy.ts` | Composable policy: ordered last-match-wins layers (defaults → agent → session), wildcard matching, case-insensitivity rules per platform and per resource shape. |
| `packages/core/src/permission/saved.ts` | Saved approvals. |
| `packages/core/src/permission/sql.ts` | Persistence. |
| `packages/core/src/managed-policy.ts` | Organisation statements from managed config; can deny outright. |

Effects are `allow`, `deny`, `ask`. Path actions (`external_directory`, `read`, `edit`) get
platform-aware case handling. `packages/core/src/config/plugin/policy.ts` loads config-declared rules;
`packages/schema/src/config/policy.ts` is the shape.

Permissions are enforced by tools calling `permission.assert(...)`, and by agents carrying a
`permissions` ruleset that layers over the defaults. The guardrail hook (§20) sits in front of the
same tools as a last line of defence, not as a second permission system.

---

## 11. Configuration

### Schema

Top-level keys, from `packages/schema/src/config.ts`:

```
agents            automations       commands          compaction        default_agent
enterprise        experimental      formatter         identifier        info
instructions      lsp               mcp               media             model
path              permissions       plugins           policies          providers
references        schema            share             shell             skills
snapshots         timezone          tool_output       type              update
username          warming           watcher           websearch         worktree
```

Per-area files in `packages/schema/src/config/`: `agent.ts`, `command.ts`, `compaction.ts`,
`experimental.ts`, `flag.ts`, `formatter.ts`, `lsp.ts`, `mcp.ts`, `media.ts`, `model.ts`, `plugin.ts`,
`policy.ts`, `provider.ts`, `reference.ts`, `shell.ts`, `tool-output.ts`, `warming.ts`, `watcher.ts`,
`websearch.ts`, `worktree.ts`.

### Loading

| File | Role |
|---|---|
| `packages/core/src/config/discovery.ts` | Source discovery: system dir, global dir, explicit file, project walk, `.claude` / `.agents` compatibility. |
| `packages/core/src/config/migrate.ts` | Renames a project's pre-rename config directory and files in place. |
| `packages/core/src/config/normalize.ts` | Canonicalisation and diagnostics. |
| `packages/core/src/config/variable.ts` | `${env:...}` substitution and `@` references. |
| `packages/core/src/config/watch.ts` | Watch plan for config inputs. |
| `packages/core/src/config/markdown.ts` | Markdown-sourced config fragments. |
| `packages/core/src/config.ts` | The service: load, merge, reload, `update` patches. |

Config file names are discovered as `opencode.json(c)`, then `jewishcode.json(c)`, then
`axcode.json(c)` (later wins), and the directories `.opencode/`, `.jewishcode/`, `.axcode/`. The two
earlier names are migrated to the current one on first load; the newest generation is checked first,
so a machine holding both keeps the fork's data.

### Settings UI

`packages/app/src/settings/` holds the desktop settings surface:

`about`, `appearance`, `experimental`, `general`, `keybinds`, `models`, `notifications`, `providers`,
`servers`, `workspaces` — each with a page, a state machine and tests. Search across settings is in
`settings/search-*.ts`. The TUI has equivalents in `packages/tui/src/component/dialog-*.tsx`
(`dialog-config`, `dialog-theme-list`, `dialog-keybind`-equivalent via `config/keybind.ts`,
`dialog-model`, `dialog-agent`, `dialog-mcp`, `dialog-skill`, `dialog-experiments`,
`dialog-workspaces`, `dialog-status`, `dialog-speed`, `dialog-variant`, `dialog-update`).

Per-server pages — providers, models, extensions, automation, auto-jb, projects and workspaces — render
inside `SettingsServerDataScope`, because each reads and writes that server's config through its SDK.
`auto-jb` is Auto JB: one file per model, picked with the native file picker (or dropped into the
project) and written to `auto_jb.entries`; the server attaches it to that model's requests as
`Instructions from: <path>`, the same way it renders `AGENTS.md`. A project needs no entry at all: with
the switch on, `SessionAutoJb` looks in `<project>/.axcode/jailbreak` (and `.opencode/jailbreak`) for
`<provider>__<model>/AGENTS.md`, then a project-wide file, then `JB.md` beside `AGENTS.md`, and reads
whichever extension `auto_jb.extensions` accepts. `auto_jb.scope` decides whether a discovered file is
re-read every request or pinned at the start of a conversation. The bottom bar's **Auto JB** button is
a switch over `auto_jb.enabled`. The old **JB presets** dialog is gone: the presets it listed are a
section of the Auto JB tab that writes a preset into a project as that model's own file.

---

## 12. Feature flags

`packages/schema/src/config/flag.ts` is the registry. Read with `Flag.enabled("<key>")` from
`packages/core/src/flag.ts`; resolution in `packages/core/src/flag/resolve.ts`.

**Every flag is on in every build channel** — release, beta, dev, local, packaged desktop. A flag is
off only when something turns it off: `-<key>` in `OPENCODE_FLAGS`, or `experimental.<key>: false` in
config. `OPENCODE_FLAGS=all` turns everything on.

| Flag | What it enables |
|---|---|
| `todo` | The `todowrite` tool. |
| `media_blob` | Store session media once in a deduplicated blob table. |
| `artifacts` | Artifacts backed by pluggable providers. |
| `console_watches` | Watch Slack threads, GitHub PRs/issues/commits/Actions and MCP server events; wake sessions on change. |
| `model_speeds` | Present a model's faster/slower service tiers as speeds of one model. |
| `full_codemode` | The full Code Mode work in progress. |
| `codemode_agents` | `agent()` and `llm()` inside Code Mode scripts. |
| `machines` | Machine-prefixed tool paths (`gpu:/work/train.py`). |
| `home_memory` | The shared personal workspace and its daily maintenance session. |
| `project_overlay` | A personal config dir per project, layered above the repo's own. |
| `opencode_api` | `fetch("opencode:///api/...")` inside Code Mode. |
| `mcp_resilience` | Keep MCP tools available across dropped connections. |
| `mcp_skills` | Skills offered by MCP servers. |
| `compaction_jobs` | List subagents and background jobs in compaction checkpoints. |
| `sqlite_fts` | Full-text session index plus the session search/read tools. |
| `google_ai_plan` | Sign in with Google (AI Ultra). |
| `browser_stream_tunnel` | Stream remote desktop browser traffic over a binary WebSocket. |
| `heartbeat` | The local always-on heartbeat: proactive target checks, a bounded alert ring, and a `heartbeat` tool. |
| `guardrails` | Stop tool calls that touch secret files or run destructive commands before they run, with an allowlist. |

Resolution order, highest priority first: `OPENCODE_FLAGS` → `experimental.<key>` in the
highest-priority config document → `experimental.all_flags: true` → on. `experimental.all_flags:
false` falls through to the default rather than turning anything off.

Toggles exist in three places: Settings → Experimental → Feature flags
(`packages/app/src/settings/experimental/experimental.tsx`, controller in
`settings/experimental/flags.ts`), the TUI Experiments dialog
(`packages/tui/src/component/dialog-experiments.tsx`), and config / `OPENCODE_FLAGS`. Settings writes
`experimental.<key>` through `Config.Patch` (`packages/schema/src/config.ts`) and `applyPatch`
(`packages/core/src/config.ts`).

---

## 13. CLI

Entry: `packages/cli/src/index.ts`. Command tree: `packages/cli/src/commands/commands.ts`, handlers in
`packages/cli/src/commands/handlers/`.

### Commands

```
axcode [directory]
  upgrade | update [target] [--method]
  uninstall [--dry-run] [--force]
  acp
  api
  debug
  agents
  config
  heap-dump
  paths
  auth    list | login | logout | export | import | switch
  mcp     list | add | auth | logout
  plugin  list | add | check | update | remove
  models
  stats
  heartbeat status | list | run <id> | ack <id>
  mini
  run
  session list | delete | export | import
  service start | restart | status | stop | get | set | unset | reload
  machine add | list | remove | update
  pair
  serve
  reload
```

### Root flags

| Flag | Meaning |
|---|---|
| `--standalone` | Run with a private server instead of the background service. |
| `--server <url>` | Connect to a given server. |
| `--print-logs` | Print logs to stderr. |
| `--auto` | Auto-approve permissions that are not explicitly denied. |
| `--yolo`, `--dangerously-skip-permissions` | Hidden aliases of the above. |
| `--continue`, `-c` | Continue the last session. |
| `--session <id>`, `-s` | Continue or create a session by ID. |
| `--prompt <text>` | Prompt to use. |
| `directory` | Directory to start in. |

Per-command flags are declared inline in `commands.ts` (for example `--method` on `upgrade`,
`--dry-run` / `--force` on `uninstall`, `--url` on `pair`).

### Environment variables

86 `OPENCODE_*` variables are read across `packages/core`, `packages/cli` and `packages/desktop`.
Grouped:

| Group | Examples |
|---|---|
| Paths and identity | `OPENCODE_CONFIG`, `OPENCODE_CONFIG_DIR`, `OPENCODE_CONFIG_CONTENT`, `OPENCODE_DB`, `OPENCODE_USER_DATA`, `OPENCODE_RESOURCES_PATH`, `OPENCODE_NATIVE_DIR`, `OPENCODE_MODELS_PATH`, `OPENCODE_MODELS_URL` |
| Channel and version | `OPENCODE_CHANNEL`, `OPENCODE_VERSION`, `OPENCODE_ARTIFACT`, `OPENCODE_CLIENT`, `OPENCODE_TUI_CHANNEL` |
| Server | `OPENCODE_SERVER_PASSWORD`, `OPENCODE_PASSWORD`, `OPENCODE_SSH_ASKPASS_PORT`, `OPENCODE_SSH_ASKPASS_TOKEN` |
| Disables | `OPENCODE_DISABLE_AUTOUPDATE`, `OPENCODE_DISABLE_MODELS_FETCH`, `OPENCODE_DISABLE_CLAUDE_CODE`, `OPENCODE_DISABLE_CLAUDE_CODE_SKILLS`, `OPENCODE_DISABLE_CLAUDE_CODE_PROMPT`, `OPENCODE_DISABLE_PROJECT_CONFIG`, `OPENCODE_DISABLE_FILEWATCHER`, `OPENCODE_DISABLE_GZIP`, `OPENCODE_DISABLE_FREE_MODELS`, `OPENCODE_DISABLE_CHANNEL_DB`, `OPENCODE_DISABLE_EMBEDDED_WEB_UI` |
| Experiment | `OPENCODE_EXPERIMENTAL_FILEWATCHER`, `OPENCODE_EXPERIMENTAL_ICON_DISCOVERY`, `OPENCODE_EXPERIMENTAL_PUSH_RELAYS` |
| Flags | `OPENCODE_FLAGS` |
| Desktop | `OPENCODE_DESKTOP_CLI_BINARY`, `OPENCODE_DESKTOP_CLI_DEV`, `OPENCODE_DESKTOP_SERVER_CHANNEL`, `OPENCODE_DESKTOP_USER_DATA`, `OPENCODE_DESKTOP_TEST_ROOT`, `OPENCODE_DESKTOP_REMOTE_DEBUGGING_PORT`, `OPENCODE_DESKTOP_MEMORY_LOG`, `OPENCODE_DESKTOP_ISOLATED_SERVER`, `OPENCODE_DESKTOP_DISABLE_PROTOCOL_REGISTRATION`, `OPENCODE_DESKTOP_CLI_AUTO` |
| Provider/tooling | `OPENCODE_API_KEY`, `OPENCODE_PROVIDER_PROFILE_JSON`, `OPENCODE_MODELS_PATH`, `OPENCODE_GITLAB_AUTH_CLIENT_ID`, `OPENCODE_GIT_BASH_PATH`, `OPENCODE_NODE_PTY_PATH`, `OPENCODE_PTY_BIN`, `OPENCODE_LIBC` |

---

## 14. Terminal interface

`packages/tui/src/`:

- `index.tsx`, `app.tsx`, `runtime.tsx` — boot and render loop.
- `component/` — dialogs and panels: command palette, agent, config, debug, error details,
  experiments, highlights, image preview, integration, MCP, model, model-free, open, pair,
  session list, session rename, shell output, skill, speed, stash, status, theme list, update,
  variant, workspace file changes, workspaces, worktree name.
- `feature-plugins/system/storybook` — fixture-driven stories that render production components.
- `config/keybind.ts` — **every default keybinding**, as a `Definitions` map with a description per
  entry. `LeaderDefault = "ctrl+x"`. Notable defaults: `ctrl+c`/`ctrl+d`/`<leader>q` exit,
  `ctrl+p` command palette, `ctrl+l` clear, `escape`/`q` close diff, `j`/`k` move, `[`/`]` hunks,
  `n`/`p` files, `b` file tree, `s` single patch, `d` switch source, `v` split/unified,
  `f` fullscreen, `m` mark reviewed, `?` help.
- `theme/` — themes and resolution.
- `plugin/` — TUI plugin host.
- `mini/` — the reduced interface.
- `prompt/` — the prompt editor (syntax, parsers, completion).
- `attention.ts`, `attention-sounds.*` — attention signals and sounds.
- `clipboard.ts`, `editor.ts`, `editor-zed.ts` — clipboard and external editor integration.
- `util/` — scroll, selection, diff, form, highlights, permission, session, todo, usage limits,
  filetype, path, renderer, marquee, media, locale.

---

## 15. Desktop app and web UI

### Electron main process

`packages/desktop/src/main/`:

| Folder | Responsibility |
|---|---|
| `lifecycle/` | `configure.ts` (app name, app ID, userData, migration), single-instance lock, `machine.ts`, quit handling, `marks.ts`, `launch-links.ts`. |
| `windows/` | Creation, appearance, protocol/scheme, reveal state machine, snapshots. |
| `ipc.ts`, `ipc-handlers/` | Handler composition; one file per domain (`app`, `files`, `menu`, `plugins`, `storage`, `window`, `events`). |
| `service/` | Sidecar lifecycle, CLI discovery, stale-process cleanup, database recovery, updates. |
| `storage/` | Settings store, storage snapshot, legacy key reads. |
| `plugin/` | GUI plugin host and credentials. |
| `deep-links/` | Deep-link routing. |
| `native/`, `notifications/`, `diagnostics/`, `files/` | OS integration and diagnostics. |

IPC contract: `packages/desktop/src/shared/ipc-contract.ts`; transport:
`src/main/ipc-transport.ts` and `src/shared/ipc-transport.ts` over `MessageChannelMain`; RPC:
`src/shared/ipc-rpc.ts`; state machine: `src/main/ipc-machine.ts`. The renderer reaches main only
through `window.electron` (preload) and the RPC client in `src/renderer/api.ts`.

Boot order is documented in `ARCHITECTURE.md` §5 and implemented in `src/main/index.ts`.

### Web UI

`packages/app/src/`:

`automations/`, `composer/`, `home/`, `new-session/`, `providers/`, `runtime/`, `servers/`,
`session/`, `settings/`, `shell/`, `tips/`, `usage/`, `voice/`, `workspaces/`, `lab/`.

Notable runtime pieces: `runtime/i18n/` (typed i18n, locale, plural rules), `runtime/` resources and
suspense guards, `session/` chat surface, `composer/` input, `usage/` cost and token display,
`voice/` speech, `tips/` onboarding hints, `workspaces/` project management including
`project-lsp.ts` settings.

---

## 16. Server HTTP API

`packages/server/src/`:

- `api.ts` — route table; `routes.ts`, `handlers.ts` — wiring; `handlers/` — one file per domain:
  `agent`, `artifact`, `automation`, `blob`, `command`, `config`, `credential`, `debug`, `event`,
  `flag`, `form`, `fs`, `generate`, `heartbeat`, `integration`, `job`, `location`, `machine`, `mcp`, `media`,
  `message`, `migration`, `model`, `permission`, `persistent-pty`, `plugin`, `project`, `provider`,
  `pty`, `pty-socket`, `push`, `reference`, `rpc`, `server`, `session`, `session-error`, `shell`,
  `skill`, `space`, `usage`, `vcs`, `voice`, `websearch`, `worktree`, plus `experimental/`.
- `middleware/` — auth, CORS, content headers, range, request site, tracing.
- `event-feed.ts` — SSE/WebSocket event stream.
- `pairing.ts`, `auth.ts` — device pairing and local credentials.
- `workerd.ts`, `space-store.ts`, `service-status.ts` — alternate runtimes and status.

The public contract is `packages/protocol`; generated clients land in `packages/client` and
`packages/sdk` via `bun run generate`.

---

## 17. Storage and paths

Computed in `packages/util/src/global.ts` from `const app = "axcode"`, rooted at the XDG base
directories (`global-roots.ts`); Windows uses the dot-directory defaults.

| Purpose | Windows | Linux / macOS |
|---|---|---|
| Data | `%USERPROFILE%\.local\share\axcode` | `$XDG_DATA_HOME/axcode` |
| Config | `%USERPROFILE%\.config\axcode` | `$XDG_CONFIG_HOME/axcode` |
| Cache | `%USERPROFILE%\.cache\axcode` | `$XDG_CACHE_HOME/axcode` |
| State | `%USERPROFILE%\.local\state\axcode` | `$XDG_STATE_HOME/axcode` |
| Temp | `%TEMP%\axcode` | `$TMPDIR/axcode` |
| CLI bin | `<cache>/bin` | `<cache>/bin` |
| Logs | `<data>/log/*.log` | `<data>/log/*.log` |
| Settings store | `<userData>/axcode.settings` | same |
| Database | `axcode.db` / `axcode-<channel>.db` | same |

`packages/util/src/legacy-paths.ts` migrates the pre-rename paths on first run.
`ARCHITECTURE.md` §11 has the full table and the owner of each migration.

---

## 18. Extension points

Where new capability goes, by kind.

### Add a tool

1. Create `packages/core/src/tool/plugin/<name>.ts` exporting `name`, `Input`, `Output` and a
   `Plugin` whose `effect` calls `ctx.tool.transform(editor => editor.add({ ... }))`. Copy the shape
   from `tool/plugin/cd.ts` (smallest complete example) or `tool/plugin/read.ts`.
2. Register the plugin in the `pre` array of `packages/core/src/plugin/internal.ts`.
3. If it needs approval, call `permission.assert({ action, resources, ... })` inside `execute` and add
   the action to the docs in §10.
4. If it should be hidden from some models, add a rule in `tool/model-policy.ts`.

### Add a provider

1. Create `packages/core/src/plugin/provider/<name>.ts`.
2. Append it to `ProviderPlugins` in `packages/core/src/plugin/provider.ts`.
3. Declare credential requirements in `provider/credential-settings.ts` and, if it needs its own SDK,
   let `provider/sdk-factory.ts` install it on demand.

### Add a web search backend

Create `packages/core/src/plugin/websearch/<name>.ts` and append it to `WebSearchPlugins` in
`packages/core/src/plugin/websearch/index.ts`. Shape: `packages/plugin/src/effect/websearch.ts`.

### Add a hook

1. Declare the event in `packages/plugin/src/effect/<domain>.ts`.
2. Wire the domain into `Domains` in `packages/core/src/plugin/hooks.ts` if it is a new domain.
3. Trigger it with `hooks.trigger(domain, name, event)` where the event happens. Registration from a
   plugin is `ctx.hooks.register(domain, name, callback, options)`.

### Inject context or instructions

- Files: `packages/core/src/config/plugin/instruction.ts` (config `instructions`), or add a source in
  `packages/core/src/instructions/` and register it in `instructions/builtins.ts`.
- Per-turn text: `packages/core/src/session/instructions.ts` and
  `packages/core/src/session/system-prompt.ts`.
- New instruction files in a project: extend `filenames()` in `packages/core/src/instructions/index.ts`.

### Add an agent

- Built-in: `packages/core/src/plugin/agent.ts` (`ctx.agent.transform`).
- Config-declared: `packages/core/src/config/plugin/agent.ts`; shape in
  `packages/schema/src/config/agent.ts`.
- Markdown-declared: the same loader, reading the configured agent directory.

### Add a slash command

- Built-in: `packages/core/src/plugin/command.ts`, with the prompt as a `.txt` import.
- On disk: `packages/core/src/config/plugin/command.ts`.
- From MCP: automatic through `mcp.prompts()` in the same plugin.

### Add a skill

Drop `<name>/SKILL.md` into a configured skill directory, or publish a remote index consumed by
`packages/core/src/skill/discovery.ts`. Watch and rescan already handle changes
(`config/plugin/skill.ts`).

### Add a config option

1. Add the schema in `packages/schema/src/config/<area>.ts` and wire it into
   `packages/schema/src/config.ts`.
2. Add normalisation in `packages/core/src/config/normalize.ts`.
3. Add a loader/observer plugin under `packages/core/src/config/plugin/` and register it in the `post`
   array of `packages/core/src/plugin/internal.ts`.

### Add a feature flag

Add a key and description to `registry` in `packages/schema/src/config/flag.ts`. It defaults to on
everywhere, so also add a switch: an entry in `flagTitles` in
`packages/tui/src/component/dialog-experiments.tsx` (the list is built from `ConfigFlag.keys`), and
`settings.experimental.flags.<key>.title` / `.description` in `packages/app/src/runtime/i18n/en.ts`
(the settings page renders one row per registry key automatically). Read it with
`Flag.enabled("<key>")`. Add it to `ui` if clients must see it.

### Add an HTTP endpoint

1. Declare it in `packages/protocol`.
2. Implement in `packages/server/src/handlers/<domain>.ts` and wire it in `handlers.ts` / `api.ts`.
3. Run `bun run generate` from `packages/client`.

### Add a GUI plugin surface

`packages/plugin/src/gui/` — `plugin.ts` for the contract, `host-apis.ts` for what the host exposes,
`modules.ts` for the module map. Built-in instances live in `packages/gui-plugins`.

### Add a TUI dialog or keybinding

- Dialog: `packages/tui/src/component/dialog-<name>.tsx`, following an existing one.
- Keybinding: add an entry to `Definitions` in `packages/tui/src/config/keybind.ts`. It is
  user-overridable through config automatically.

### Add a settings page

`packages/app/src/settings/` — a page component, a state machine, a search-index entry in
`settings/search-index.ts`, and a route in `settings/pages.ts`.

### Add an LLM transport

`packages/ai/src/effect/` for the wire layer, `aisdk.ts` / `aisdk-native.ts` for the AI SDK adapter,
then a provider plugin that selects it.

---

## 19. Heartbeat and proactive triggers

The local always-on loop. It does not schedule anything itself: each configured target becomes an
automation (`heartbeat:<id>`), so the existing scheduler's leader lease, doorbell, interval/cron
parsing and outcome bookkeeping carry it.

| Piece | Path |
|---|---|
| Config | `packages/schema/src/config/heartbeat.ts` — `heartbeat: { enabled, every, maxRunsPerDay, targets[] }` |
| Wire shapes | `packages/schema/src/heartbeat.ts` — `Target`, `Check`, `Alert`, `Status`, `CheckOutput` |
| Checks | `packages/core/src/heartbeat/check.ts` — `file-changed`, `git-status`, `log-tail`, `command-exit` |
| Alert ring | `packages/core/src/heartbeat/alert.ts` — 200 entries in KV, deduped per target/digest for 30 minutes |
| Service | `packages/core/src/heartbeat.ts` — `status`, `check`, `sync`, `ack`, `alerts` |
| Seeder | `packages/core/src/plugin/heartbeat.ts` — syncs on activation and on config updates |
| Tool | `packages/core/src/tool/plugin/heartbeat.ts` — namespace `heartbeat` |
| HTTP | `GET /api/heartbeat`, `POST /api/heartbeat/run`, `POST /api/heartbeat/ack` |
| CLI | `axcode heartbeat status`, `list`, `run <id>`, `ack <id>` |
| Settings | `packages/app/src/settings/general/heartbeat.tsx` - Settings › Automation › Heartbeat |

**Quiet by default.** The seeded automation runs a Code Mode body calling
`tools.heartbeat.check({ id })`; the body returns no `send` when the check reports no attention, so a
clean repo produces no prompt, no alert and no wake. Attention raises one alert, and only a target with
a `session` or `agent` also receives the prompt. `quiet: [{ from, to }]` windows (wrapping past
midnight) and `maxRunsPerDay` bound the noise a tight interval can make.

```jsonc
{
  "heartbeat": {
    "every": "15 minutes",
    "targets": [
      {
        "id": "repo",
        "prompt": "Check the repo for anything that needs my attention.",
        "checks": [{ "type": "git-status" }, { "type": "log-tail", "path": "logs/app.log" }],
        "quiet": [{ "from": "22:00", "to": "08:00" }]
      }
    ]
  }
}
```

---

## 20. Guardrails and goal verification

Two features that share one idea: the model should not have the last word on whether it is allowed to
do something, or on whether it is finished.

### Guardrails

A tool-hook layer in front of `read`, `write`, `edit`, `patch`, `glob`, `grep` and `shell`. It runs on
every call, whether the model wrote it or a Code Mode script did.

| Piece | Path |
|---|---|
| Config | `packages/schema/src/config/guardrail.ts` — `guardrail: { enabled, secrets, destructive }` |
| Hook | `packages/core/src/plugin/guardrail.ts` — `tool.execute.before`, fails the call with `ToolFailure` |
| Rules | `packages/core/src/plugin/guardrail/rules.ts` — secret globs, destructive patterns, glob matcher |
| Flag | `guardrails` |

Two rule families:

- **Secrets.** `.env` / `.env.*`, `*.pem`, `*.key`, `*.p12`, `*.pfx`, `*.jks`, `id_rsa*`, `id_ed25519*`,
  `id_ecdsa*`, `.ssh/**`, `.aws/**`, `.gnupg/**`, `credentials`, `credentials.json`,
  `service-account*.json`, `.npmrc`, `.pypirc`, `.netrc`, `.git-credentials`. Patterns match the path
  the tool received, not a resolved absolute path, so a relative and an absolute miss both land.
- **Destructive commands.** `rm -rf`, `rm -r` on a root/home/glob target, `git reset --hard`,
  `git clean -f`, `git push --force`, `git checkout -- .`, `drop table|database|schema`,
  `truncate table`, `mkfs`, `dd ... of=/dev/`, `shutdown`/`reboot`/`halt`/`poweroff`,
  `chmod -R 777 /`, `curl|wget | sh`, and the fork bomb.

Modes are `deny` (default) and `warn`. There is no `ask`: a blocked call returns a message that tells
the model to ask the user in the conversation and then repeat the call, which keeps the approval in
the transcript instead of in a modal the user has to catch. `allow` lists win over `patterns` and
`extra` unconditionally.

```jsonc
{
  "guardrail": {
    "secrets": { "mode": "deny", "allow": [".env.example", "test/fixtures/*.pem"] },
    "destructive": { "mode": "deny", "extra": ["\\bmycli\\s+purge\\b"] }
  }
}
```

`enabled: false` or the `guardrails` flag off turns the hook off entirely. Every block logs a warning
with the tool, session and directory; the call never runs.

### Goal verification rounds

`/goal` already runs a reviewer loop: the reviewer returns `continue`, `wait`, `done` or pauses. Where
it used to trust `done`, it now spends one synthetic round asking the model to prove it.

| Piece | Path |
|---|---|
| Config | `packages/schema/src/config/goal.ts` — `goal.verify: string[]`, `goal.verifyRounds` |
| Gate | `packages/core/src/plugin/goal.ts` — the `done` branch |
| Counter | `packages/schema/src/goal.ts` — `State.verifications` |

On `done`, if `goal.verify` is non-empty and `State.verifications` is under `goal.verifyRounds`
(default 1, capped at 5), the plugin increments `rounds` and `verifications`, stores the reason
`Verification commands must pass before the goal is complete`, and injects a synthetic continuation
naming each configured command, telling the model to run them with `shell`, read the exit status and
fix what fails. The last round says so explicitly: report what is broken instead of claiming success.
A failing command therefore cannot trap the loop — the round is bounded, and the goal completes after
the last one whatever the outcome.

```jsonc
{
  "goal": {
    "verify": ["bun run typecheck", "bun test"],
    "verifyRounds": 2
  }
}
```

### Agent roles

Two subagent roles were added beside `explore`, so the goal loop and `/review`-style work have a
read-only reviewer and a scoped implementer:

| Agent | Mode | Permissions |
|---|---|---|
| `reviewer` | subagent | reads, greps, globs, runs `shell`, fetches the web; `.env` read denied, `edit` denied, `subagent` denied, `question` denied |
| `worker` | subagent | full edit set; `subagent` denied, `question` denied — it reports back instead of asking mid-task |

Prompts live in `packages/core/src/plugin/agent.ts`. `reviewer` reports findings as file, line and
failure mode; `worker` makes the smallest complete change and states what it changed. Neither can
spawn further subagents, so a delegated task cannot fan out.

---

## 21. Marketplace

Reads Claude Code style plugin marketplaces and installs what they ship into the directories the config
loaders already read. No new loader: an installed skill is a `SKILL.md` under `skills/`, a command is a
markdown file under `commands/`, an agent is a markdown file under `agents/`, and an MCP server is an
entry in `axcode.json` under `mcp.servers`.

| Piece | Path |
|---|---|
| Config | `packages/schema/src/config/marketplace.ts` — `marketplace: { enabled, sources[], scope, autoUpdate, allowScripts, refresh }` |
| Wire shapes | `packages/schema/src/marketplace.ts` — `Kind`, `Item`, `File`, `Preview`, `Installed`, `Status`, `Search`, `Change` |
| Catalog | `packages/core/src/marketplace/catalog.ts` — resolve a source, fetch `marketplace.json`, read a plugin's files, cache |
| Scan | `packages/core/src/marketplace/scan.ts` — skills, commands, agents, hooks, `.mcp.json`, metadata, README |
| Adapt | `packages/core/src/marketplace/adapt.ts` — Claude shape to AxCode shape, name prefixes, MCP server mapping |
| Install | `packages/core/src/marketplace/install.ts` — write the plan, merge MCP servers, hold the lock, revert exactly that |
| Service | `packages/core/src/marketplace.ts` — `status`, `search`, `preview`, `install`, `update`, `remove`, `installed` |
| Auto-update | `packages/core/src/plugin/marketplace.ts` — one `update()` on activation |
| HTTP | `packages/protocol/src/groups/marketplace.ts` + `packages/server/src/handlers/marketplace.ts` |
| CLI | `packages/cli/src/commands/handlers/marketplace/*` |
| Settings | `packages/app/src/settings/providers/marketplace.tsx` + `marketplace-machine.ts` |
| Flag | `marketplace` |

- **Sources.** `owner/repo`, `owner/repo#ref`, a `github.com` URL (with an optional `/tree/<ref>`), or a
  local directory holding `marketplace.json` or `.claude-plugin/marketplace.json`. `owner/repo` is
  matched before the local-directory branch, because it is not a URL and would otherwise be read as a
  relative path. Another host is refused with its name instead of fetched.
- **Defaults.** With no `sources` set, the reader uses `anthropics/claude-plugins-official`,
  `anthropics/claude-code`, `anthropics/skills`, `anthropics/knowledge-work-plugins`,
  `obra/superpowers`, `xmtp/claude-plugins` and `anthropics/claude-plugins-community`. Setting the key
  replaces that list.
- **Remote catalog entries.** An entry that points at another repository (`{ source: "git-subdir", url,
  path, ref }`, `{ source: "url", url, sha }`, `{ source: "github", repo }`) is read from there, keeping
  a relative `path` inside it; most of the official catalog is published that way. A non-GitHub host or a
  `path` escaping its repository is listed with an error.
- **Cache.** Remote catalogs and plugin files live under `Global.cache/marketplace/<hash>/` for
  `marketplace.refresh` (default `6 hours`), re-read with `force`. Local sources are always read live.
- **Installs** land in `Global.config` when the request's `scope` is `global`, in `<project>/.axcode`
  when it is `project`; the request's own scope wins over `marketplace.scope`. Names are prefixed with
  the plugin name, and each skill records its source and version in frontmatter `metadata`.
- **MCP servers are always global.** A server entry is not project-local, so `mcp.servers` is merged into
  the global `axcode.json` whatever the install scope; `mcpScope` in the lock records that, so removal
  takes the markdown out of the project and the server entry out of the global config.
- **Never installed:** hooks (they run command lines on every tool call) and plugin install scripts.
  Both are listed in the preview so the omission is visible.
- **The lock** is `.marketplace.lock.json` in the config directory. It names every file path and MCP
  server an install owns; `remove` deletes exactly that list. Both scopes are read, so a project install
  is still found and removed from the global scope.

```
axcode marketplace status
axcode marketplace search review
axcode marketplace preview review-kit
axcode marketplace install review-kit
axcode marketplace update
axcode marketplace remove review-kit
```

```jsonc
{
  "marketplace": {
    "sources": ["acme/claude-plugins", "./my-plugins"],
    "scope": "global",
    "autoUpdate": false,
    "refresh": "6 hours"
  }
}
```

Settings › Extensions gains a fourth subtab, **Marketplace**, beside MCPs, Plugins and Skills: search,
per-row status, install, update and remove, one operation at a time so two writes cannot race the lock.
A scope selector beside the heading chooses **Global** or **This project** for each install (a project
page starts on the project), each installed row states where it went, and the list shows the first 200
matches with the hidden count below them.

---

## 22. LAN panel

A second, separate listener for a phone or tablet on the same network, on its own port, guarded by a PIN
rather than the server credential.

| Piece | Path |
|---|---|
| Config | `packages/schema/src/config/panel.ts` — `panel: { enabled, host, port, pin, readOnly, directory }` |
| Wire shapes | `packages/schema/src/panel.ts` — `Status`, `Session`, `Automation`, `Alert`, `State`, `Action`, `Result`, `Config`, `ConfigPatch` |
| Listener | `packages/server/src/panel/{server,settings,auth,routes,assets}.ts` |
| Boot | `packages/server/src/process.ts` — `startPanel` |
| HTTP | `packages/protocol/src/groups/panel.ts` + `packages/server/src/handlers/panel.ts` |
| CLI | `packages/cli/src/commands/handlers/panel/*` |
| Settings | `packages/app/src/settings/general/panel.tsx` - Settings › Automation › Phone panel |
| Flag | `panel` |

- **Address.** `127.0.0.1:4097` by default, separate from the API port. `0.0.0.0` or `::` reaches the
  whole network and is refused without a PIN; so is a PIN shorter than four characters. The settings card
  shows the live URL and an **Open panel** button while the listener is up.
- **Auth.** The PIN is checked in constant time and swapped for an HMAC cookie keyed with the server
  password. Rotating the PIN (`axcode panel pin`) applies to the running listener, so every device
  already unlocked is signed out. Eight failed attempts a minute stop further tries.
- **What it shows.** Sessions with running state, automations with pause/resume, heartbeat alerts with
  acknowledge, and a prompt box. `readOnly` refuses prompts and actions. Updates arrive over
  server-sent events every five seconds, so one page redraws from one state read.
- **What it may do.** A closed set: `automation.pause`, `automation.resume`, `heartbeat.run`,
  `heartbeat.ack`. No shell, no config write, no automation creation.
- **How it reaches the server.** By calling this server's own API on loopback with its Basic credential.
  Every path is fixed; no request field becomes a URL. The page is served from string constants, so
  there is no asset directory to traverse.

```
axcode panel status
axcode panel set --enabled --host 0.0.0.0 --port 4097
axcode panel set --read-only
axcode panel pin
axcode panel pin 482913
```

```jsonc
{
  "panel": {
    "enabled": true,
    "host": "0.0.0.0",
    "port": 4097,
    "pin": "482913",
    "readOnly": false
  }
}
```

A host, port or `enabled` change applies on the next server start; the PIN and `readOnly` apply at once.

---

## 23. Telegram and Discord bots

Two transports for one closed command table. They run with the server, so the tokens never leave the
process that already holds the server credential.

| Piece | Path |
|---|---|
| Config | `packages/schema/src/config/remote.ts` — `remote: { enabled, prefix, poll, bots[] }` |
| Wire shapes | `packages/schema/src/remote.ts` — `Status`, `BotStatus`, `Action`, `Result` |
| Allow list | `packages/server/src/remote/allowlist.ts` — pure `authorize()` |
| Router | `packages/server/src/remote/router.ts` — pure `parse()`, `help()`, one command table |
| Transports | `packages/server/src/remote/{telegram,discord,connector,format}.ts` |
| Runner | `packages/server/src/remote/service.ts` |
| HTTP | `packages/protocol/src/groups/remote.ts` + `packages/server/src/handlers/remote.ts` — status, `action`, and `bot` |
| CLI | `packages/cli/src/commands/handlers/remote/status.ts` |
| Settings | `packages/app/src/settings/general/remote.tsx` |
| Flag | `remote` |

- **Allow list first.** A chat or channel not in a bot's `allow` array gets no reply and never reaches
  the parser. An empty list refuses everyone — a token leaks, a list of "who may drive this" does not.
- **Closed commands.** `status`, `sessions`, `jobs`, `usage`, `logs`, `diff`, `alerts`, `prompt`,
  `wake`, `run`, `help`. No shell, no config write, no automation creation. A session id from chat is
  decoded against `Session.ID`, not trusted.
- **`!prompt <text>`** starts a session when no id is given; `!wake [sessionID]` resumes the most
  recently updated one; `!run <id>` runs one heartbeat target now.
- **Telegram** long-polls `getUpdates` and acknowledges by offset after the reply. **Discord** polls the
  allowed channels over REST, recording where each channel was on the first poll so history is never
  replayed.
- **Failure** lands in status with a backoff from one second to a minute; a message names the platform,
  the operation and a status, never the token.
- **Tokens** are never logged or returned by status; they live in config, under `remote.bots`.
- **Setting a bot from the app.** `POST /api/remote/bot` writes one platform's token and allow list
  (`{ type, token?, allow?, remove? }`), keeps the stored token when the field is left empty, and calls
  `RemoteService.restart` so the poll loops pick it up without a server restart. Loops carry the
  generation of the start that forked them and exit at their next boundary when a newer start bumps it.

```jsonc
{
  "remote": {
    "enabled": true,
    "prefix": "!",
    "poll": "5 seconds",
    "bots": [
      { "type": "telegram", "token": "…", "allow": ["123456789"] },
      { "type": "discord", "token": "…", "allow": ["987654321012345678"] }
    ]
  }
}
```

```
axcode remote status
```

Settings › Automation › **Chat bots** has the switch plus one row per platform: a token field, the allow
list, Save and Remove. The token is written straight to this machine's config through
`POST /api/remote/bot` and is never shown again, so the file never has to be opened by hand.

---

## 24. Known gaps

Things the code names but does not yet implement. These are stated so nobody re-discovers them as
bugs.

- **No LSP runtime.** Configuration exists (`packages/schema/src/config/lsp.ts`), the event schema
  exists (`packages/schema/src/lsp-event.ts`), and the settings UI exists
  (`packages/app/src/settings/workspaces/project-lsp.ts`), but nothing starts a language server.
  `tool/plugin/edit.ts`, `tool/plugin/write.ts` and `file-mutation.ts` each carry
  `// TODO: ... after LSP runtime exists`.
- **No file-edit watcher events or undo snapshots.** Same TODO block in `tool/plugin/edit.ts`.
- **No clustered session execution.** `SessionExecution` is process-local by design;
  `SessionRunCoordinator` allows concurrent sessions but not distributed ownership. The write-ahead
  claim is a recovery marker, not fencing or exactly-once.
- **Experimental routes have no aliases.** `packages/protocol/test/experimental-identifiers.test.ts`
  enforces that experimental paths and identifiers match, and they change without compatibility.
- **Code Mode is a work in progress** behind `full_codemode`, and `opencode_api` is local/dev only.
- **The managed service port is shared with the upstream install.** Both `ai.opencode.desktop` and
  `ai.axcode.desktop` default to `ServiceConfig.defaultPort()` (`127.0.0.1:13420`), so they cannot
  both run their own managed service until one side sets a port
  (`axcode service set port <port>`, written to the channel file `service-<channel>.json`).
