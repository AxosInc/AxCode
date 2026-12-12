# OpenClaw — Internal Machinery: packages/, apps/, crates/, ui/, tools/, scripts/

Source: `D:/apps/Jewish-Code/features/openclaw-main` (v2026.12.10). Read-only survey; no builds run.

Scope: the workspaces declared in `pnpm-workspace.yaml` — `. , ui, packages/*, extensions/*, examples/*, tools/solid-lint` — restricted to the six directories assigned to this area. `extensions/*` (~300 channel/model plugins) and the root `src/` runtime are out of scope except where a package only makes sense with a reference to them.

Legend for the **Vis.** column: **U** = user-visible (ships to an end user / documented surface), **I** = internal (build-time, private workspace package, or host plumbing).

---

## 1. Workspace packages (`packages/`)

26 packages. Only three carry real semver (`packages/ai`, `packages/gateway-client`, `packages/gateway-protocol`, all `2026.12.10`) and are fit to publish; the other 23 are `"version": "0.0.0-private", "private": true` and exist to split the monolith.

| Package (`packages/<dir>`) | Purpose (one line) | Entry point | Vis. |
|---|---|---|---|
| `@openclaw/acp-core` | Agent Client Protocol contracts: session identity/lineage, interaction mode, error text, structured auth redaction. | `packages/acp-core/src/index.ts`, `src/session.ts`, `src/session-lineage-meta.ts` | I |
| `@openclaw/agent-core` | The agent loop itself: streaming turn driver, tool execution, steering/queueing, compaction, transcript model. | `packages/agent-core/src/index.ts:1` → `agent.ts`, `agent-loop.ts` | I |
| `@openclaw/ai` | Model provider adapters + streaming runtime (anthropic, openai completions/responses, azure, chatgpt-responses, google, vertex, mistral, cloudflare). | `packages/ai/src/index.ts:1` → `api-registry.ts:56`, `providers/register-builtins.ts:73` | U (published) |
| `@openclaw/gateway-client` | Reference WebSocket client for the Gateway protocol: handshake, device auth, reconnect policy, session projection/subscriptions. | `packages/gateway-client/src/index.ts`, `client.ts`, `protocol-client.ts` | U (published) |
| `@openclaw/gateway-protocol` | Typed TypeBox schemas + runtime validators for every Gateway frame and method, error codes, limits. | `packages/gateway-protocol/src/index.ts`, `schema.ts:1`, `version.ts:2` | U (published) |
| `@openclaw/llm-core` | Provider-agnostic LLM types, event streams, usage/cost math, model data, validation. | `packages/llm-core/src/index.ts:1` → `types.ts`, `usage-cost.ts`, `model-data.ts` | I |
| `@openclaw/markdown-core` | Markdown/element IR: fences, tables, spans, reasoning-tag parsing, render-aware chunking (streaming UI + channel formatting). | `packages/markdown-core/src/index.ts:1` | I |
| `@openclaw/media-core` | Attachment classification, MIME detection, base64, inline image data URLs, inbound path policy, bounded byte-stream reads. | `packages/media-core/src/index.ts:1` → `attachment-classify.ts`, `base64.ts`, `mime.ts` | I |
| `@openclaw/media-generation-core` | Catalog + model-ref normalization for image/video/music generation capabilities. | `packages/media-generation-core/src/index.ts:1` → `catalog.ts`, `model-ref.ts` | I |
| `@openclaw/media-understanding-common` | Shared provider plumbing for image/video understanding (active model, provider supports, OpenAI-compatible video). | `packages/media-understanding-common/src/types.ts`, `active-model.ts`, `video.ts` | I |
| `@openclaw/memory-host-sdk` | Host-side memory engine: embedding providers/vectors, chunking, SQLite schema, batch (OpenAI/Azure) embedding jobs, recall metadata. | `packages/memory-host-sdk/src/host/*` (see §6) | I |
| `@openclaw/mermaid-renderer` | Bundled Mermaid/ELK ("pele") renderer + native/frame wrappers for diagram rendering in UI and messages. | `packages/mermaid-renderer/src/renderer.ts`, `native.ts`, `frame.js` | I |
| `@openclaw/model-catalog-core` | Canonical model keys/refs, provider-id normalization, pricing + reasoning/inference capability normalization, remote catalog bundle. | `packages/model-catalog-core/src/index.ts:1` → `model-catalog-pricing.ts`, `canonical-model-key.ts` | I |
| `@openclaw/net-policy` | SSRF/URL hygiene: IP classification, IPv4 parsing, userinfo stripping, sensitive-URL redaction, protocol allowlist. | `packages/net-policy/src/index.ts:1` → `ip.ts`, `redact-sensitive-url.ts`, `url-protocol.ts` | I |
| `@openclaw/normalization-core` | "Coerce anything" kit: JSON/string/number/boolean coercion, stable stringify, graphemes, UTF-16 slice, JSON-schema validator, uuid, result type. | `packages/normalization-core/src/index.ts:1` | I |
| `@openclaw/openclaw-id-protocol` | Remote-access identity protocol (v1-draft): owner certs, invites, SAS enrollment, signed statements, authority, iroh tunnel framing. | `packages/openclaw-id-protocol/src/index.ts`, `authority/index.ts`, `tunnel/framing.ts` | I |
| `@openclaw/plugin-package-contract` | Plugin catalog metadata contract: categories, catalog ordering/routing, recommended prompts. | `packages/plugin-package-contract/src/index.ts` | I |
| `@openclaw/plugin-sdk` | Public plugin host surface: channel/provider entry points, config mutation, secrets, SSRF, delivery queue, cron store, TTS, web-search contract. | `packages/plugin-sdk/src/core.ts`, `plugin-entry.ts`, `provider-entry.ts` | U (plugin authors) |
| `@openclaw/retry` | One retry/backoff primitive (used by providers, HTTP, tool calls). | `packages/retry/src/index.ts` | I |
| `@openclaw/sdk` | Client-facing app SDK on the gateway client: typed chat projection, event hub, run replay, terminal outcome, transports. | `packages/sdk/src/index.ts` → `client.ts`, `event-hub.ts`, `run-event-replay.ts` | U |
| `@openclaw/session-url-contract` | Session deep-link grammar: parse/build, focus params, public share links, session-key normalization. | `packages/session-url-contract/src/index.ts`, `grammar.ts`, `public-share.ts` | I |
| `@openclaw/terminal-core` | ANSI/OSC helpers for CLI output: strip, palette, tables, progress lines, links, prompts, safe text. | `packages/terminal-core/src/index.ts:1` → `ansi.ts`, `table.ts`, `theme.ts` | I |
| `@openclaw/tool-call-repair` | Repairs malformed model tool calls: grammar, payload promotion, stream normalizer, protection fast path. | `packages/tool-call-repair/src/index.ts`, `stream-normalizer.ts`, `grammar.ts` | I |
| `@openclaw/workboard-contract` | Shared contract for the sessions board (columns/rows shape used by UI + gateway). | `packages/workboard-contract/src/sessions-board.ts` | I |
| `@openclaw/worker-runtime` | Worker-thread pool: task admission, capacity, memory budget, retirement, retained operations, native sections. | `packages/worker-runtime/src/index.ts` → `worker-task-pool-core.ts`, `worker-task-host.ts` | I |

