# 08 — Ours, current surface (AxCode / opencode-app)

Inventory of what the shipped product already does, read from the tree. Read-only pass: every row names the file it came from. Written for a downstream feature-gap analysis against two other products.

- Tree: D:\apps\Jewish-Code\opencode-app
- Product name in code: `axcode` (CLI name falls back to `axcode` when `OPENCODE_CLI_NAME` is unset; internal package prefix is `@axcode/`).
- Engine packages: `packages/cli`, `packages/server`, `packages/core`, `packages/protocol`, `packages/schema`, `packages/tui`.
- Renderer: `packages/desktop` (Electron main), `packages/app` (Solid web UI), `packages/session-ui`, `packages/ui`, `packages/gui-plugins`.
- Rust rewrite: `rune/` — separate product shell, tracked against this one by `rune/docs/parity.md`.

Method: read `packages/cli/src/commands/commands.ts` for the CLI registry, `packages/app/src` for the renderer surface, `packages/schema/src/config.ts` plus the `config/*` modules for settings keys, and the `rune/docs/parity.md` ledger plus `rune/{features,crates,apps}` listings for the Rust side. Anything I could not find in this tree is listed under **Not there** rather than guessed.

---

## 1. CLI command registry

Registry: `packages/cli/src/commands/commands.ts` (one `Spec.make` tree, executed by `packages/cli/src/commands/handlers/`). Root with no subcommand starts the TUI (`handlers/default.ts` imports `run` from `@axcode/tui`).

### Global flags

| Flag | Meaning | Source |
| --- | --- | --- |
| `--print-logs` | Print logs to stderr (server logs need `--standalone`) | `commands.ts` |
| `--standalone` | Run with a private server instead of the background service | `commands.ts` |
| `--server <url>` | Connect to a server URL instead of the background service | `commands.ts` |
| `--auto` | Auto-approve permissions that are not explicitly denied | `commands.ts` (PermissionParams) |
| `--yolo`, `--dangerously-skip-permissions` | Hidden aliases for `--auto` | `commands.ts` |
| `[directory]` | Root positional: directory to start in | `commands.ts` |
| `-c, --continue` | Continue the last session | `commands.ts` |
| `-s, --session <id>` | Continue that session, or create it | `commands.ts` |
| `--prompt <text>` | Prompt to use | `commands.ts` |

### Commands

| Command | Flags / args | One line | Source |
| --- | --- | --- | --- |
| `upgrade` (`update`) | `[target]`, `-m/--method <method>` | Upgrade to latest or a named version through a chosen install method | `handlers/upgrade.ts` |
| `uninstall` | `--dry-run`, `-f/--force` | Remove the app, keeping session data, config, state | `handlers/uninstall.ts` |
| `acp` | `--login` | Start an Agent Client Protocol server (or run auth login) | `handlers/acp.ts`, `src/acp/` |
| `api` | `[operation \| method path]`, `-d/--data`, `-H/--header`, `--param k=v` | Call the running server by OpenAPI operation id or method+path | `handlers/api.ts` |
| `debug agents` | — | List all agents | `handlers/debug/agents.ts` |
| `debug config` | — | List configuration sources | `handlers/debug/config.ts` |
| `debug heap-dump` | `--directory` | Write a heap snapshot of the running server | `handlers/debug/heap-dump.ts` |
| `debug paths` | `[db\|home\|data\|config\|cache\|state\|tmp\|bin\|log\|repos]` | Print global paths | `handlers/debug/paths.ts` |
| `auth list` | `--format default\|json` | List integrations and credentials | `handlers/auth/list.ts` |
| `auth login` | `[target]`, `--method`, `--answer k=v` (repeat) | Connect an integration | `handlers/auth/login.ts` |
| `auth logout` | `[target] [credential]` | Log out of a saved account | `handlers/auth/logout.ts` |
| `auth export` | `[target]` | Print stored credentials including secrets as JSON | `handlers/auth/export.ts` |
| `auth import` | `[file]` (stdin when omitted) | Import credentials produced by `auth export` | `handlers/auth/import.ts` |
| `auth switch` | `[target] [credential]` | Switch the active account for an integration | `handlers/auth/switch.ts` |
| `login` | same as `auth login` | Hidden alias | `commands.ts` |
| `mcp list` | — | List configured MCP servers and status | `handlers/mcp/list.ts` |
| `mcp add` | `<name> [-- command args...]`, `--url`, `--header k=v`, `--env k=v`, `--global` | Add a local or remote MCP server to config | `handlers/mcp/add.ts` |
| `mcp auth` | `[name]` | OAuth against a remote MCP server | `handlers/mcp/auth.ts` |
| `mcp logout` | `<name>` | Drop stored MCP OAuth credentials | `handlers/mcp/logout.ts` |
| `plugin list` | `--builtin` | List plugins | `handlers/plugin/list.ts` |
| `plugin add` | `<package>` | Install an npm/Git plugin and add it to global config | `handlers/plugin/add.ts` |
| `plugin check` | `[target]` | Check package plugins for updates | `handlers/plugin/check.ts` |
| `plugin update` | `[target]` | Update package plugins | `handlers/plugin/update.ts` |
| `plugin remove` | `<package>` | Remove a plugin from global config | `handlers/plugin/remove.ts` |
| `models` | — | List every available model | `handlers/models.ts` |
| `stats` | `--days N`, `--year Y`, `--all`, `--project id\|"."`, `--models`, `--tools`, `--cost`, `--full`, `--limit N`, `--json` | Shareable usage statistics (time, models, tool reliability, cost) | `handlers/stats.ts` |
| `heartbeat status` | `--json` | Every heartbeat target, next run, latest alert | `handlers/heartbeat/status.ts` |
| `heartbeat list` | `--all`, `--json` | Alerts in the ring, newest first | `handlers/heartbeat/list.ts` |
| `heartbeat run` | `<id>`, `--json` | Run one target's checks now | `handlers/heartbeat/run.ts` |
| `heartbeat ack` | `<id>` | Acknowledge one alert | `handlers/heartbeat/ack.ts` |
| `marketplace list` | `--json` | Every entry the configured catalogs offer | `handlers/marketplace/list.ts` |
| `marketplace search` | `[query...]`, `--json` | Search catalogs by name/description/category/tag | `handlers/marketplace/search.ts` |
| `marketplace preview` | `<name>`, `--source`, `--json` | Show what an install would write | `handlers/marketplace/preview.ts` |
| `marketplace install` | `<name>`, `--source`, `--force` | Install an entry into the config directory | `handlers/marketplace/install.ts` |
| `marketplace update` | `[name]` | Reinstall entries whose catalog version changed | `handlers/marketplace/update.ts` |
| `marketplace remove` | `<name>` | Remove an installed entry and its files | `handlers/marketplace/remove.ts` |
| `marketplace status` | `--json` | Sources, install scope, install lock | `handlers/marketplace/status.ts` |
| `panel status` | `--json` | Where the LAN panel listens, whether running, why not | `handlers/panel/status.ts` |
| `panel set` | `--enabled/--no-enabled`, `--host`, `--port`, `--read-only`, `--directory` | Write panel settings into global config | `handlers/panel/set.ts` |
| `panel pin` | `[value]` | Rotate the panel PIN, or set it from the argument | `handlers/panel/pin.ts` |
| `remote status` | `--json` | Telegram and Discord bot status, poll loops, allow list | `handlers/remote/status.ts` |
| `mini` | `-c`, `-s`, `--fork`, `--replay/--no-replay`, `--replay-limit N`, `-m/--model`, `--agent`, `--prompt`, hidden `--demo` | Minimal interactive interface | `handlers/mini.ts`, `src/mini-host.ts` |
| `run` | `[message...]`, `-c`, `-s`, `--fork`, `-w/--worktree [name]`, `-m/--model provider/model#variant`, `--agent`, `--format default\|json`, `-f/--file` (repeat), `--title`, `--archived`, `--thinking`, `--auto/--yolo/--dangerously-skip-permissions` | Non-interactive run of one message | `handlers/run.ts`, `src/run/` |
| `session list` | `-n/--max-count N`, `--format table\|json` | Top-level sessions in the project, newest first | `handlers/session/list.ts` |
| `session delete` | `<sessionID>` | Delete a session and its children | `handlers/session/delete.ts` |
| `session export` | `[session]`, `--sanitize` | Export a session as JSON | `handlers/session/export.ts` |
| `session import` | `<file-or-url>`, `--directory` | Import session JSON | `handlers/session/import.ts` |
| `service start` | — | Start the background server | `handlers/service/start.ts` |
| `service restart` | — | Restart it | `handlers/service/restart.ts` |
| `service status` | — | Show its status | `handlers/service/status.ts` |
| `service stop` | — | Stop it | `handlers/service/stop.ts` |
| `service get` | `[key] [name]` | Read service config or an env value | `handlers/service/get.ts` |
| `service set` | `<key> <value> [env-value]` | Write service config or an env value | `handlers/service/set.ts` |
| `service unset` | `<key> [name]` | Remove service config / env | `handlers/service/unset.ts` |
| `reload` | — | Reload configuration | `handlers/reload.ts` |
| `machine add` | `<name>`, `--url`, `--replace` | Add a remote machine, print a one-time join string | `handlers/machine/add.ts` |
| `machine list` | — | List machines | `handlers/machine/list.ts` |
| `machine remove` | `<name>` | Remove a machine | `handlers/machine/remove.ts` |
| `machine update` | `[name]`, `--all`, `--to <version>`, `--force`, `--wait` | Update a machine's worker | `handlers/machine/update.ts` |
| `pair` | `--url`, `--remote`, `-y/--yes` | Print one-time links to connect a browser or app (optionally through the tunnel) | `handlers/pair.ts` |
| `serve` | `--hostname`, `--port`, `--cors` (repeat), `--service`, `--stdio` | Start the v2 API and web server | `handlers/serve.ts` |

