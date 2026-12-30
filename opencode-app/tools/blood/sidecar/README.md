# Blood sidecar (vertical slice)

Experimental Blood implementation of the AxCode sidecar HTTP/SSE surface.
The TypeScript sidecar in `packages/opencode` remains the default; this
service is opt-in while conformance is proven.

## Build

Toolchain (pinned):

- Blood compiler 0.0.26 (release archive): `vendor/blood-compiler/extracted/bin/blood.exe`
- Standard library store: `vendor/blood-compiler/extracted/share/blood/std-store`
- LLVM/clang 22.1.6 (scoop llvm) for the link step

```powershell
$llvm = "C:\Users\Matti\scoop\apps\llvm\current\bin"
$env:BLOOD_CC = "$llvm\clang.exe"
$env:BLOOD_STD_STORE = "D:\apps\Jewish-Code\vendor\blood-compiler\extracted\share\blood\std-store"
$env:Path = "$llvm;$env:Path"
cd opencode-app\tools\blood\sidecar
& "D:\apps\Jewish-Code\vendor\blood-compiler\extracted\bin\blood.exe" `
    build axcode_sidecar.main -o dist\axcode-sidecar.exe
```

## Run

```powershell
.\run-sidecar.ps1 -Port 14500 -DataDir C:\Temp\axcode-blood -Password devpass
```

Or set `AXCODE_PORT`, `AXCODE_DATA_DIR`, `AXCODE_PASSWORD` and start
`dist\axcode-sidecar.exe` directly.

The process binds `127.0.0.1:<port>` (plain HTTP; TLS is not part of this
slice), creates `<data>/state` and `<data>/db`, and writes
`<data>/state/service-prod.json`:

```json
{ "url": "http://127.0.0.1:14500", "password": "...", "pid": 1234, "version": "1.0.18" }
```

If `AXCODE_PASSWORD` is unset a random password is generated and written to
that file. Every route except none requires HTTP Basic `opencode:<password>`.

### Environment

| Variable | Default | Meaning |
| --- | --- | --- |
| `AXCODE_PORT` | `14500` | Listen port |
| `AXCODE_DATA_DIR` | `%LOCALAPPDATA%\axcode-blood` | State, SQLite DB |
| `AXCODE_PASSWORD` | random | Basic-auth password |
| `AXCODE_PROVIDER` | `mock` | `mock` (deterministic reply) |
| `AXCODE_UPSTREAM_URL` | empty | Reserved for upstream provider adapter |

## Surface implemented

Contract capture: `contract/capture.json` / `contract/capture.md`, 28 checks.

- `/api/info` (401 without Basic, 200 with), `/api/config`, `/api/model`,
  `/api/model/default`, `/api/provider`, `/api/agent`
- Session CRUD: list, create (idempotent on same id), active, get, PATCH 204,
  DELETE 204 (removes child tree), fork with boundary, agent/model select,
  prompt, compact, `/api/experimental/session/{id}/wait` 204
- Messages: list `{data,cursor}`, get by id, context (returns post-compaction
  tail), diff, inbox, interrupt, forms, permission requests/saved/session perms
- `/api/event` SSE: first frame `server.connected` with stream id, then replayed
  events recorded in SQLite

Storage: SQLite at `<data>/db/axcode.db` via `sql.sqlite.Open`; tables
`sessions(id, data, updated)`, `messages(session_id, id, seq, data)`,
`events(id, data)`; session/message rows are canonical JSON documents.

Prompt handling runs a deterministic mock provider turn (assistant message
with `contract-ok`, then an idle marker) and emits the v2 session events Rune
consumes: `session.prompted`, `session.step.started`, `session.text.started`,
`session.text.delta`, `session.text.ended`, `session.step.ended`,
`session.execution.succeeded`. Compaction emits `session.compaction.started`
and `session.compaction.ended` with the same message id stored in SQLite, so
live replay and a later message fetch render one divider. A real provider
adapter plugs in at `prompt_session`/`mock_reply`.

## Electron conformance (step 7)

`electron-conformance.mjs` runs the packaged renderer bundle (`packages/desktop`,
unpackaged Electron) against an isolated dev profile, pre-registers the Blood
sidecar in `<root>/state/axcode/service-prod.json`, and verifies adoption,
renderer boot, a real session turn, compaction, and the 28-check contract while
Electron is connected.

```powershell
cd opencode-app\tools\blood\sidecar
$env:AXCODE_KEEP_ROOT = "1"   # optional: keep the temp root for diagnosis
& 'C:\Users\Matti\.bun\bin\bun.exe' run electron-conformance.mjs
```

Latest run: all checks true — `profileSeeded`, `electronLaunched`,
`adoptedBlood`, `rendererReady`, `composerVisible`, `uiTurnReply`,
`apiTurnReply`; 28/28 contract checks standalone and with Electron attached.
Report: `electron-contract/report.json`.

Electron boot traffic that Blood still answers with minimal or 404 payloads:
`/api/worktree`, `/api/reference`, `/api/form`, `/api/experimental/automation`
(seen as aborted/404 in the renderer network log, non-fatal). The renderer's
provider/model lists are still empty arrays from Blood; the bundled TS sidecar
remains the default until parity of those lists lands.

## Known gaps

- Plain loopback HTTP only; no TLS (Blood crypto/TLS is not audited yet).
- No streaming LLM provider adapter (mock reply is synchronous). `/api/event`
  sends `server.connected` plus replayed events and closes; converting it to a
  live `StreamApp` subscription is the next slice.
- `/api/experimental/session/import` unsupported (400); plugin RPC 404.
- Permissions/forms return empty lists; no interactive approval flow yet.
- `/api/worktree`, `/api/reference`, `/api/form`, `/api/experimental/automation`
  missing; `/api/provider` and `/api/model` return empty lists.

## Rune conformance (step 11)

Rune selects Blood when `AXCODE_SIDECAR_BACKEND=blood` (or `AXCODE_BLOOD_URL`
is set). Endpoint resolution order: `AXCODE_BLOOD_URL` + `AXCODE_BLOOD_PASSWORD`,
`AXCODE_BLOOD_SERVICE_FILE`, `AXCODE_STATE_DIR/service-prod.json`,
`AXCODE_DATA_DIR/state/service-prod.json`, then the app data service file. A
`GET /api/info` probe must succeed; otherwise Rune falls back to the existing
TS sidecar path. Under `--live`, Rune runs the sidecar manager even when
headless so the conformance harness exercises the same adoption path.

```powershell
cd opencode-app\tools\blood\sidecar
& 'C:\Users\Matti\.bun\bin\bun.exe' run rune-blood-conformance.mjs
```

The harness starts Blood and Rune with isolated `HOME`/`APPDATA`/`XDG_*`,
`RUNE_DIRS_ROOT`, and Blood `AXCODE_DATA_DIR`. Checks: Blood health, Rune turn
create (`--live --script`), streamed mock reply visible in Rune and stored in
Blood, compaction accepted and rendered once, child session create, and the
subagent page (`--session ses_child_test`) with the subagent status bar and
Main session/ESC control. Latest run: 16/16 checks true; screenshots and
`report.json` land in the temp root printed by the run.

Rune notes while attached to Blood:

- Because `/api/event` replays and closes, Rune reconnects after each batch;
  the header can flash `Reconnecting...` for a moment. The events still arrive
  and the transcript renders correctly. A live SSE subscription removes this.
- Rune's subagent pane is verified by opening a child session; Blood does not
  yet emit a live `subagent` tool part from the mock provider, so the spawn
  strip above the timeline is not driven by a mock turn.

## Contract check

```powershell
& 'C:\Users\Matti\.bun\bin\bun.exe' run contract-check.mjs
```

Spawns the binary against a temp data dir and random port, waits for
`service-prod.json` + `/api/info`, runs `tools/parity/contract.mjs` and writes
`contract/capture.{json,md}`.