### Overlap with AxCode
AxCode's `opencode-app/packages/core` covers in one package what `agent-core`, `llm-core`, `markdown-core` and `normalization-core` do here; OpenClaw splits the same responsibilities across six private packages. `packages/gateway-client` + `packages/sdk` have no direct AxCode counterpart — AxCode's `packages/server` speaks HTTP/SSE to the renderer instead of a versioned WebSocket protocol with a published reference client.

---

## 2. `apps/` — shipped client applications

| App | What it is | Launch / build | Shares |
|---|---|---|---|
| `apps/android` | Native Android gateway client. Gradle/Kotlin, modules `app`, `wear`, `wear-shared`, `benchmark`, `release-validation`; `GATEWAY_AUTH_POLICY.md` documents auth. | `gradlew`, `fastlane` | gateway protocol (Kotlin implementation; no Swift package shared) |
| `apps/ios` | Native iOS/watchOS client + widgets. XcodeGen (`project.yml`), targets `Sources`, `WatchApp`, `ShareExtension`, `ActivityWidget`. | `project.yml` → xcodebuild, `fastlane` | `apps/shared/OpenClawKit`, `OpenClawWatchRTC` |
| `apps/macos` | macOS SwiftUI app built as a Swift package. | `Package.swift`; packaging via `Packaging/`, `scripts/` | `apps/shared/OpenClawKit`, `apps/macos-mlx-tts` |
| `apps/macos-mlx-tts` | Separate Swift package exposing MLX local TTS to the macOS app. | `Package.swift` | `apps/shared/OpenClawMLXTTSProtocol` |
| `apps/linux` | Linux desktop client: Tauri (`src-tauri`) + local `ui/`, `omarchy` theme integration. | `src-tauri` cargo build, `scripts/` | Rust gateway client, same protocol |
| `apps/shared` | Cross-app Swift libraries: `OpenClawKit` (protocol/model), `OpenClawWatchRTC`, `OpenClawMLXTTSProtocol`, `mermaid`. | consumed as local packages | — |
| `apps/swabble` | Standalone Swift product (own `Package.swift`, `CHANGELOG.md`, `LICENSE`, `docs/`, `Sources/`, `Tests/`). | `Package.swift` | `OpenClawKit` |
| `apps/.i18n` | Generated i18n extraction for the native apps: `native/`, `native-source.json`. | consumed by `scripts/docs-i18n` | — |

Every native app speaks the same protocol package (`PROTOCOL_VERSION = 4`, `packages/gateway-protocol/src/version.ts:2`) over WebSocket; none embeds the Node runtime.

**AxCode overlap:** AxCode ships `packages/desktop` + `packages/app` (Electron/web renderer). OpenClaw ships four native apps plus a browser control UI (`ui/`) — broader client surface, same "one protocol, many clients" idea.

---

## 3. Session / agent runtime (`packages/agent-core`)