Notes: every server-backed command accepts `--standalone` / `--server` via `globalFlags: ServerFlags`. `plugin inventory` also exists as a handler (`handlers/plugin/inventory.ts`) without a registry entry of its own. `mcp resolve` likewise exists as `handlers/mcp/resolve.ts`.

---

## 2. Renderer surface inventory (packages/app)

### Routes

Route table: `packages/app/src/shell/routes/routes.tsx`.

| Route | What it is | Source |
| --- | --- | --- |
| `/` | Home: recent sessions and projects | `home/route.tsx` |
| `/new-session` | Draft/composer landing with project, workspace and location pickers, wordmark, pin board | `new-session/route.tsx`, `screen.tsx` |
| `/server/:serverKey/session/:id` | Live session (timeline, composer, panels) | `session/route.tsx`, `session/screen.tsx` |
| `/settings` | Settings shell (tabs + subpages, search) | `settings/shell.tsx` |
| `/automations` | Automation list/editor (cron-style jobs) | `automations/route.tsx`, `view.tsx` |
| `/components` | Component lab, dev/beta builds only | `lab/lab.tsx` |
| (no route) | Connect-server screen: shown as the layout fallback when no server is configured or the only server rejects credentials | `servers/connect/screen.tsx`, `runtime/server/registry`, `session/server-unavailable-panel.tsx` |

### Shell

| Surface | One line | Source |
| --- | --- | --- |
| Shell frame | Sidebar/titlebar/tab strip/panel layout, mobile drawer, peek, resizing | `shell/shell.tsx`, `shell/layout/`, `shell/tabs/`, `shell/mobile-drawer.tsx` |
| Navigation sidebar | Grouped navigation list with projects/sessions, customisable menus, tabs | `shell/navigation/` (`list.tsx`, `sidebar.tsx`, `tabs.tsx`, `customize-menu.tsx`) |
| Titlebar | Home toggle, automations entry, session search, tab controls, inbox | `shell/titlebar/titlebar.tsx`, `tab-strip.tsx`, `inbox.tsx` |
| Command palette | One search over commands, files, sessions and settings; previews on highlight | `shell/commands/palette.ts`, `dialog.tsx`, `search.ts`, `session-search.tsx` |
| Keybind engine | Chord parsing, keymap layers, per-command override, suspend leases | `shell/commands/keymap.ts`, `command.tsx` |
| Desktop menu model | Native menu structure (app/file/edit/view/go/window/help) | `shell/commands/desktop-menu.ts`, `desktop.tsx` |
| Session tab strip | Open session tabs, unseen ordering, close/reopen | `shell/titlebar/tab-strip.tsx`, `shell/state/` |
| Deep links | `axcode://`-style handling for session/prompt links | `shell/deep-links/` |
| Error surface | Machine + description for routed errors | `shell/errors/error.tsx`, `machine.ts` |
| Notifications | Toasts, coordinator, sound, focus lock, custom sounds | `shell/notifications/` |
| Connection dialog | Server connection details/switch | `shell/connection-dialog.tsx` |
| Provider dialog | Quick provider sign-in from anywhere | `shell/provider-dialog.tsx` |
| Settings dialog | In-place settings window (desktop) | `shell/settings-dialog.tsx` |
| Infinite bar | WARP/IP-rotation status strip (fork-only feature) | `shell/infinite-bar.tsx`, `infinite-doctor.ts` |
| Background animation | Animated app background renderer | `shell/background-animation.ts`, `background-renderer.ts` |

