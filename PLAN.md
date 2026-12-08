# AxCode — Autonomy Layer Build Plan

Five features, built in dependency order, on top of subsystems the repo already has. Nothing here
creates a second engine: automations already schedule, sessions already wake, hooks already
intercept tool calls, the server already authenticates, and the on-disk loaders already read
`.axcode/` and `~/.config/axcode/`.

**Dependency direction stays:** `schema` → `protocol` → `core` → `server`. `client` sees only
`schema` + `protocol`. Bots live in `packages/cli` and speak HTTP; they never import `core`.

---

## Build order and gates

| # | Feature | Gate before moving on |
|---|---|---|
| 1 | Heartbeat & proactive triggers | `bun test` in `schema`/`core`/`server`; fake-clock suppression test |
| 2 | Guardrails + goal verification | hook-through-real-`tool.execute.before` test; policy layer order test |
| 3 | Marketplace (Claude Code catalogs → AxCode) | adapt/install round-trip against a fixture marketplace dir |
| 4 | LAN panel (configurable host/port, PIN) | wrong-PIN + rate-limit + `0.0.0.0`-without-PIN fails closed |
| 5 | Telegram + Discord bots | allowlist table test, router test against fake transport, token-never-logged |
| 6 | Auto JB per model | instruction-source test (model key, removed cases, render shape), continue-fallback test |

Each feature ships with `ARCHITECTURE.md`, `CURRENT_CAPABILITIES.md` and `docs/repo-map.md`
updated in the same pass, then `packages/client` regenerated if any protocol surface moved.

---

## 1 — Heartbeat & proactive triggers

Automations **are** the scheduler. What is missing is the declarative heartbeat document, local
state checks, a bounded alert surface, and quiet-when-nothing-happened behaviour.

### Files

| Action | Path |
|---|---|
| create | `packages/schema/src/config/heartbeat.ts` — `heartbeat: { enabled, every, maxRunsPerDay, targets[] }` |
| create | `packages/schema/src/heartbeat.ts` — wire shapes (`Alert`, `Check`, `Target`, `Status`) |
| create | `packages/core/src/heartbeat/sql.ts` — `heartbeat_alert` table |
| create | `packages/core/src/heartbeat/check.ts` — local checks: `file-changed`, `git-status`, `log-tail`, `command-exit` |
| create | `packages/core/src/heartbeat/alert.ts` — ring of 200 alerts, dedupe window, `heartbeat.alert` bus event |
| create | `packages/core/src/heartbeat/seed.ts` — config + `HEARTBEAT.md` → idempotent automations named `heartbeat:<id>` |
| create | `packages/core/src/heartbeat.ts` — `Service` (`status`, `list`, `run`, `ack`, `seed`) |
| create | `packages/core/src/plugin/heartbeat.ts` — seeds on activation, subscribes to automation outcomes |
| create | `packages/core/src/tool/plugin/heartbeat.ts` — `heartbeat` tool: `status`, `list`, `run`, `ack` |
| create | `packages/protocol/src/groups/heartbeat.ts` — `GET /api/heartbeat`, `POST /api/heartbeat/run`, `POST /api/heartbeat/ack` |
| create | `packages/server/src/handlers/heartbeat.ts` |
| create | `packages/app/src/settings/heartbeat/` — targets, next run, last alert, ack button |
| modify | `packages/schema/src/config.ts`, `packages/schema/src/config/flag.ts` (`heartbeat`) |
| modify | `packages/core/src/plugin/internal.ts` (register plugin + tool) |
| modify | `packages/protocol/src/api.ts`, `packages/server/src/api.ts`, `packages/server/src/handlers.ts` |
| modify | `packages/cli/src/commands/commands.ts` — `axcode heartbeat status|list|run|ack` |
| regenerate | `packages/client` |

### Config