### 3.1 Turn driver
`runAgentLoop` / `runAgentLoopContinue` are the public entries (`packages/agent-core/src/agent-loop.ts:86`, `:125`); both take an optional `AbortSignal` (`:91`, `:129`) and an `AgentEventSink`. The private `runLoop` (`:147`) drives: persist/emit events → drain steering → stream assistant → execute tool batch → repeat, with `stopIfAborted()` (`:166`) checked at every await boundary.

Events emitted: `message_start` / `message_end` / `turn_end` and tool events (`agent-loop.ts:187-189`; types in `packages/agent-core/src/types.ts`).

### 3.2 Conversation storage
The conversation is an in-memory `AgentContext.messages` array plus a `newMessages` out-array; the loop never writes to disk. Persistence is a caller-owned event sink — the gateway (`src/sessions`, root `src/`) subscribes and writes SQLite. Session identity helpers `buildSessionContext` and `uuidv7` are exported from `packages/agent-core/src/index.ts:14`. Transcript shape: `harness/session/transcript-model.ts`; tool/result pairing: `harness/session/tool-result-pairing.ts` and `tool-pairing-facts.ts`.

### 3.3 Streaming
- `agent-stream-response.ts` (25 KB) assembles streamed deltas into an `AssistantMessage`, including reasoning deltas (`src/reasoning.ts`), refusals, and degenerate output (`assistant-repetition-guard.ts`).
- Streamed steering (`packages/agent-core/src/stream-steering.ts:5`) hooks `StreamOptions.onActiveResponse` and calls `control.steer(userMessages)` mid-response (`:69`), reserving messages before the network await so a local cancellation cannot claim a message was withdrawn after it crossed the wire (`:57-59`).
- Responses-API continuation supported and tested: `agent-loop.responses-continuation.test.ts`.

### 3.4 Tool loop
`executeToolCalls` (`agent-loop.ts:469`) → `executeToolCallGroups` (`:553`) → `agent-loop-tool-execution.ts` (14 KB). Sequential vs parallel batches, per-batch `toolPlan`, admission, and a `ToolBatchContext` (`:536`) carrying `signal`. Helpers: `agent-loop-repeat-batch.ts`, `tool-batch-completion.ts`, `tool-call-outcome.ts`, `tool-execution-context.ts`, `dispatch-call.ts` (dispatcher tools that fan out to others).

### 3.5 Cancellation
Three levels, all in-package:
1. **Run abort** — `AbortSignal` → `stopIfAborted` writes a canonical aborted assistant message so post-processing still has a terminal record (`agent-loop.ts:173-195`).
2. **Turn handoff** — `isTurnHandoffAbort` (`turn-interruption.ts:34`) separates an intentional yield from a user abort; handoffs skip the `<turn_aborted>` "tools may have partially executed" guidance (`turn-interruption.ts:24-29`).
3. **Tool interruption** — `ToolInterruptions` (`tool-interruption.ts:56`) registers only *admitted* call lifetimes, exposes `interruptible`/`blocked` status, raises `ToolInterruptedByUser` with `"Interrupted by a new message."` (`:14`, `:16`). Interruption never reaches a later call or the run (`:24`).

`createFailureMessage` (`turn-interruption.ts:5`) is the canonical zero-usage aborted/error assistant message.

### 3.6 Queueing and steering
`PendingMessageQueue` (`packages/agent-core/src/pending-message-queue.ts:4`):
- modes `"all" | "single"` via `QueueMode`; `peek()` returns one message or all (`:52`).
- `admit()` returns a commit function that fires `onChange` + subscribers and aggregates listener errors (`:30-47`).
- Drained messages stay owned by the queue in `inFlight` until `message_end` commits them, so a failed run restores them ahead of later input (`:9-11`).
- `reserve()` pins a batch to one provider continuation; `drain()` stops at the first already-submitted message so later input cannot rewrite an accepted continuation (`:86-92`).
- `drainContext()` separates operator/system-update context from user input — context never starts a turn (`:99-102`).

Checkpoints: before the request (`agent-loop.ts:262`), during tool execution (`:565-569`, `:610-619`), after the batch (`:697-707`), and once more before `agent_end` so an accepted steer cannot be stranded (`:447-458`).

### 3.7 Loop / output guards
- `tool-repeat-guard.ts`: arguments-only comparison (name + canonical args, never outcome); note at the 3rd identical call, block at the 20th, `tool_repeat_limit` ends the turn; polling tools declare `repeatable`; committed user input resets the streak.
- `assistant-repetition-guard.ts` + `repetition-guard.ts`: degenerate-output detection.
- `turn-taint.ts`: marks an aborted turn for post-processing.
- `operator-messages.ts`: OpenClaw system-update messages are ordered and kept out of the user-input path.

### 3.8 Compaction
`packages/agent-core/src/harness/compaction/`: `compaction.ts` (`prepareCompaction`, `findCutPoint`, `findTurnStartIndex`, `calculateContextTokens`, `IMAGE_BLOCK_TOKENS`), `branch-summarization.ts`, `summarization-prompts.ts`, `summary-checkpoint-prompt.ts`, `compaction-image-tokens.ts`, `file-operations.ts`. Exported from `packages/agent-core/src/index.ts:24-52`.