### Home and projects

| Surface | One line | Source |
| --- | --- | --- |
| Home route | Landing with projects region and sessions region | `home/route.tsx` |
| Projects region | Project cards/rows, add, import, reveal, menu, browse | `home/projects/` (`region.tsx`, `browse.tsx`, `import-machine.ts`, `menu.tsx`) |
| Sessions region | Recent/all sessions, archive, delete, search, alt-hold peek | `home/sessions/` (`region.tsx`, `archive.ts`, `search.ts`, `alt-hold.ts`, `delete-dialog.lab.tsx`) |

### Composer

| Surface | One line | Source |
| --- | --- | --- |
| Composer | Rich contenteditable prompt editor with model chip, presets, attachments, dictation, queue | `composer/composer.tsx`, `editor/editor.tsx`, `model.ts` |
| Slash commands in composer | Client-side `/name` parsing for built-in and custom triggers, plus server command list in the suggestion menu | `composer/client-slash-command.ts`, `commands.tsx` |
| Suggestions menu | `/` commands and `@` mentions with fuzzy machine | `composer/suggestions/machine.ts`, `editor/mention-search-machine.ts` |
| Attachments | File/media attach, upload machine, dropzone, destinations | `composer/attachments/` |
| Comments/quotes | Select text and attach as a comment/quote to the prompt | `composer/comments.tsx`, `quote-comment.tsx`, `quote-position.ts` |
| Presets | Named prompt presets (direct, terse, code-first) | `composer/presets.ts`, `presets-dialog.tsx` |
| Prompt history | Up/down recall store | `composer/history/store.ts` |
| Queue panel | Queued/steered messages while a turn runs | `session/composer/queue-panel.tsx`, `queue-machine.ts` |
| Activity chips | Running tools/subagents shown above the composer | `session/composer/activity-chips.tsx` |
| Subagent bar | Subagent rows with Continue | `session/composer/subagent-bar.tsx` |
| Docks | Permission, question, elicitation, websearch docks above the composer | `session/requests/session-permission-dock.tsx`, `session-question-dock.tsx`, `session-elicitation-dock.tsx`, `session-websearch-dock.tsx` |
| Free/Go limit panels | Usage-limit trays and upsell | `session/composer/free-limit-panel.tsx`, `go-limit-tray.tsx`, `usage-exceeded-dialogs.tsx` |
| Dictation | Voice dictation into the composer | `composer/dictation.tsx` |

### Session screen

| Surface | One line | Source |
| --- | --- | --- |
| Session screen | Timeline + composer + side panels, width/sizing machine | `session/screen.tsx`, `session-layout.ts`, `sizing-machine.ts` |
| Timeline | Virtualised message list, grouping, sticky headers, revert view, background tasks | `session/timeline/` (`message-timeline.tsx`, `virtualizer.tsx`, `search-controller.ts`) |
| Session header | Identity header, model/agent controls, review toggle, usage | `session/header/`, `session/session-identity-header.tsx` |
| Session commands | New, undo, redo, compact, background, continue agents, fork, export, copy ID, archive/unarchive, rename, generate title, delete, jump to message, mcp toggle, auto-accept, review, bottom toggle, file tabs | `session/commands/use-session-commands.tsx`, `session/timeline/message-timeline.tsx` |
| Fork dialog | Fork at a message into a new session | `session/commands/fork-dialog.tsx` |
| Export dialog | Export a session (optionally sanitised) | `session/commands/export-session.tsx` |
| Rename / title | Rename session, regenerate title | `session/commands/rename-session.ts`, `regenerate-title.tsx` |
| Session reference menu | Insert a link to another session | `session/session-reference-menu.tsx` |
| Revert/undo | Revert to a previous message, restore | `session/revert.ts`, `revert-machine.ts` |
| Handoff | Move a session to another machine/workspace | `session/handoff.ts` |
| Session search | In-session search with jump-to-message | `session/search.ts`, `commands/jump-to-message.tsx` |
| Usage panel | Token/cost breakdown dialog | `usage/dialog.tsx`, `machine.ts`, `limits.ts`, `go-meter.tsx` |

### Settings

Root tabs from `packages/app/src/settings/pages.ts`: general, appearance, background, ambience, pets, notifications, shortcuts, projects, workspaces, providers, models, extensions, automation, auto-jb, warp, servers, experimental, about.

| Page | One line | Source |
| --- | --- | --- |
| General | Preferences shell, behaviour, interface mode, sound preview, panel/remote/heartbeat sections | `settings/general/general.tsx`, `behavior.ts`, `interface-mode.tsx`, `panel.tsx`, `remote.tsx`, `heartbeat.tsx` |
| Appearance | Theme, fonts (UI/code/terminal), light modes | `settings/appearance/appearance.tsx`, `theme-picker.tsx`, `shell/light-modes.ts` |
| Background | Animated background modes, presets, dials, seed, quality | `settings/background/background.tsx` |
| Ambience | Weather band, particles, effects, scene editor | `settings/ambience/ambience.tsx`, `ambience/scene/` |
| Pets | Companion roster of ten, speed, swatches | `settings/pets/pets.tsx`, `ambience/pets/` |
| Notifications | Turn-done/attention notifications, sounds | `settings/notifications/notifications.tsx`, `shell/notifications/` |
| Shortcuts (keybinds) | Per-command keybind editor over the command catalog, migration | `settings/keybinds/keybinds.tsx`, `machine.ts`, `migration.ts` |
| Projects | Known projects, defaults | `settings/general/` + `home/projects/` |
| Workspaces | Worktree/workspace settings and creation defaults | `settings/workspaces/`, `workspaces/` |
| Providers | Provider catalog, accounts, connect flow | `settings/providers/`, `providers/connect/` |
| Models | Default model, title model, per-agent model selection, variants | `settings/models/models.tsx`, `machine.ts`, `title-model.ts` |
| Extensions | Installed plugins/extensions list and loading | `settings/extension-load.tsx`, `extension-load-machine.ts` |
| Automation | Automations + heartbeat + chat bots + LAN panel in one page | `settings/automation/automation.tsx`, `settings/general/{heartbeat,remote,panel}.tsx` |
| Auto JB | Per-model Markdown instruction files attached while the switch is on | `settings/autojb/auto-jb.tsx`, `core/src/session/auto-jb.ts` |
| Warp | IP-rotation pool status, rotate slots, events | `settings/warp/warp.tsx`, `core/src/warp/` |
| Servers | Server registry, pairing, connect, per-server settings | `settings/servers/`, `servers/registry/`, `servers/connect/` |
| Experimental | Feature-flag switches | `settings/experimental/experimental.tsx`, `flags.ts`, `schema/src/config/experimental.ts` |
| About | Version, contributors, third-party notices (crates, fonts, licences) | `settings/about/about.tsx`, `about/notices/` |
| Settings search | Index + ranking over every page, row and key | `settings/search-index.ts`, `search-machine.ts`, `search-results.ts`, `palette.ts` |

