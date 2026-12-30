# Sidecar protocol contract

The AxCode sidecar is the HTTP/SSE service behind Electron and Rune. This contract was captured from the TS sidecar running under an isolated dev profile (`tools/parity/contract-capture.mjs`) and is the conformance target for the Blood sidecar.

Machine-readable capture: `tools/parity/contract/ts-sidecar/capture.json` (request fixtures, response shapes, status codes). Rendered checklist: `capture.md`.

## Transport and auth

- Base URL: loopback HTTP, e.g. `http://127.0.0.1:13422`, written to `<dev-root>/state/axcode/service-prod.json` as `{ url, password, ... }`.
- Auth: HTTP Basic `opencode:<password>` on every route except pairing/connect. Missing or wrong auth returns `401` with `{ "_tag": "UnauthorizedError", "message": "Authentication required" }`.
- Request bodies are JSON (`Content-Type: application/json`). Responses are JSON except SSE and `204` routes.
- Success envelope is `{ "data": ... }`; location-scoped reads also carry `{ "location": { "directory": "..." } }`.
- Errors use tagged JSON (`_tag`, `message`) with the matching HTTP status (`404` SessionNotFoundError, `409` ConflictError, `400` InvalidRequestError, `503` ServiceUnavailableError).

## Identity and health

| Method | Route | Request | Response |
| --- | --- | --- | --- |
| GET | `/api/info` | - | `{ version, pid, hostname, urls, paths: { tmp }, capabilities: { persistentPty } }` |
| GET | `/api/config` | - | array of `{ type: "directory"|"document", path, info }`; document `info` carries `instructions` and `providers.<id>.models.<id>.limit.context` |
| GET | `/api/model` | optional location query | `{ location, data: ModelInfo[] }` |
| GET | `/api/model/default` | optional location query | `{ location, data: ModelRef | null }` |
| GET | `/api/provider` | optional location query | `{ location, data: ProviderInfo[] }` |
| GET | `/api/provider/:providerID` | - | `{ location, data: ProviderInfo }` |
| GET | `/api/agent` | optional location query | `{ location, data: AgentInfo[] }` (`id`, `name`, `description`, `mode`, `hidden`, `permissions[]`, `request`) |
| GET | `/api/agent/:agentID` | - | `{ location, data: AgentInfo }` |

## Sessions and messages

| Method | Route | Request | Response |
| --- | --- | --- | --- |
| GET | `/api/session` | query filters/pagination | `{ data: SessionInfo[], cursor: { next, previous } }` |
| POST | `/api/session` | `{ id?, parentID?, title?, agent?, model?: { providerID, id }, location?, metadata?, permissions? }` | `{ data: SessionInfo }`; same `id` is idempotent; `parentID` creates a linked child inheriting metadata/permissions |
| GET | `/api/session/:sessionID` | - | `{ data: SessionInfo }` |
| GET | `/api/session/active` | - | `{ data: SessionInfo[] }` |
| PATCH | `/api/session/:sessionID` | partial session update (title, metadata, ...) | `204` |
| DELETE | `/api/session/:sessionID` | - | `204` |
| POST | `/api/session/:sessionID/fork` | `{ id?, messageID?, ... }` | `{ data: SessionInfo }` with `fork: { sessionID, boundary: { type: "through", messageID } }` |
| POST | `/api/session/:sessionID/agent` | `{ agent }` | updated session |
| POST | `/api/session/:sessionID/model` | model ref / variant | updated session |
| POST | `/api/session/:sessionID/prompt` | `{ id?, text, model?, agent?, delivery?, resume?, metadata? }` | `{ data: SessionInbox.User }` = `{ id, sessionID, time, type: "user"|"prompt", payload: { text }, delivery }` |
| POST | `/api/session/:sessionID/command` | `{ name, text, ... }` | `204` |
| POST | `/api/session/:sessionID/compact` | `{ id?, delivery? }` | `{ data: SessionInbox.Compaction }` (`type: "compaction"`, `delivery: "steer"`) |
| POST | `/api/experimental/session/:sessionID/wait` | - | `204` when idle |
| GET | `/api/session/:sessionID/message` | pagination query | `{ data: SessionMessage[], cursor: { next, previous } }` |
| GET | `/api/session/:sessionID/message/:messageID` | - | `{ data: SessionMessage }` |
| GET | `/api/session/:sessionID/context` | - | `{ data: SessionMessage[] }` = messages after the last compaction |
| GET | `/api/session/:sessionID/diff` | `from?`, `to?`, `context?` | diff payload |
| GET | `/api/session/:sessionID/inbox` | - | `{ data: InboxItem[] }` |
| PATCH/DELETE | `/api/session/:sessionID/inbox/:inboxID` | update/cancel queued item | `204`/updated |
| POST | `/api/session/:sessionID/interrupt` | - | `204` |
| POST | `/api/session/:sessionID/background` | `{ ... }` | background result |
| GET | `/api/experimental/session/:sessionID/export` | `sanitize?` | `{ data: PublicSessionTransfer }` = `{ info, messages, location? }` |
| POST | `/api/experimental/session/import` | `{ info, messages, location? }` | `{ data: SessionInfo }`; parents must exist before children; imported messages are settled messages only |
| GET | `/api/experimental/session/:sessionID/log` | - | session log |

`SessionInfo`: `{ id, projectID, agent, model: { providerID, id, variant }, cost, tokens: { input, output, reasoning, cache: { read, write } }, time: { created, updated, idle? }, title, parentID?, metadata?, location: { directory } }`.