**AxCode overlap:** AxCode's engine has a tool loop and compaction in `packages/core`; it does not expose mid-stream steering (`control.steer`), the three-level cancellation split, or the arguments-only repeat guard. Those three are OpenClaw's distinctive runtime behaviours.

---

## 4. Model / provider layer

### 4.1 Packages
- `@openclaw/llm-core` — types plus `EventStream` / `AssistantMessageEventStream` (`packages/llm-core/src/utils/event-stream.ts`), `usage-cost.ts`, `model-data.ts`, `utils/provider-refusal.ts`, `utils/request-headers.ts`, `validation.ts`.
- `@openclaw/ai` — transport adapters. `createApiRegistry()` (`packages/ai/src/api-registry.ts:56`) maps `api → { stream, streamSimple }`, keeping a `sourceId` per registration so a plugin can unregister all of its providers at once (`:72-86`).
- `@openclaw/model-catalog-core` — canonical keys/refs, pricing, capability decisions (`model-catalog-pricing.ts`, `model-inference-capabilities.ts`, `decision-route-capabilities.ts`, `decision-answer-capabilities.ts`).

### 4.2 Built-in provider adapters
Registered lazily: each module is imported on first use while the caller still receives a stream synchronously (`packages/ai/src/providers/register-builtins.ts:25-65`). Source id `"core:built-in"` (`:21`).

| API id | Adapter module | Notes |
|---|---|---|
| `anthropic-messages` | `providers/anthropic.ts` | thinking replay, tool projection, server fallback, cache retention, refusal mapping |
| `openai-completions` | `providers/openai-completions.ts` | tool-call assembly, prompt-cache key clamp, reasoning effort |
| `mistral-conversations` | `providers/mistral.ts` | |
| `openai-responses` | `providers/openai-responses.ts` | tool-call tracker, terminal usage, stream compat |
| `azure-openai-responses` | `providers/azure-openai-responses.ts` | `azure-deployment-map.ts` maps deployments |
| `openai-chatgpt-responses` | `providers/openai-chatgpt-responses.ts` | ChatGPT/Codex backend incl. WebSocket authority + state |
| `google-generative-ai` | `providers/google.ts` | Gemini cleaning, tool-parameter sanitising |
| `google-interactions` | `providers/google-interactions.ts` | |
| `google-vertex` | `providers/google-vertex.ts` | |
| cloudflare helpers | `providers/cloudflare.ts` | |
| github-copilot helpers | `providers/github-copilot-headers.ts`, `github-copilot-request-facts.ts` | |

Provider *accounts* beyond these (~300 integrations: openrouter, groq, deepseek, ollama, xai, bedrock, …) live in `extensions/<name>/` and plug in through `@openclaw/plugin-sdk` (`provider-entry.ts`, `provider-auth.ts`, `provider-usage.ts`) — out of scope here.

### 4.3 Model selection, aliases, fallbacks
- Aliases/refs resolve in `packages/model-catalog-core/src/model-catalog-refs.ts` and `configured-model-refs.ts`; canonical key in `canonical-model-key.ts`.
- Provider/model id normalisation: `provider-model-id-normalization.ts`, `provider-model-id-normalize.ts`.
- Fallback: gateway-level failover reasons are protocol types (`packages/gateway-protocol/src/failover-reasons.ts`, `schema/failover-reason.ts`); Anthropic-side server fallback in `packages/ai/src/providers/anthropic-server-fallback.ts`. Route capability decisions in `decision-route-capabilities.ts`.

### 4.4 Cost / tokens / rate limits
- Cost: `packages/llm-core/src/usage-cost.ts` — `normalizeModelCostConfig`, `normalizeResolvedPricing`; per-token `input`/`output`/`cacheRead`/`cacheWrite` plus **tiered pricing** by token range (`normalizeTieredPricing`, sorted, `Infinity` open end). Catalog prices: `packages/model-catalog-core/src/model-catalog-pricing.ts`.
- Token counting: usage objects carry `input/output/cacheRead/cacheWrite/totalTokens/cost` (`packages/agent-core/src/turn-interruption.ts:15-25` shows the zero shape); context estimation via `estimateTokens` / `estimateContextTokens` / `calculateContextTokens` in `harness/compaction/compaction.ts`, including a fixed per-image constant (`IMAGE_BLOCK_TOKENS`).
- Rate limits: `packages/ai/src/internal/retry-after.ts` parses `Retry-After`; `packages/retry/src/index.ts` is the shared backoff; per-provider usage hooks in `packages/plugin-sdk/src/provider-usage.ts`.

**AxCode overlap:** AxCode has provider adapters and a model catalog in `packages/core` but no tiered token pricing and no published provider-usage plugin contract.

---

## 5. Gateway: protocol, transport, auth, multi-client sync

### 5.1 Protocol package
`@openclaw/gateway-protocol` — TypeBox schemas under `src/schema/` (~230 modules), grouped validators in `src/validators/`, pure validators at the root (`*-validators.ts`).

Versions (`packages/gateway-protocol/src/version.ts`):