### Providers / models

| Surface | One line | Source |
| --- | --- | --- |
| Provider catalog | Integrations/providers list, ordering, console/settle, plugin-supplied entries | `providers/catalog/` (`providers.ts`, `integrations.ts`, `plugin.ts`, `order.ts`) |
| Connect dialog | Step machine for account/OAuth/API-key/console/CLI login, MCP sign-in, usage-limit views, Go upsell | `providers/connect/dialog.tsx`, `machine.ts`, `form-machine.ts`, `mcp-dialog.tsx`, `chatgpt-welcome.tsx` |
| Model picker | Search, grouping, speed/variant, unpaid state, tooltips | `providers/models/select-dialog.tsx`, `selection.tsx`, `search.ts`, `variant.ts`, `speed.ts`, `unpaid.tsx` |
| Model manager | Configured models, details, per-agent assignment | `providers/models/manage.tsx`, `details.tsx`, `agent.ts` |

### Workspaces, servers, automations, voice

| Surface | One line | Source |
| --- | --- | --- |
| Workspace selection | Pick/create a workspace or worktree for a session | `workspaces/create.ts`, `selection/dialog.tsx`, `location.tsx`, `inventory.ts` |
| Workspace files | Read-only file tree/viewer with artifact detection and content cache | `workspaces/files/` (`model.tsx`, `tree-machine.ts`, `artifact.ts`) |
| Server registry | Multiple servers, rows, add menu, plugin rows, management | `servers/registry/` |
| Server connect | Pairing code, redeeming, browser/scanner flow | `servers/connect/` (`screen.tsx`, `pairing.ts`, `redeem.ts`, `scanner.tsx`) |
| Automations page | Automation list + editor (trigger, prompt/command, model, source) | `automations/route.tsx`, `view.tsx`, `model.ts`, `source.ts` |
| Voice | Realtime voice call UI: transport, call machine, panel, replies, tools, handoff | `voice/` (`call.ts`, `transport.ts`, `panel-machine.ts`, `tools.ts`, `reply-machine.ts`) |
| Ambience | Weather, particles, effects, scene, pets | `ambience/` |
| Tips | Tips queue/model | `tips/queue.ts`, `model.ts` |

### Desktop shell (Electron main) and shared UI kit

| Surface | One line | Source |
| --- | --- | --- |
| Windows | Main window, secondary windows (settings window, Infinite/WARP window), window state | `packages/desktop/src/main/windows/` |
| Lifecycle | Startup/shutdown state machine, quit handling | `packages/desktop/src/main/lifecycle/machine.ts` |
| IPC | Typed IPC channels, transport, handlers per feature | `packages/desktop/src/main/ipc.ts`, `ipc-handlers/`, `ipc-machine.ts` |
| Service control | Starting/stopping/electing the background server from the app | `packages/desktop/src/main/service/` |
| Native | Menus, tray, dialogs, shell integration, protocol handlers | `packages/desktop/src/main/native/` |
| Notifications | OS notifications and click routing | `packages/desktop/src/main/notifications/` |
| Files | File pickers, reveal, drag/drop bridging | `packages/desktop/src/main/files/` |
| Storage | Window/session persistence for the desktop shell | `packages/desktop/src/main/storage/` |
| Desktop plugins | Desktop-side plugin loading for GUI plugins | `packages/desktop/src/main/plugin/` |
| Diagnostics | Crash/log collection surfaces | `packages/desktop/src/main/diagnostics/` |
| Infinite | Fork-only WARP/IP-rotation window and driver | `packages/desktop/src/main/infinite/` |
| Preload | Context bridge exposing the IPC surface to the renderer | `packages/desktop/src/preload/` |
| UI kit | Shared components, forms, overlays, navigation, typography, motion, theme tokens, icons, i18n, hooks | `packages/ui/src/**` |
| Session UI | Timeline v1 and v2 renderers, message parts, tool renderers (incl. subagent rows and Continue), file presentation, Pierre diff integration, sources | `packages/session-ui/src/{timeline,timeline-next,message,tools,components,pierre,sources}` |
| TUI | Terminal app: routes, prompt editor, theme, plugins, devtools, storybook fixtures, mini mode | `packages/tui/src/**` (`app.tsx`, `routes/`, `prompt/`, `feature-plugins/`, `mini/`) |
| GUI plugins package | Built-in first-party GUI plugins (terminal, browser pane, office, etc.) | `packages/gui-plugins/src/**` |

### HTTP API surface (what the server exposes to any client)

Route/handler set under `packages/server/src/handlers/`: agent, artifact, automation, blob, command, config, credential, debug, event, flag, form, fs, generate, heartbeat, integration, job, location, machine, marketplace, mcp, media, message, migration, model, panel, permission, persistent-pty, plugin, project, provider, pty, pty-socket, push, reference, remote, rpc, server, session, session-error, shell, skill, space, usage, vcs, voice, warp, websearch, worktree, plus `experimental/`. Generated client lives in `packages/client`; contracts in `packages/protocol/src/api.ts`.

Notable: `packages/server/src/panel/` serves the PIN-guarded LAN panel; `packages/server/src/remote/` the Telegram/Discord bots; `workerd.ts` runs the server on Cloudflare workerd; `auth.ts`/`pairing.ts` implement credential and pairing for browsers.

---
## 3. Settings: pages and notable keys

Pages table above. Config schema: `packages/schema/src/config.ts` (`Config.Info`); per-area modules in `packages/schema/src/config/`. Config is layered files (global + project), each `Config.Document`; writes go through `Config.Patch`.

