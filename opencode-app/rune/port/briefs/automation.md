# automation — the three server-wide surfaces

Status: ported, run pending the second pass. Endpoints settled against the running service:
@GET /api/heartbeat@ answers @{location, data:{enabled,targets,alerts,unacked}}@ and the page reads
@data@; @GET /api/remote@ answers @{enabled,running,prefix,poll,bots}@; @GET /api/panel@ answers
@{enabled,running,host,port,pinSet,readOnly,directory,error}@. Panel writes are a @PATCH /api/panel@,
bot writes a @POST /api/remote/bot@, and the heartbeat and remote switches go through
@PATCH /api/experimental/config@ (@heartbeat.enabled@, @remote.enabled@).

## Reference

`packages/app/src/settings/automation/automation.tsx` (39 lines) is a header and three sections, each of
which owns its own status call and its own writes:

- `settings/general/heartbeat.tsx` (74) — `server.heartbeat.status`, and `experimental.config.update({ heartbeat: { enabled } })`.
  Rows: enabled switch, target count (`settings.heartbeat.targets.count`, plural), and an unacked row shown
  only when `unacked > 0`.
- `settings/general/remote.tsx` (183) — `server.remote.status`, `server.remote.setBot` and
  `experimental.config.update({ remote: { enabled } })`. Rows: enabled switch with a Refresh chip, then one
  row per platform (telegram, discord) holding the bot's token field, its allow list, Save, and Remove; an
  empty-state row when no bot is configured. A save toasts `settings.remote.saved`.
- `settings/general/panel.tsx` (117) — `server.panel.status`, `server.panel.update({ enabled, readOnly })`,
  `server.panel.rotatePin`. Rows: enabled, read-only, address (`host:port` plus an Open chip), PIN state with
  Rotate (the new PIN is shown once and never returned again), and an error row when `status.error` is set.

Copied to `port/oracle/automation/`.

## Shape in Rune

- `Page::Automation`, id `automation`, label `settings.tab.automation`, in the server group of the rail
  next to Server and Coupling.
- One `State` holding three server statuses and their loaded/failed flags, each filled by a
  `SettingsRequest` job the way the WARP bench is: `LoadHeartbeat`, `ToggleHeartbeat`, `LoadRemote`,
  `SaveRemoteBot`, `RemoveRemoteBot`, `ToggleRemote`, `LoadPanel`, `TogglePanel`, `RotatePanelPin`.
- The page reads and writes through those jobs only. No local mirror of a server value: the status the job
  returns is the status the page draws, so a rejected write shows the old value and a failure row.
- Search rows for the three sections and their switches.

## Verification

Run against a local `--server` on 4097: the three sections load, the heartbeat switch round-trips, the panel
address draws, and a rotate shows a PIN once.