| Constant | Value |
|---|---|
| `PROTOCOL_VERSION` | 4 |
| `MIN_CLIENT_PROTOCOL_VERSION` | 4 |
| `MIN_NODE_PROTOCOL_VERSION` | 3 |
| `MIN_PROBE_PROTOCOL_VERSION` | 3 |

Frames (`src/schema/frames.ts`): `ConnectParamsSchema` (`:31`) carrying client id/mode/platform/version/buildId/timeZone, `caps`, `commands`, `permissions`, `scopes`, `role`, `pathEnv`, a `modelCatalog` read scope, `device` (id + publicKey + signature + nonce) and `auth` (`token` / `bootstrapToken` / `deviceToken`). Also `TickEventSchema`, `ShutdownEventSchema` (with `restartExpectedMs`, `updateRunId`), `SnapshotSchema`, `StateVersionSchema`.

Hardening primitives: `frame-guards.ts`, `payload-limits.ts`, `protocol-validator.ts`, `validator-registry.ts`, `closed-object.ts` (every object closed — unknown keys rejected), `missing-scope-error.ts`, `client-info.ts`.

Error surface: `gateway-error-codes.ts`, `error-details.ts`, `gateway-error-details.ts`, plus typed details for connect, device-pair, capability-consent, clawhub-trust, agent-runtime-restriction, session-workspace-recovery, install-policy-warning.

Domain schemas worth naming: `sessions-*` (create/list/patch/delete/search/title/goal/sharing/placement/processes/files/reactions/provider-review/suggestions/viewer-presence), `agents-*`, `plugins-*` (catalog install, inspection, approvals, credentials, compatibility, skills), `worker-*` (admission, inference, exec approval, gateway tool, transcript budget, turn admit), `terminal.ts`, `canvas.ts`, `board.ts`, `cron.ts`, `audit*.ts`, `diagnostics*.ts`, `secrets.ts`, `themes.ts`, `ui-*.ts`, `presence*.ts`, `worktrees.ts`, `backup.ts`, `migrations.ts`, `fs.ts`, `push.ts`.

Method names observed in schemas (sample, not exhaustive): `chat.send`, `sessions.create`, `sessions.send`, `agent.run`, `agent.run.started`, `agent.run.finished`, `config.set`, `cron.trigger`, `system.run`, `runtime.exec`, `tool.action`, `worker.inference.start/cancel/event/terminal`, `worker.gatewayTool.invoke/update/cancel`, `worker.turn.admit`, `worker.tool.admit`.

### 5.2 Client package
`@openclaw/gateway-client`:
- `protocol-client.ts` — request/response with `pending-request.ts`, handshake queue (`protocol-client.handshake-queue.test.ts`), request errors (`request-error.ts`).
- Auth: `device-auth.ts`, `client-device-auth.ts`, `browser-device-auth.ts`, `connect-auth.ts`, `cloudflare-access.ts`, `scope-upgrade.ts` (re-negotiation), `client.approved-grant.test.ts`.
- Resilience: `reconnect-policy.ts`, `readiness.ts`, `event-loop-ready.ts`, `client-upgrade-error.ts`, `run-recovery-text.ts`.
- **Multi-client sync**: `session-subscriptions.ts` + `session-projection*.ts` (order, message identity, message content, final identity, run events, run retention). Each client keeps one ordered projection per session fed by pushed deltas rather than re-fetching.
- `node-protocol.ts`, `model-catalog-connect.ts`, `chat-stream-message.ts`, `chat-stream-projection.ts`, `gateway-origin-scope.ts`.

### 5.3 App SDK
`@openclaw/sdk` — `client.ts`, `event-hub.ts` (fan-out of gateway events to app listeners), `run-event-replay.ts` (resume a run after reconnect), `run-terminal.ts`, `chat-projection.ts`, `normalize.ts`, `transport.ts` (WebSocket transport).

**AxCode overlap:** AxCode's `packages/server` is the HTTP/SSE engine; there is no published versioned protocol package, no separate reference client, and no device-signature handshake. `event-hub` + `run-event-replay` have no AxCode equivalent.

---

## 6. SQLite

Two layers.