| Key | What it controls | Source |
| --- | --- | --- |
| `shell` | Default shell for terminal and shell tool | `schema/src/config.ts` |
| `model` | Default model selection (provider/model#variant) | `schema/src/config.ts`, `config/model.ts` |
| `default_agent` | Default primary agent | `schema/src/config.ts` |
| `update` | `disable` / `notify` / `auto` | `schema/src/config.ts` |
| `share` | `manual` / `auto` / `disabled` sharing | `schema/src/config.ts` |
| `enterprise.url` | Enterprise sharing service | `schema/src/config.ts` |
| `username`, `timezone` | Identity and IANA zone for schedules | `schema/src/config.ts` |
| `automations` | Master switch for timed/cron/event automations | `schema/src/config.ts`, `config/automation.ts` |
| `permissions` | Ordered allow/deny/ask rule list | `schema/src/permission.ts` |
| `policies` | Provider/tool/integration access policies (managed policy support) | `schema/src/config/policy.ts`, `core/src/managed-policy.ts` |
| `agents` | Named agent overrides and custom agents | `schema/src/config/agent.ts` |
| `snapshots` | Undo/revert snapshots on/off | `schema/src/config.ts` |
| `watcher`, `formatter`, `lsp`, `media`, `tool_output` | File watching, formatters, language servers, media, output truncation | `schema/src/config/{watcher,formatter,lsp,media,tool-output}.ts` |
| `mcp` | MCP server map | `schema/src/config/mcp.ts`, `schema/src/mcp.ts` |
| `compaction` | Conversation compaction behaviour | `schema/src/config/compaction.ts` |
| `skills` | Extra skill paths or URLs | `schema/src/config.ts` |
| `commands` | Named slash command definitions (`template`, `description`, `agent`, `model`, `subagent`) | `schema/src/config/command.ts` |
| `instructions` | Extra AGENTS-style instruction paths/URLs | `schema/src/config.ts`, `core/src/instruction-discovery.ts` |
| `references` | Named extra directories / Git repos as context | `schema/src/config/reference.ts` |
| `websearch` | Web-search provider selection | `schema/src/config/websearch.ts` |
| `plugins` | Ordered enablement directives + external package declarations | `schema/src/config/plugin.ts` |
| `worktree` | Worktree directory defaults | `schema/src/config/worktree.ts` |
| `warming` | Keep recent sessions warm | `schema/src/config/warming.ts` |
| `heartbeat` | Targets, checks, quiet windows | `schema/src/config/heartbeat.ts`, `schema/src/heartbeat.ts` |
| `guardrail` | Stop secret-file / destructive-command tool calls before they run | `schema/src/config/guardrail.ts` |
| `goal` | Verification commands a `/goal` loop must pass | `schema/src/config/goal.ts` |
| `marketplace` | Catalogs, sources, install scope | `schema/src/config/marketplace.ts` |
| `panel` | LAN panel enable/host/port/pin/read-only/directory | `schema/src/config/panel.ts` |
| `remote` | Telegram/Discord bots and allow lists | `schema/src/config/remote.ts` |
| `auto_jb` | Per-model instruction files | `schema/src/config/auto-jb.ts` |
| `providers` | Per-provider overrides (base URL, headers, models) | `schema/src/config/provider.ts` |
| `experimental` | Per-flag switches (`experimental.<key>`) | `schema/src/config/experimental.ts`, `config/flag.ts` |

Feature flags are declared in `packages/schema/src/config/flag.ts` and read through `Flag.enabled` (`@axcode/core/flag`). Flags default on in local/dev and off in release unless `optInOnly`.

---

## 4. Plugin system

| Piece | What it does | Source |
| --- | --- | --- |
| Plugin schema | ID, Info, Source (builtin/local/npm/git), State, GUI bundle | `packages/schema/src/plugin.ts` |
| Loader | Loads each plugin definition as a generation, swaps registrations on reload, logs and falls back on failure | `packages/core/src/plugin.ts`, `plugin/service.ts`, `plugin/instance.ts`, `plugin/module.ts` |
| Plugin SDK | `define()` helper and typed context | `packages/plugin/src/effect/plugin.ts`, `effect/registration.ts` |
| Built-in plugins | Model provider, commands, skills, goals, guardrail, heartbeat, plan, verbosity, VCS, websearch, tools, marketplace, Auto JB, WARP (fork-only) | `packages/core/src/plugin/` (`provider/`, `command.ts`, `skill.ts`, `goal.ts`, `guardrail.ts`, `heartbeat.ts`, `plan.ts`, `vcs/`, `websearch/`, `tool/`, `marketplace.ts`, `optimize.ts`) |
| What a plugin may register | Agents, tools, commands, providers/integrations, models, skills, MCP servers, VCS, websearch providers, permission hooks, GUI surface | `packages/plugin/src/effect/*.ts` (`agent`, `tool`, `command`, `provider`, `model`, `skill`, `mcp`, `vcs`, `websearch`, `permission`, `rpc`, `session`), GUI: `packages/plugin/src/gui/` |
| GUI plugins | Renderer-side plugin host: host APIs, panes, panels, menus, embeds, commands, dialogs, settings pages | `packages/plugin/src/gui/` (`host.ts`, `host-apis.ts`, `registries.ts`, `panels`), `packages/app/src/runtime/plugin/` (`host.tsx`, `host-apis.tsx`, `panels.tsx`, `embeds.tsx`, `commands.tsx`, `settings-pages.ts`), `packages/gui-plugins/` |
| TUI plugins | Terminal UI extension surface | `packages/plugin/src/tui/` |
| Install/update flow | `plugin add/check/update/remove` on the CLI; settings Extensions page; npm/Git package specs | `packages/cli/src/commands/handlers/plugin/*`, `settings/extension-load.tsx` |
| Marketplace | Claude Code style `.claude-plugin/marketplace.json` catalogs, adapt to skills/commands/agents/MCP, preview/install/update/remove, install lock | `packages/core/src/marketplace.ts`, `marketplace/{adapt,catalog,install,scan}.ts`, `packages/schema/src/marketplace.ts` |
| Plugin startup waiting | One-shot CLI paths poll for the plugin they need instead of the server blocking on load | `packages/cli/src/services/plugin-startup.ts` |

Marketplace default sources are Anthropic's own marketplace repos plus community ones (`marketplace.ts` `DEFAULT_SOURCES`); `marketplace.sources` replaces the list. Installs land in the project `.axcode` directory or the global config depending on scope.

---

## 5. Skills, agents, commands

| Thing | Definition and discovery | Source |
| --- | --- | --- |
| Skills (format) | A folder with `SKILL.md` (or `<name>.md`) plus extra files; frontmatter validated; exposed as `skill://<id>/<file>` | `packages/schema/src/skill.ts`, `packages/core/src/skill.ts` |
| Skills (discovery) | Local directories, `config.skills` extra paths, remote indexes over HTTP (`index.json` per source, downloaded into the cache with a version file) | `packages/core/src/skill/discovery.ts`, `skill/instructions.ts` |
| Skills (built-in) | Embedded skills: opencode, report, opencode-api; MCP and codemode agent skills | `packages/core/src/plugin/skill.ts`, `plugin/mcp-skill.ts`, `tool/plugin/codemode-agents.ts` |
| Skills (permissioning) | Skills filtered by policy before being offered | `packages/core/src/skill.ts` (`available`) |
| Agents (keys) | `model`, `request`, `system`, `description`, `mode` (subagent/primary/all), `hidden`, `color`, `steps`, `disabled`, `permissions` | `packages/schema/src/config/agent.ts`, `packages/schema/src/agent.ts` |
| Agents (runtime) | Registry with default/select/list, subagent depth control, per-agent model | `packages/core/src/agent.ts`, `session/subagent-depth.ts` |
| Agents (UI) | Agent cycle commands, per-agent model assignment, session agent picker | `composer/commands.tsx`, `providers/models/agent.ts`, `session/header/` |
| Instructions | `AGENTS.md` discovered by walking up from the working directory, `CLAUDE.md` as fallback, `~/.claude/CLAUDE.md` for global; extra `instructions` paths | `packages/core/src/instruction-discovery.ts`, `session/cwd-instructions.ts`, `session/instructions.ts`, `config/plugin/instruction.ts` |
| Custom commands | `commands.<name>` in config with `template`, `description`, `agent`, `model`, `subagent`; executed server-side by `Command.execute` against the session | `packages/schema/src/config/command.ts`, `packages/core/src/command.ts`, `session/command.ts` |
| Built-in commands | `/init` (AGENTS.md setup) and `/review` (review changes), registered as prompts | `packages/core/src/plugin/command.ts`, `plugin/command/{initialize,review,automation}.txt` |
| MCP prompts as commands | Each MCP prompt becomes `/<server>:<prompt>` with declared arguments validated | `packages/core/src/plugin/command.ts` |
| Slash execution in composer | Yes: `/name` is parsed in the composer, client-builtins (`/model`, `/preset`, `/connect`, `/reload`, `/agent`) run locally, everything else is submitted as a command invocation | `packages/app/src/composer/client-slash-command.ts`, `composer/commands.tsx`, `session/commands/use-session-commands.tsx` |

Slash commands available in the composer today. Client-builtins (run locally, from the `slash:` fields above): `model`, `preset`, `connect`, `reload`, `agent`. Session/UI commands: `new`, `undo`, `redo`, `compact`, `fork`, `export`, `open`, `mcp`, `rename`. Server commands: `init` (`core/src/plugin/command.ts`), `review` (same), `automation` (`core/src/tool/plugin/automation.ts`, registered only while automations are enabled), `goal` (`core/src/plugin/goal.ts`, usage `/goal <objective> | pause | resume | clear`), plus `/<server>:<prompt>` for every MCP prompt (`core/src/plugin/command.ts`).

Custom commands from `commands.<name>` are not in this list: they are resolved server-side by name, so `/name` reaches `Command.execute` and fails with `Command not found` when nothing defines it (`core/src/command.ts`, `session/command.ts`).

---

## 6. MCP

| Piece | Detail | Source |
| --- | --- | --- |
| Config shape | `mcp.<name>` is either `LocalConfig` (`type: local`, `command[]`, `cwd`, `environment`) or `RemoteConfig` (`type: remote`, `url`, `headers`, optional OAuth) | `packages/schema/src/mcp.ts`, `config/mcp.ts` |
| Transports | stdio child process for local; HTTP/event-stream for remote; plus a socket client | `packages/core/src/mcp/stdio.ts`, `event-stream.ts`, `socket-client.ts` |
| Protocol negotiation | `legacy` (initialize, up to 2025-11-25), `auto` (probe 2026-07-28, fall back), `2026-07-28` (require) | `packages/schema/src/mcp.ts` |
| Pooling | `pool: true` shares one connection across directories with identical config, only for the 2026-07-28 revision | `packages/schema/src/mcp.ts`, `mcp/pool.ts` |
| Timeouts | `startup`, `catalog`, `execution` per server | `packages/schema/src/mcp.ts` |
| OAuth | client id/secret/scope/callback port/redirect URI/auth-server metadata URL; `mcp auth` and `mcp logout`; status `needs_auth` | `packages/schema/src/mcp.ts`, `core/src/mcp/oauth.ts` |
| Code Mode exposure | `codemode` (default true) exposes server tools through Code Mode | `packages/schema/src/mcp.ts`, `core/src/tool/plugin/codemode*` |
| Status model | connected / pending / disabled / failed(error) / needs_auth(error) | `packages/schema/src/mcp.ts` |
| Client UI | MCP sign-in dialog inside the provider connect flow; `mcp.toggle` session command | `providers/connect/mcp-dialog.tsx`, `mcp-machine.ts`, `session/commands/use-session-commands.tsx` |
| Resilience | Reconnect/restart policy, lifecycle, instructions import | `core/src/mcp/{resilience,lifecycle,instructions}.ts` |

Approval: MCP tool calls go through the same permission pipeline as built-in tools (`permission` service, `action`/`resources`). There is no separate MCP-specific approval dialog; the MCP sign-in (`needs_auth`) is the only MCP-only prompt.

---

## 7. Permissions, approval, sandboxing

| Piece | Detail | Source |
| --- | --- | --- |
| Rule model | Ordered rules `{ action, resource, effect: allow\|deny\|ask }`; global `permissions` plus per-agent `permissions` | `packages/schema/src/permission.ts`, `config/agent.ts` |
| Request/reply | Server asks with `{ sessionID, action, resources, save[], metadata, source, message }`; client replies `once` / `always` / `reject` | `packages/schema/src/permission.ts` |
| Persistence | Saved approvals and policy evaluation | `core/src/permission/policy.ts`, `saved.ts`, `sql.ts`, `schema/src/permission-saved.ts` |
| UI approval | Session permission dock with machine, auto-approve machine, question/elicitation docks for the same request system | `app/src/session/requests/session-permission-dock.tsx`, `permission-machine.ts`, `auto-approve-machine.ts` |
| Auto mode | `--auto` / hidden `--yolo` / `--dangerously-skip-permissions` auto-approve anything not explicitly denied; in-app `permissions.autoaccept` command | `packages/cli/src/commands/commands.ts`, `session/commands/use-session-commands.tsx` |
| Guardrail | Pre-flight plugin that stops tool calls touching secret files or running destructive commands unless allow-listed | `core/src/plugin/guardrail.ts`, `guardrail/rules.ts`, `schema/src/config/guardrail.ts` |
| Policies | Second layer: provider/tool/integration access policy with managed-policy support | `schema/src/config/policy.ts`, `core/src/managed-policy.ts` |
| Shell/filesystem permissioning | Shell parse/scan/select + permission checks; path and cwd access gates | `core/src/shell/permissions.ts`, `shell/parse.ts`, `console-access.ts`, `file-access.ts` |
| Sandboxing | Not a sandbox: execution happens in the host environment or on a paired remote machine via the machine/worker driver | `core/src/machine/driver.ts`, `core/src/environment/`, `packages/cli/src/commands/handlers/machine/*` |

---

## 8. Automations, heartbeat, background jobs

| Piece | Detail | Source |
| --- | --- | --- |
| Automation model | Trigger `at` (instant/relative), `every` (duration), `cron`, or `event` (push from a connected server/MCP); target is a session prompt, shell command or Code Mode action | `packages/schema/src/automation.ts`, `config/automation.ts` |
| Automation runtime | Authoring, code, event, shell, SQL | `packages/core/src/automation.ts`, `automation/{author,code,event,shell,sql}.ts` |
| Automations UI | List + editor with trigger builder and prompt/command body, code block | `app/src/automations/{view,model,source,format}.tsx` |
| Automation tool | The model can create automations as a tool | `core/src/tool/plugin/automation.ts`, `plugin/command/automation.txt` |
| Heartbeat | Targets with checks (`file-changed`, `git-status`, `log-tail`, `command-exit`), quiet windows, per-target prompt; each target becomes automation `heartbeat:<id>`; alert ring with ack | `packages/schema/src/heartbeat.ts`, `config/heartbeat.ts`, `core/src/heartbeat.ts`, `heartbeat/{check,alert}.ts` |
| Heartbeat UI/CLI | Settings > Automation page section; `heartbeat status/list/run/ack` | `settings/general/heartbeat.tsx`, `cli/src/commands/handlers/heartbeat/*` |
| Background jobs | Job service with durable rows, recovery of claimed jobs, job listing; background shell/tasks and background subagents; compaction can run in the background | `core/src/job.ts`, `job/{sql,list,recovery}.ts`, `schema/src/job.ts`, `session/background.ts`, `session/compaction-background.ts` |
| Push/events | Push channel for external events feeding automation triggers | `schema/src/push.ts`, `core/src/push/` |

---

## 9. Model and provider layer

| Piece | Detail | Source |
| --- | --- | --- |
| Providers | Built-in provider plugins: openai, anthropic-style via claude-agent, google/vertex, amazon-bedrock, azure, github-copilot, gitlab, openrouter, xai, deepseek-family via openai-compatible, ollama, lmstudio, vllm, cloudflare workers/ai-gateway, databricks, digitalocean, modal, neon, poe, sap-ai-core, snowflake-cortex, opencode, omniroute, local, dynamic, configured | `packages/core/src/plugin/provider/` |
| Provider catalog data | `models.dev` catalogue, model compatibility, refresh | `packages/core/src/models-dev.ts`, `schema/src/models-dev.ts`, `schema/src/model-compatibility.ts`, `plugin/models-dev.ts` |
| Credentials | Credential/account store, OAuth flows, GitHub Copilot auth, integration IDs | `core/src/credential.ts`, `credential/`, `oauth/`, `account/`, `github-copilot/`, `schema/src/credential.ts` |
| Model resolution | Resolver picks model/variant per request; retry policy; context caps; prompt-cache keys | `core/src/model-resolver.ts`, `model.ts`, `model-retry.ts`, `plugin/provider/{openai-context-caps,prompt-cache-key}.ts` |
| Selection | Global default, per-agent, per-session, variants (`#variant`), title model | `schema/src/config/model.ts`, `settings/models/`, `composer/model.ts` |
| Cost/usage | Token usage per message, session usage aggregation, stats command, usage limits/Go meter, per-provider usage (ChatGPT plan) | `schema/src/token-usage.ts`, `schema/src/session-stats.ts`, `core/src/session/usage.ts`, `session/stats.ts`, `core/src/usage-limits.ts`, `app/src/usage/`, `cli/src/commands/handlers/stats.ts` |
| WARP / IP rotation | Fork-only: model traffic rotation, donor leases, warm bench | `core/src/warp/`, `app/src/shell/infinite-bar.tsx`, `settings/warp/warp.tsx` |

---

## 10. Sessions

| Piece | Detail | Source |
| --- | --- | --- |
| Storage | SQLite through the event log + projections; durable events, message projection, blob store | `core/src/session/store.ts`, `stored.ts`, `projector.ts`, `session/sql.ts`, `core/src/database/`, `schema/src/event-log.ts` |
| Resume | Server-side session execution with write-ahead claims; startup recovery resumes claimed sessions; CLI `-c`/`-s`, `/resume` via session list | `core/src/session/execution.ts`, `execution/`, `run-coordinator.ts`, `schema/src/session-status-event.ts` |
| Inbox / steering | Prompts enqueue into an inbox; steer at step boundaries; queue/steer UI | `core/src/session/inbox.ts`, `schema/src/session-inbox.ts`, `app/src/session/composer/queue*.ts` |
| Compaction | Summarise history with a dedicated compaction prompt; background and subagent compaction variants; `/compact` command; quick-compact in composer | `core/src/session/compaction.ts`, `compaction-background.ts`, `compaction-subagents.ts`, `config/compaction.ts` |
| Subagents | Subagent jobs with depth limit, completion handling, per-subagent cards and Continue | `core/src/session/subagent-job.ts`, `subagent-completion.ts`, `subagent-depth.ts`, `schema/src/job.ts`, `session-ui` subagent rows |
| Fork / revert / transfer | Fork at a message, revert to a message, move/transfer a session between machines | `session/fork.ts`, `revert.ts`, `transfer.ts`, `move.ts`, `schema/src/session-fork.ts`, `session-transfer.ts` |
| Search | Session search index build and query; in-session and cross-session search | `core/src/session/search*.ts`, `app/src/home/sessions/search.ts`, `session/search.ts` |
| Export/import | JSON export (optionally sanitised), import from file or URL | `core/src/session/transfer.ts`, `cli/src/commands/handlers/session/*` |
| Titles | Auto-generated and regenerable session titles | `core/src/session/title.ts`, `app/src/session/commands/regenerate-title.tsx` |
| Sharing | Share modes manual/auto/disabled, enterprise sharing service | `schema/src/config.ts`, `core/src/share` usage |

---

## 11. Rust tree (rune) — surfaces that exist there

The parity ledger `rune/docs/parity.md` states the rule: every surface lands in both trees or gets a row saying which is behind. It records the web UI as the reference.

| Area | What exists in rune | Source |
| --- | --- | --- |
| Feature crates (UI features) | ambience, annotations, composer-input, connect, dictation, egg, files, find, history, inbox, infinite, mcp, mentions, narrow, notifications, office, open-in, panels, pets, projects, restore, review, session-menu, settings, subagents, switcher, tab-groups, terminal-surface, timeline-extras, tips, updater, wall, workspace-tools | `rune/features/*` |
| Engine-ish crates | ambience, authenticode, browser-extensions, browser-pane, browser-policy, harness-log, hex-client, net-trust, office-preview, office-protocol, opencode-code-view, opencode-i18n, opencode-kernel, opencode-kit, opencode-platform, opencode-plugin-runtime, opencode-plugin-spec, opencode-runtime, opencode-search, opencode-servers, opencode-storage, opencode-ui, otlp-lite, project-icon, rune-drive, rune-parts, session-view, tar-zst, terminal, update-delta, ureq-web, win-install | `rune/crates/*` |
| Apps | browser-engine, desktop, desktop-library, desktop-thin, installer, office-engine, web | `rune/apps/*` |
| Settings pages ported | background, ambience, pets, automation (heartbeat + chat bots + LAN panel), auto-jb, warp, general/appearance/models/notifications/extensions/projects/about/experimental | `rune/features/settings/src/*`, `rune/docs/parity.md` |
| Timeline/composer/shell surfaces | session, shell, surfaces, `crates/session-view` — marked ported | `rune/docs/parity.md` |
| Subagents | Continue on a stopped subagent card, bulk Continue stopped agents | `rune/features/subagents`, `rune/activity/event_row.rs` |
| Plugins | Plugin runtime + spec crates and a `rune/plugins` directory | `rune/crates/opencode-plugin-{runtime,spec}`, `rune/plugins/` |

(rune only) The whole Rust shell: `rune/apps/desktop`, `desktop-thin`, `installer`, `web`, `office-engine`, `browser-engine`, plus its own settings/jobs request model (`SettingsRequest::{Load,Toggle}...`, `RotatePanelPin`).

---

## 12. Not there (plainly)

Things I looked for and did not find in this tree. Absence is stated, not inferred from missing docs.

- **No OS-level sandbox.** No container, VM or namespace isolation for tool execution. Isolation is limited to permission rules, guardrails and the option to run work on a paired remote machine (`core/src/machine/driver.ts`).
- **No local model hosting.** No bundled runtime or model download; only provider clients (ollama/lmstudio/vllm are external servers).
- **No built-in plugin marketplace UI for arbitrary npm plugins.** Marketplace exists for Claude-Code-style catalogs (skills/commands/agents/MCP). Plugin install is CLI (`plugin add`) plus the Extensions settings page; there is no browsable store for npm plugins in the renderer.
- **No server-side command authoring UI.** Custom commands are config entries (`commands.<name>`); there is no editor page for them in `packages/app/src/settings`.
- **No per-tool permission editor UI.** Rules are edited as config (`permissions` ruleset); the UI exposes approve/deny and auto-accept, not rule-table editing.
- **No web/remote collaboration session sharing UI beyond modes.** `share` modes and an enterprise URL exist in config; no dedicated sharing page in `packages/app/src`.
- **No top-level `tui` subcommand.** Bare root starts the TUI; `mini` is a separate minimal UI.
- **No `doctor` command.** Diagnostics are `debug agents/config/heap-dump/paths` and the updater preflight.
- **No built-in Git hosting integration UI.** VCS plugin does git/hg status and diffs (`core/src/plugin/vcs/`), no PR/issue screens.
- **No mobile-native app.** `packages/app` is a web renderer that runs inside Electron and a browser; `shell/mobile-drawer.tsx` is responsive layout only.
- **No test coverage of the rune tree.** `rune/docs/parity.md` says the repo has no tests there; verification is build + click.

---

## 13. Source index used

- CLI: `packages/cli/src/commands/commands.ts`, `commands/handlers/**`, `src/framework/*`, `src/run/*`, `src/acp/*`
- App routes/shell: `packages/app/src/shell/**`, `packages/app/src/app.tsx`, `packages/app/src/entry.tsx`
- App surfaces: `packages/app/src/{composer,session,home,new-session,settings,providers,automations,workspaces,servers,usage,voice,ambience,tips,lab,runtime}/**`
- Settings/config: `packages/app/src/settings/**`, `packages/schema/src/config.ts`, `packages/schema/src/config/**`, `packages/schema/src/config/flag.ts`
- Plugin: `packages/core/src/plugin*.ts`, `packages/core/src/plugin/**`, `packages/plugin/src/**`, `packages/schema/src/plugin.ts`, `packages/gui-plugins/**`
- MCP: `packages/schema/src/mcp.ts`, `packages/schema/src/config/mcp.ts`, `packages/core/src/mcp/**`
- Permission: `packages/schema/src/permission.ts`, `packages/core/src/permission/**`, `packages/app/src/session/requests/**`
- Automations/heartbeat/jobs: `packages/schema/src/{automation,heartbeat,job}.ts`, `packages/core/src/{automation,heartbeat,job}/**`
- Models/providers: `packages/core/src/plugin/provider/**`, `packages/core/src/{model-resolver,model-retry,credential}.ts`, `packages/schema/src/model*.ts`
- Sessions: `packages/core/src/session/**`, `packages/schema/src/session*.ts`
- Rune: `rune/docs/parity.md`, listings of `rune/{features,crates,apps}`