```jsonc
{
  "heartbeat": {
    "enabled": true,
    "every": "15 minutes",
    "maxRunsPerDay": 96,
    "targets": [
      {
        "id": "repo",
        "directory": ".",
        "prompt": "Check the repo for anything that needs my attention.",
        "checks": [{ "type": "git-status" }, { "type": "log-tail", "path": "logs/app.log" }],
        "quiet": [{ "from": "22:00", "to": "08:00" }]
      }
    ]
  }
}
```

Flag: `heartbeat` (defaults on). `OPENCODE_FLAGS=-heartbeat` turns it off.

### No-op suppression

A check returning `attention: false` writes `skipped` on the automation row and stops: no prompt, no
alert, no wake. Only `fired` + `attention: true` publishes an alert. Alerts dedupe by
`(target, digest)` for a window so a broken log does not flood the ring.

---

## 2 — Guardrails, goal verification, subagent roles

| Action | Path |
|---|---|
| create | `packages/schema/src/config/guardrail.ts` — `guardrail.secrets`, `guardrail.destructive` |
| create | `packages/core/src/plugin/guardrail.ts` — `tool.execute.before`; secrets deny/ask, destructive ask |
| create | `packages/core/src/plugin/guardrail/rules.ts` — pure matcher table (path globs, command patterns) |
| create | `packages/core/src/plugin/goal/verify.ts` — verification planner (`build`/`lint`/`test`/`custom` inside a goal) |
| modify | `packages/core/src/plugin/goal.ts` — run `accept[]` before a goal reports done |
| modify | `packages/core/src/permission/policy.ts` — `secrets` layer between `defaults` and `session` |
| modify | `packages/core/src/plugin/agent.ts` — `explore` / `reviewer` / `worker` role permission sets |
| modify | `packages/core/src/tool/plugin/subagent.ts` — refuse a role that may not spawn |
| modify | `packages/core/src/plugin/internal.ts`, `packages/schema/src/config.ts`, `flag.ts` (`guardrails`) |
| update | `ARCHITECTURE.md`, `CURRENT_CAPABILITIES.md` |

---

## 3 — Marketplace

| Action | Path |
|---|---|
| create | `packages/schema/src/config/marketplace.ts` — `marketplace: { sources[], autoUpdate, allowScripts }` |
| create | `packages/schema/src/marketplace.ts` — `Catalog`, `Item`, `ItemKind`, `InstallPlan` |
| create | `packages/core/src/marketplace/catalog.ts` — fetch `marketplace.json` (repo, git, local dir), cached |
| create | `packages/core/src/marketplace/scan.ts` — walk a plugin dir for `SKILL.md`, `commands/*.md`, `agents/*.md`, hooks, `.mcp.json` |
| create | `packages/core/src/marketplace/adapt.ts` — Claude → AxCode mapping + attribution header |
| create | `packages/core/src/marketplace/install.ts` — write to `.axcode/` or `~/.config/axcode/`, `marketplace.lock.json` |
| create | `packages/core/src/marketplace.ts` — `list`, `search`, `preview`, `install`, `update`, `remove`, `installed` |
| create | `packages/protocol/src/groups/marketplace.ts`, `packages/server/src/handlers/marketplace.ts` |
| create | `packages/cli/src/commands/marketplace.ts` |
| create | `packages/app/src/settings/providers/marketplace.tsx` + `marketplace-machine.ts` — 4th Extensions subtab |
| modify | `extensions.tsx`, `settings/search-index.ts`, `i18n` tables, `config.ts`, `flag.ts` (`marketplace`) |
| regenerate | `packages/client` |

Install only writes files the manifest owns; remove deletes only those; no script execution unless
`allowScripts`.

---

## 4 — LAN panel — done