**Launcher/runtime admission (repo root, shipped in `package.json.files`):**
- `node-sqlite.mjs` — `detectCurrentSqliteCapabilities()` probes `node:sqlite` `DatabaseSync` once per process into a `Symbol.for("openclaw.sqliteCapabilities")` cache (`:8`, `:30-34`); `nodeRuntimeFailure()` (`:37`) converts a probe into the user-facing failure text (Node too old, TEXT truncation at embedded NUL — nodejs/node#61954, WAL-reset-unsafe SQLite).
- `node-sqlite-capabilities.mjs` — `probeSqlite` (text/blob/json round-trip incl. NUL) and `isSqliteWalResetSafeVersion` (SQLite 3.51.3+ / 3.50.7+ / 3.44.6+).
- `node-version.mjs` — `isSupportedOpenClawNodeVersion`, `SUPPORTED_NODE_VERSION_RANGE`.

**Schema:**
- Engine choice declared in `package.json` → `openclaw.databaseEngines: ["sqlite","postgres"]`, `schemaVersions: { state: 42, agent: 48 }`, Postgres families `state, agent, workboard, logbook, team-reports`.
- Memory engine schema in `packages/memory-host-sdk/src/host/`: `memory-schema.ts`, `memory-schema-base.ts`, `memory-schema-catalog.ts`, `memory-schema-recall.ts`, `memory-schema-provenance.ts`, `memory-search-schema.ts`, `memory-schema-fts.ts` (+ `-reconcile`), `memory-schema-storage-migration.ts`, `memory-schema-admission.ts`, plus `memory-path-postgres.ts` for the Postgres variant.
- Session/agent state tables are written by root `src/state` and `src/storage` (outside this area); protocol types for storage: `packages/gateway-protocol/src/schema/storage.ts`, `sessions-storage.ts`.

**AxCode overlap:** AxCode's engine state is SQLite in its own `packages/core` storage layer. OpenClaw's differences: dual engine (SQLite **or** Postgres per family) and a boot-time capability gate that refuses to start on a known-bad `node:sqlite`.

---

## 7. Rust crates (`crates/`)

| Crate | Why it is native | Key files |
|---|---|---|
| `openclaw-gateway-client` | Non-Node gateway client for desktop embedding — lets the Linux/macOS clients talk to the gateway without a JS runtime. `build.rs` does protocol codegen. | `crates/openclaw-gateway-client/src/`, `build.rs`, `Cargo.toml` |
| `openclaw-iroh-node` | QUIC/iroh transport for the node host, exposed to Node as N-API (`index.js`, `index.d.ts`, `package.json` at crate root). | `crates/openclaw-iroh-node/src/`, `build.rs` |
| `openclaw-iroh-ffi` | Same transport over UniFFI for Swift/Kotlin; ships `Package.swift`, `uniffi.toml`, `android/`, `generated/`, `swift-tests/`. | `crates/openclaw-iroh-ffi/src/`, `android/` |
| `openclaw-node-host` | The node-host sidecar binary (process hosting on remote nodes); wire format in `SIDECAR_PROTOCOL.md`. | `crates/openclaw-node-host/src/`, `SIDECAR_PROTOCOL.md` |

Why native: iroh gives hole-punched QUIC peer transport with no JS equivalent; the client crate exists so native apps embed a client without Node; the node host is a sidecar process. AxCode has no Rust crates — an OpenClaw capability AxCode lacks entirely.

---

## 8. `ui/` — the Control UI

`ui/package.json` → `"name": "openclaw-control-ui"`, a **SolidJS 2.0** app (solid-js, @solidjs/signals, @solidjs/web), built with Vite, tested through `scripts/ui.js`. It depends on the gateway client + protocol and on eight other workspace packages, so it is the reference consumer of the internal libraries.

Structure (`ui/src/`): `api/`, `app/`, `assets/`, `components/`, `features/`, `i18n/`, `lib/`, `pages/`, `plugins/`, `styles/`, `types/`, `e2e/`, `solid-smoke/`, `test-helpers/`. Root files own routing (`app-routes.ts`, `app-route-paths.ts`, `app-route-types.tsx`, `app-navigation.ts`, `app-navigation-groups`), session path building (`app-session-path-builder.ts`, `app-session-route-paths.ts`), build info (`build-info.ts`, `build-info-normalizers.ts`), local storage (`local-storage.ts`), dev gateway (`dev-gateway.ts`).

Notable third-party surface: CodeMirror 6 (editor), `ghostty-web` + `@novnc/novnc` (terminal / remote screen), `markdown-it` + `@openclaw/markdown-core` (rendering), `katex` (math), `highlight.js`, `@zag-js/menu` (accessible menus), `@tanstack/virtual-core` (virtual lists), `@panzoom/panzoom`, `qrcode` (pairing), `dompurify`, `mediabunny` (media), `@modelcontextprotocol/*` (MCP app rendering), `@1password/save-button`.

Theming is protocol-defined, not local: `packages/gateway-protocol/src/theme.ts`, `theme-ids.ts`, `theme-builtins.ts`, `theme-builtin-branding.ts`, `schema/themes.ts`, `schema/ui-appearance-preferences.ts`, `schema/ui-appearance-typefaces.ts`, `schema/ui-navigation-preferences.ts`.

**AxCode overlap:** AxCode's renderer is Preact/Electron (`packages/desktop`, `packages/app`). OpenClaw's control UI is a browser Solid app served by the gateway with server-defined themes — different runtime, same role.

---

## 9. `tools/` and `scripts/`

`tools/` contains exactly one workspace package:
- `tools/solid-lint` — custom lint rules for the Solid UI (declared in `pnpm-workspace.yaml`). Internal, build-time only.

`scripts/` (all developer/ops, nothing shipped as a library):

| Dir | Purpose |
|---|---|
| `cloudflare` | Workers/bindings deploys |
| `control-ui-parity`, `control-ui-retention` | Verify built UI matches source / prune stale build assets |
| `dev` | Local dev orchestration |
| `diagnostics` | Diagnostic collectors behind the CLI doctor path |
| `docker`, `podman`, `k8s`, `systemd` | Container/orchestrator packaging |
| `docs-i18n` | Docs translation pipeline (feeds `apps/.i18n`) |
| `e2e`, `qa`, `tests`, `fixtures` | Test harnesses and fixtures |
| `github` | CI helpers (release, PR automation) |
| `lib`, `pr-lib`, `pre-commit` | Shared script libraries, PR tooling, hook installers |
| `mantis` | Issue/bug triage helper |
| `perf` | Benchmarks |
| `secrets` | Secret scanning / rotation helpers |

Repo-root single-file scripts that ship to users (listed in `package.json.files`): `node-sqlite.mjs`, `node-sqlite-capabilities.mjs`, `node-version.mjs`, `node-runtime-env.mjs`, `node-runtime-update.mjs`, `node-runtime-recovery.mjs`, `node-host-launcher.mjs`, `node-compile-cache.mjs`, `gateway-prewarm.mjs`, `gateway-run-argv.mjs`, `gateway-shutdown-budget.mjs`, `cli-invocation.mjs`, `cli-parent-lifetime.mjs`, `cli-root-options.mjs`, `release-launcher-forward.mjs`, `standalone-runtime-profile.mjs`, `worker-heap-flag.mjs`, `runtime-process-bootstrap.generated.mjs`, `runtime-process-scripts.generated.mjs`, `openclaw.mjs` (the `bin` entry).

---

## 10. Developer / ops tooling that ships to users

- **Runtime admission & recovery:** `node-runtime-env.mjs`, `node-runtime-recovery.mjs`, `node-runtime-update.mjs`, `node-version.mjs`, `node-sqlite.mjs` — refuse to start on an unsupported Node/SQLite and print exact remediation.
- **Update path:** `node-runtime-update.mjs` plus `package.json.openclaw.updateAdmissionProtocol` and `updatePreflightProtocol` (both `1`); protocol types `schema/update-runs.ts`, `update-run-vocabulary.ts`.
- **Shutdown budgeting / prewarm:** `gateway-shutdown-budget.mjs`, `gateway-prewarm.mjs`, `worker-heap-flag.mjs`.
- **Diagnostics:** protocol `schema/diagnostics.ts`, `diagnostics-schemas.ts`, `diagnostics-cpu-profile.ts`, `doctor-memory.ts`; collectors in `scripts/diagnostics`. OTel/Prometheus exporters are extensions (`extensions/diagnostics-otel`, `extensions/diagnostics-prometheus`) — outside this area.
- **Logs:** `schema/logs-chat.ts`; runtime logging in root `src/logging`, `src/logger.ts`.
- **Capacity/vitals:** `schema/runtime-vitals.ts`, `worker-capacity.ts`, `worker-transcript-budget.ts`; `packages/worker-runtime` enforces memory budgets and retirement (`worker-task-pool-memory.ts`, `worker-task-pool-retirement.ts`).
- **App updates:** `appcast.xml`, `appcast-arm64.xml`, `appcast-x86_64.xml` at repo root — Sparkle feeds for the macOS app.

**AxCode overlap:** AxCode has its own doctor/diagnostic surface in `packages/cli`; it has no runtime admission gate, no appcast feed, and no shutdown-budget/prewarm machinery.
---

## 11. Tool implementations (what the agent can actually call)

Important boundary: **none of the tool implementations live in `packages/`.** The packages supply
contracts and host primitives; the tools themselves are registered in the root runtime.

### 11.1 Where the tools live
`src/agents/tools/` (~190 non-test modules) is the agent toolbox. Grouped by capability:

| Capability | Implementations | Paths |
|---|---|---|
| Sessions / subagents (the dominant group) | create, list, search, history, send, spawn, spawn-visible, patch, snooze, yield, status, control, handoff | `src/agents/tools/sessions-create-tool.ts`, `sessions-list-tool.ts`, `sessions-search-tool.ts`, `sessions-history-tool.ts`, `sessions-send-tool.ts`, `sessions-spawn-tool.ts`, `sessions-yield-tool.ts`, `sessions-tool.ts`, `session-status-tool.ts` |
| Messaging | `message` tool (targets, threading, idempotency, scheduled send, turn authority) | `src/agents/tools/message-tool-execution.ts`, `message-tool-schema.ts`, `message-tool-idempotency.ts` |
| Web / HTTP | `web_search`, `web_fetch` (guarded fetch, thin-content retry, citation redirect) | `src/agents/tools/web-search.ts`, `web-fetch.ts`, `web-guarded-fetch.ts`, `web-tools.ts` |
| Shell / terminal | `terminal` tool over PTY | `src/agents/tools/terminal-tool.ts` + `src/process/terminal-pty.ts`, `terminal-pty-node.ts`, `terminal-pty-bun.ts` |
| Process management | exec runner, bounded queues, cgroups, kill-tree, orphan reaping | `src/process/exec.ts`, `exec-runner.ts`, `command-queue.ts`, `kill-tree.ts`, `linux-exec-cgroup.ts`, `windows-command-line.ts` |
| Computer / screen | computer-use tool, screen snapshot | `src/agents/tools/computer-tool.ts`, `screen-tool.ts`, `src/agents/tools/computer-tool-node.ts` |
| Browser | browser lifecycle + CDP; browser tools registered through `extensions/browser` | `src/browser-lifecycle-cleanup.ts`; `extensions/browser` (out of area) |
| Media generation | image, video, music | `src/agents/tools/image-generate-tool.ts`, `video-generate-tool.actions.ts`, `music-generate-tool.ts`, `media-generate-background.ts` |
| Documents | `pdf` tool, document extraction | `src/agents/tools/pdf-tool.ts`, `pdf-native-providers.ts`; `extensions/document-extract` |
| Automation | `cron` tool (create/manage/self-list), `automations` | `src/agents/tools/cron-tool.ts`, `cron-tool-write.ts`, `cron-tool-gateway.ts` |
| Gateway / nodes | `gateway` tool, `nodes` tool, portal tool, transcripts | `src/agents/tools/gateway-tool.ts`, `nodes-tool.ts`, `portal-tool.ts`, `transcripts-tool.ts` |
| User interaction | ask-user, decision, questions, progress card, task suggestions | `src/agents/tools/ask-user-tool.ts`, `decision-tool.ts`, `progress-card-tool.ts`, `task-suggestion-tools.ts` |
| Agents / skills / plugins | agents list + wait, skill library, plugins reload, system agent, delegate | `src/agents/tools/agents-list-tool.ts`, `agents-wait-tool.ts`, `skill-library-tool.ts`, `plugins-tool.ts`, `system-agent-tool.ts`, `openclaw-delegate-tool.ts` |
| Secrets / identity / TTS / theme / presence | `secrets-tool.ts`, `github-publish-tool.ts`, `github-identity-status-tool.ts`, `tts-tool.ts`, `theme-tool.ts`, `presence-tool.ts` | same dir |

File read/write/edit and git are **not** first-class OpenClaw tools: they reach the agent through
delegated coding backends (`extensions/codex`, `extensions/opencode`, `extensions/acpx`,
`src/agents/cli-runner`) and through the node host (`crates/openclaw-node-host`,
`src/node-host`). SQLite access is likewise host-side (`node-sqlite.mjs` +
`packages/memory-host-sdk`), not an agent tool.

### 11.2 Primitives the packages do provide
`@openclaw/plugin-sdk` is the package-level tool substrate: `file-access-runtime.ts`,
`ssrf-runtime.ts`, `fetch-runtime.ts` (guarded outbound HTTP),
`exec-approvals-runtime.ts`, `node-selection-runtime.ts`, `concurrency-runtime.ts`,
`async-lock-runtime.ts`, `delivery-queue-runtime.ts`, `cron-store-runtime.ts`,
`websocket-runtime.ts`, `tunnel`/`transport-ready-runtime.ts`.
`@openclaw/net-policy` does the SSRF classification those use;
`@openclaw/tool-call-repair` repairs malformed calls before dispatch;
`packages/agent-core/src/dispatch-call.ts` handles dispatcher tools (one tool that fans out to others).

**AxCode overlap:** AxCode ships file/shell/git/patch tools inside its engine. OpenClaw replaces
those with a **delegation** model — coding agents (codex/opencode/acp) are invoked as backends —
plus a much wider set of session/messaging/media tools AxCode does not have.

---

## 12. Control UI component surface (detail for §8)

`ui/src/components/` is the reusable library. Sub-libraries: `solid/` (Solid primitives/wrappers),
`board/` (sessions board), `browser/`, `terminal/`, `desktop/`, `openclaw-id/` (pairing/identity).
Top-level files are flat, feature-prefixed components with co-located tests:
`agent-avatar-face.tsx`, `agent-avatar-hat.ts`, `agent-create-dialog.tsx`,
`agent-emoji-picker.tsx`, `agent-row-chip.tsx`, `agent-scope-control.tsx`,
`agent-select.tsx`, `app-sidebar-*.tsx` (agent menu, automations, catalog menu, customize,
display agent, dropdown, archive exit, child expansion, session rows).

There are ~20 `*.browser.test.ts(x)` files beside the components — the UI is tested in a real
browser, not jsdom. `ui/src/features/` is small (`github-connections`); the rest of the UI is
pages + components, so `components/` carries the reusable weight.

`apps/linux/ui/` is separate and much smaller — a plain HTML/JS shell (`index.html`, `main.js`,
`gateways.html`, `quickchat.html`, `styles.css`, `theme.css`, `mascot.svg`,
`native-control-auth.js`, `gateway-switch.js`), i.e. the Tauri webview loads hand-written pages,
not the Solid control UI.

---

## 13. Gaps in this report (things I did not finish reading)

- `extensions/*` (~300 dirs) — out of area, referenced only where a package depends on it.
- Root `src/` beyond `agents/tools` and `process` — the gateway server, sessions store, CLI, and
  channel runtime live there and are another report's subject.
- `apps/android`, `apps/ios`, `apps/macos` internals — only their build shape and shared
  packages were inspected, not their screen inventories.
- `packages/plugin-sdk` was inventoried by file name (57 modules) rather than read end to end.