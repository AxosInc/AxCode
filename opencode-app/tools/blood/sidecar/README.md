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
with `contract-ok`, then an idle marker, plus `message.updated` event). A real
provider adapter plugs in at `prompt_session`/`mock_reply`.

## Known gaps

- Plain loopback HTTP only; no TLS (Blood crypto/TLS is not audited yet).
- No streaming LLM provider adapter (mock reply is synchronous, SSE route is a
  finite frame dump rather than a live subscription).
- `/api/experimental/session/import` unsupported (400); plugin RPC 404.
- Permissions/forms return empty lists; no interactive approval flow yet.

## Contract check

```powershell
& 'C:\Users\Matti\.bun\bin\bun.exe' run contract-check.mjs
```

Spawns the binary against a temp data dir and random port, waits for
`service-prod.json` + `/api/info`, runs `tools/parity/contract.mjs` and writes
`contract/capture.{json,md}`.