| Action | Path |
|---|---|
| create | `packages/schema/src/config/panel.ts` — `panel: { enabled, host, port, pin, readOnly, directory }` (`allowLan` dropped: the wildcard-bind check is the permission) |
| create | `packages/server/src/panel/server.ts` — own listener, refuses `0.0.0.0` without a PIN, live PIN so a rotation applies at once |
| create | `packages/server/src/panel/auth.ts` — PIN → HMAC HttpOnly cookie, one shared limiter, constant-time compare |
| create | `packages/server/src/panel/routes.ts` — `GET /`, `/assets/*`, `/login`, `/logout`, `/panel/state`, `/panel/stream` (SSE), `POST /panel/prompt`, `POST /panel/action` |
| create | `packages/server/src/panel/assets.ts` — page, CSS and script as string constants; no build step, no path traversal |
| create | `packages/protocol/src/groups/panel.ts` — `GET/PATCH /api/panel`, `POST /api/panel/pin/rotate` (factory group, location middleware) |
| modify | `packages/server/src/process.ts` (`startPanel`, settings read under the base location's layer), `Config.Patch.panel`, CLI `panel status\|set\|pin`, Settings › General card |
| regenerate | `packages/client` |


---

## 5 — Telegram + Discord bots — done

| Action | Path |
|---|---|
| create | `packages/schema/src/config/remote.ts` — `remote: { enabled, prefix, poll, bots[] }` with per-bot allow lists |
| create | `packages/schema/src/remote.ts` — `Status`, `BotStatus`, `Action`, `Result` |
| create | `packages/server/src/remote/connector.ts` — interface, backoff, a `fetch` that keeps the token out of errors |
| create | `packages/server/src/remote/telegram.ts`, `discord.ts` — `getUpdates` long poll; REST channel poll |
| create | `packages/server/src/remote/router.ts` — closed command table and parser |
| create | `packages/server/src/remote/allowlist.ts` — pure `authorize()`, empty list means nobody |
| create | `packages/server/src/remote/service.ts` — config, status, poll loops |
| create | `packages/protocol/src/groups/remote.ts`, `packages/server/src/handlers/remote.ts` |
| modify | `packages/server/src/process.ts` (`startRemote`, shared `homeServices`), CLI `remote status`, Settings › General card |
| regenerate | `packages/client` |

Transports live in the server rather than the CLI: config, the server credential and the lifecycle are all
there, and the CLI has no `Config` service. Allowlist is checked before command parsing. Token lives in
config and never reaches a log line or the status route. Actions are a closed enum: `status`, `sessions`,
`jobs`, `usage`, `logs`, `diff`, `prompt`, `wake`, `run`, `alerts`. No shell, no automation creation.

---

## 6 — Auto JB per model — done

| Action | Path |
|---|---|
| create | `packages/schema/src/config/auto-jb.ts` — `auto_jb: { enabled, entries: [{ model, file }] }` |
| create | `packages/core/src/session/auto-jb.ts` — instruction source keyed `providerID/modelID`, re-read per step |
| modify | `packages/schema/src/config.ts` (`Info`, `Patch`), `packages/core/src/config.ts` (`applyPatch`), `packages/core/src/config/normalize.ts` (pass-through) |
| modify | `packages/core/src/session/context.ts` — `load` combines the source with the selection's instructions |
| create | `packages/app/src/settings/autojb/auto-jb.tsx` + `route.ts` / `shell.tsx` / `pages.ts` server tab |
| modify | `packages/app/src/shell/infinite-bar.tsx` — Auto JB becomes a switch, presets stay reachable |
| create | `packages/desktop/src/main/infinite/continue-session.ts` — `continue` fallback when `resumeSession` declines |
| regenerate | `packages/client` |

The file is attached where the model is finally known (`SessionContext.load`), so it rides the ordinary
instruction pipeline instead of a second injection point. A model without an entry, an unreadable file and
the switch being off all answer `removed`, which takes back what was already sent.


---

## Documentation rule

Every feature lands with:

- `ARCHITECTURE.md` — new flag rows in §12, tool/agent changes in §15, hook note in §18, CLI verbs in
  §19, extension points in §20, plus a section for the feature.
- `CURRENT_CAPABILITIES.md` — subsections under tools, plugins/hooks, flags, CLI, UI and HTTP API.
- `docs/repo-map.md` — any new `packages/*/src/<dir>`.