Message types seen in `/message` and `/context`: `user` (`text`), `assistant` (`agent`, `model`, `content[]`, `finish`, `cost`, `tokens`, `error?`), `compaction` (`status`, `reason`, `model`, `summary`, `cost`, `tokens`), `idle` (`outcome: "failed"`, `error: { type: "provider.free-limit", status: 429, retryAfterMs, response }`).

## AxCode extensions carried over the protocol

These live in `session.metadata` and are opaque to the base protocol, but Electron and Rune both depend on them:

- `axcode.mode`: `build | plan | auto`.
- `axcode.plan`: `{ phase: idle|drafting|awaiting-approval|approved|building|done, revision, summary, steps: [{ id, title, detail, status, note? }], updatedAt }`. The `plan` tool call stores the same object under `state.metadata.plan`.
- `axcode.subagent.allow`: string[] allowlist of tool names a child session may use; enforced by the core `SessionContext.select`.
- Compaction divider is derived from `compaction` messages (`status: completed` renders `Compacted`).
- Subagents are `parentID`-linked child sessions (agents `explore`, `general`, `reviewer`); the side pane lists children of the current session from `/api/session` plus their live status.
- Context limit override is a core setting persisted in `<data>/context-limit.json` and reflected through `/api/config` model limits; the usage indicator and context panel are renderer-side projections of tokens plus that limit.

## SSE event stream

`GET /api/event` with `Accept: text/event-stream` and Basic auth returns `200` with `Content-Type: text/event-stream`. Each frame is `event: message` and `data: <JSON>` where JSON has `{ id, type, data }`. Volatile by contract: slow consumers overflow and disconnect, missed events during disconnect are not replayed.

First event on connect:

```json
{ "id": "evt_...", "type": "server.connected", "data": { "stream": "<uuid>" } }
```

Event types include the event manifest server definitions (`server.connected`, `session.*`, `message.*`, `permission.*`, `compaction.*`, `session.execution.*`, `session.inbox.*`, plugin `rpc.*`). Query parameters filter definitions. The capture lists the types seen during the smoke run.

## Permissions, forms, tools

| Method | Route | Purpose |
| --- | --- | --- |
| GET | `/api/permission/request` | pending permission requests (`{ location, data: PermissionRequest[] }`) |
| GET | `/api/permission/saved` | saved permission rules |
| PATCH/DELETE | `/api/permission/saved/:id` | update/remove saved rule |
| POST | `/api/session/:sessionID/permission` | create a request |
| GET | `/api/session/:sessionID/permission` | session requests |
| GET | `/api/session/:sessionID/permission/:requestID` | one request |
| POST | `/api/session/:sessionID/permission/:requestID/reply` | allow/deny/always |
| GET | `/api/session/:sessionID/form` | pending forms/questions |
| POST | `/api/session/:sessionID/form` | create form |
| GET | `/api/session/:sessionID/form/:formID` | get form |
| POST | `/api/session/:sessionID/form/:formID/reply` | answer form |
| DELETE | `/api/session/:sessionID/form/:formID` | cancel form |
| POST | `/api/rpc/:rpcID/:method` | plugin RPC dispatch (tool calls exposed by plugins) |
| GET | `/api/experimental/session/:sessionID/terminal` | persistent terminal list |
| POST | `/api/experimental/session/:sessionID/terminal` | create terminal |
| GET | `/api/experimental/session/:sessionID/terminal/read` | read terminal output |

Tools themselves are not a standalone route: tools are registered by core/plugins, gated by agent permissions, executed during a model turn, and observable through message parts, permission requests, RPC, and events.

## Other groups present on the TS sidecar

Enumerated from `packages/protocol/src/groups`: `agent`, `artifact`, `automation`, `blob`, `command`, `config`, `credential`, `debug`, `event`, `flag`, `form`, `fs`, `generate`, `heartbeat`, `integration`, `job`, `location`, `machine`, `marketplace`, `mcp`, `media`, `message`, `migration`, `model`, `panel`, `permission`, `persistent-pty`, `plugin`, `project`, `provider`, `pty`, `push`, `reference`, `remote`, `rpc`, `server`, `session`, `shell`, `skill`, `space`, `usage`, `vcs`, `voice`, `warp`, `websearch`, `worktree`. Blood parity starts with the vertical slice above; the rest can be proxied to the TS sidecar or implemented incrementally.

## Contract smoke run (TS sidecar, isolated dev profile)

`bun run tools/parity/contract-capture.mjs` launched unpackaged Electron on a temp dev-profile root, captured 28 checks, 0 failed against `packages/desktop` + TS sidecar 1.0.18.

Notable capture details:

- `/api/model` and `/api/provider` returned empty arrays in the fresh profile until providers load; `/api/model/default` returned `data: null`, so the contract test falls back to `opencode/big-pickle` for session creation.
- A live prompt in the fresh profile hit the free usage limit (429 `provider.free-limit`) and settled as an `idle` message with `outcome: failed`; the turn still proves prompt admission, execution, message projection and event flow without a paid key.
- `session/compact` queues a `{ type: "compaction", delivery: "steer" }` inbox item; it does not block for model output.
- `/api/session` create returns `200`, PATCH metadata returns `204`, DELETE returns `204`.

## Conformance use

`tools/parity/contract.mjs` exports `runContract(service, { outDir })`, `readSse`, `createContractClient`, `shape`, `captureContract`, `readFixtures`. Point `service` at any sidecar `{ url, password }` (TS or Blood) to produce the same capture and compare shapes/status codes.
