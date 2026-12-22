# OpenClaw — product surfaces and user-facing features

Source: `D:\apps\Jewish-Code\features\openclaw-main` — package `openclaw`, version 2026.12.10 (`package.json:2-3`).
Read-only inventory. Nothing was executed. Line numbers are given where a file was read directly; where only a document section was read, the section heading is named instead of a line.

---

## 1. What the product is

OpenClaw is an open-source AI assistant that runs on your own machine and meets you in chat apps you already use. One long-lived local service — the **Gateway** — owns sessions, tools, model connections and every messaging channel. Every client (CLI, TUI, browser UI, desktop app, phone) is a WebSocket client of that Gateway.

- Positioning: "an open-source AI assistant that runs on your own computer and meets you in the channels you already use: Discord, iMessage, Slack, Teams, Telegram, WhatsApp, and 20+ more, plus native apps for macOS, iOS, Android, Windows, and Linux. One Gateway runs it as a personal claw on a laptop or as a shared multiplayer claw; configuration is the only difference." — `README.md:33`
- Thesis: "OpenClaw is the AI that actually does things. It runs on your devices, in your channels, with your rules." — `VISION.md:3-4`
- Two shapes, one product: a **personal claw** (one person, own machine) and a **multiplayer claw** (one shared Gateway for a trusted team). "Both are the same product - multiplayer is configuration, not a separate edition." — `docs/start/multiplayer.md` (intro)
- Governance: stewarded by the OpenClaw Foundation, an independent 501(c)(3); "no paid tier, hosted service, or token" — `README.md:35`
- Extension stance: core stays lean; optional capability ships as plugins / skills / Templates via ClawHub — `VISION.md`, "Plugins & Memory"
- Name history: Warelay → Clawdbot → Moltbot → OpenClaw — `VISION.md:16`
- Docs site: openclaw.ai / docs.openclaw.ai; DeepWiki link in `README.md`

AxCode: comparable only in the narrow sense of "an agent product with a CLI, a server and a desktop app". No chat-platform footprint, no gateway control plane, no companion devices. Next: none.

---

## 2. Core concepts (quoted from the glossary)

The glossary is the single source of product vocabulary — `GLOSSARY.md:3`: "The single source for product terms in UI, channel and CLI messages, and docs."

| Term | Glossary definition (quoted) | Where |
|---|---|---|
| **Gateway** | "The OpenClaw service that runs agents, connects channels, and keeps sessions. Its host machine is 'the computer running OpenClaw'." | `GLOSSARY.md:12` |
| **Claw** | "One OpenClaw install opened through OpenClaw ID, with its own name and address." | `GLOSSARY.md:14` |
| **Control UI** | "The OpenClaw app you open in a browser to chat with agents, manage sessions, and change settings." | `GLOSSARY.md:15` |
| **agent** | "An AI worker with its own name, instructions, workspace, and tools. You talk to an agent in a session." | `GLOSSARY.md:25` |
| **session** | "The container a chat with an agent lives in, including its messages, agent, and work location." | `GLOSSARY.md:26` |
| **channel** | "A messaging app that OpenClaw is connected to, such as Discord, Slack, Telegram, or WhatsApp." | `GLOSSARY.md:103` |
| **device** | "A computer, phone, or other hardware paired with a Gateway, where agents can run commands and tools." (avoid: node, runner, worker) | `GLOSSARY.md:68` |
| **automation** | "Work an agent does on a schedule or when something happens, without you sending a message." (avoid: cron job, heartbeat) | `GLOSSARY.md:40` |
| **Talk** | "Speaking with an agent out loud instead of typing." | `GLOSSARY.md:112` |
| **ClawHub** | "The public catalog where you find and install skills, plugins, and Templates." | `GLOSSARY.md:104` |
| **Template** | "A ready-made agent you can add, packaged with its instructions, skills, plugins and automations." | `GLOSSARY.md:41` |
| **plugin** | "An add-on that gives OpenClaw capabilities such as channels, model providers, or tools." | `GLOSSARY.md:100` |
| **skill** | "A set of instructions an agent loads when a task calls for it." | `GLOSSARY.md:101` |
| **harness** | "The program running an agent's replies, such as OpenClaw's own or an installed coding agent." | `GLOSSARY.md:92` |
| **Gateway secret** | "The token or password a browser or app uses to connect to a Gateway." | `GLOSSARY.md:65` |
| **DM pairing / device pairing** | DM pairing admits a person to DM an agent; device pairing approves a device or browser to connect with specified access. Deliberately distinct. | `GLOSSARY.md:57-58` |
| **permissions** | "What an agent may read, edit, and run in a session. The modes are Read only, Ask me, Auto-review, and Full access." | `GLOSSARY.md:53` |
| **roles** | admin, Teammate (formerly Operator, non-admin), guest, creator, owner, Claw owner, automation owner | `GLOSSARY.md:44-52` |

Note on "node": the glossary discourages "node" in reader-facing copy and prefers **device**; engineering docs still use node — "A **node** is a companion device (macOS/iOS/watchOS/Android/headless) that connects to the Gateway with `role: "node"` and exposes a command surface (e.g. `camera.*`, `device.*`, `notifications.*`, `system.*`) via `node.invoke`." `docs/nodes/index.md:13`. And "Nodes are **peripherals**, not gateways: they don't run the gateway service, and channel messages (Telegram, WhatsApp, etc.) land on the gateway, not on nodes." `docs/nodes/index.md:15`.

### 2.1 How the pieces connect

- "A single long-lived **Gateway** owns all messaging surfaces (WhatsApp via Baileys, Telegram via grammY, Slack, Discord, Signal, iMessage, WebChat)." — `docs/concepts/architecture.md:11`
- Control-plane clients (macOS app, CLI, web UI, automations) connect over WebSocket, default `127.0.0.1:18789` — `docs/concepts/architecture.md:12-13`
- Nodes connect to the same WS server with `role: node` plus caps/commands; pairing is device-based — `docs/concepts/architecture.md:38`
- First frame must be `connect`; then `{type:"req"|"res"|"event"}` frames; every connect carries a device identity, and new device IDs need pairing approval — `docs/concepts/architecture.md:57-82`
- Invariants: exactly one Gateway per host controls one Baileys session; handshake mandatory; events are not replayed — `docs/concepts/architecture.md:141-145`
- Protocol typed with TypeBox → JSON Schema → generated Swift models — `docs/concepts/architecture.md:104-108`; shared protocol package `packages/gateway-protocol`, client `packages/gateway-client`

AxCode: closest analogue is `packages/server` (HTTP/SSE for sessions and tools). No gateway-with-channels model, no device pairing, no node role. Next: partial (local server only).

---

## 3. Every front-end

### 3.1 CLI — `openclaw`

- **name**: `openclaw` command
- **purpose**: main entry point: every management action, plus one-shot agent runs and scripting.
- **paths**: bin mapping in `package.json` (`"bin": {"openclaw": "openclaw.mjs"}`), launcher `openclaw.mjs`, dispatch `src/cli/run-main.ts`, root option scanning `src/cli/root-option-scan.ts`, per-command startup policy catalog `src/cli/command-catalog.ts`, argv handling `src/cli/argv.ts`. ~1,449 TypeScript files under `src/cli`.
- **reach**: `openclaw <command>`; `npx openclaw@latest`; `pnpm openclaw …` in a checkout (`AGENTS.md`, "Cross-directory rules").
- **unique**: the catalog decides per command path whether config guard, plugin load, path fixup and network proxy run before dispatch — e.g. `setup`, `qa`, `config get`, `gateway status` deliberately skip config/state work (`src/cli/command-catalog.ts:44` onward).
- **global flags**: `--dev`, `--profile <name>`, `--container <name>`, `--log-level`, `--no-color`, `--update`, `-V/--version` — `docs/cli/index.md`, "Global flags".
- **output contract**: `--json` reserves stdout for one JSON document; failures emit `{"ok":false,"error":{"type":"cli_error","message":…}}` — `docs/cli/index.md`, "JSON failures".
- **palette**: lobster palette, source of truth `packages/terminal-core/src/palette.ts` (cited by `docs/cli/index.md`, "Color palette").

AxCode: yes — `packages/cli` is the direct analogue (command dispatch, JSON output, TUI launch). Comparable in kind; much smaller surface.

### 3.2 TUI

- **name**: `openclaw` bare, `openclaw tui`, aliases `chat` / `terminal` (= `tui --local`)
- **purpose**: terminal chat client attached to the Gateway, or an embedded local runtime.
- **paths**: `src/cli/tui-cli.ts`, `src/cli/tui-cli-options.ts`; implementation `src/tui/` (`embedded-runtime.ts`, `embedded-backend.ts`, `tui-backend.ts`, `embedded-chat-projection.ts`, `gateway-chat.ts`, `tui-autocomplete.ts`, `osc8-hyperlinks.ts`, `tui-activity-status.ts`).
- **reach**: `openclaw` with no subcommand ("Run `openclaw` for the TUI" — `docs/start/getting-started.md`), or `openclaw tui`; `docs/cli/tui.md`.
- **unique**: two backends (Gateway chat vs embedded local run), local queue/steering, in-terminal image loading, OSC-8 links.
- AxCode: yes — `packages/cli` ships an interactive TUI. Comparable.

### 3.3 Control UI (web app)

- **name**: Control UI
- **purpose**: browser app to chat, manage sessions, agents, channels, plugins, skills, devices and settings; also hosts dashboards, portals, Workboard and Talk.
- **paths**: Solid app in `ui/` (`ui/index.html`, `ui/src/app`, `ui/src/pages`, `ui/src/features`); served by the Gateway from `dist/control-ui` (`docs/web/control-ui/asset-delivery.md`), resolver `src/gateway/server-control-ui-root.ts`, HTTP surface `src/gateway/server-http.ts`. Feature/RPC map: `docs/web/control-ui/feature-reference.md`.
- **reach**: `openclaw dashboard` opens it; otherwise the Gateway URL. Settings tree: Ask OpenClaw → Preferences → Connections → Agents & Tools → Privacy & security → System (`docs/web/control-ui/feature-reference.md`, "Config").
- **unique** (all from `docs/web/control-ui/feature-reference.md` unless noted):
  - Chat with live tool cards — shell output, inline diffs with `+added -removed`, collapsed counts like "13 commands · 6 reads · 9 edits".
  - Browser realtime **Talk**: WebRTC or Gateway relay; provider credentials stay on the Gateway (`talk.session.create`, `talk.session.appendAudio`, `talk.client.steer`); camera selection in Settings.
  - Sessions page at `/sessions` with Projects and Worktrees tabs, snooze/wake, fork, unread dots, per-session model/effort/speed overrides (`sessions.patch`).
  - Memory tab: dreaming status, Dream Diary, Import Memory (`/memory-import`), Memory Wiki sub-tabs when the plugin is on.
  - Automations: Active / Paused / History / Needs attention, per-run history, "Not delivered" states (`cron.*`).
  - Plugins store + inventory, Skills browser by ClawHub category, Devices inventory with pairing approval and mobile setup codes, Exec approvals with 30-day history.
  - GitHub issue/PR chips and hover cards with warmed public metadata.
  - Portals — live preview of an app an agent is running (`GLOSSARY.md:17`).
  - Labs page for experimental features (`GLOSSARY.md:18`).
- AxCode: partial — AxCode ships a Solid renderer in `packages/app` behind Electron (`packages/desktop`), but no browser-served control plane with channels/devices/approvals. Next: partial.

### 3.4 macOS app (menu bar companion)

- **name**: OpenClaw.app
- **purpose**: native tray companion: macOS permission prompts, notifications, WebChat, voice input, hosted-widget panel, Mac-hosted node tools such as `system.run`; can run in node mode.
- **paths**: `apps/macos/` (SwiftPM: `Sources/OpenClaw`, `Sources/OpenClawIPC`, `Sources/OpenClawDiscovery`, `Sources/OpenClawMacCLI`, `Sources/OpenClawCameraPTZNative`; `Packaging/`, `Icon.icon/`); docs `docs/platforms/macos.md`.
- **reach**: release downloads / appcast (`appcast.xml`, `appcast-arm64.xml`, `appcast-x86_64.xml`); requires macOS 26.2+.
- **unique**: Quick Chat composer on ⌥Space; native full-screen Dashboard; runs the CLI node-host runtime internally and stays the sole node identity (`docs/nodes/index.md:17-21`).
- AxCode: none.

### 3.5 iOS app (node)

- **name**: OpenClaw for iPhone/iPad (App Store `id6780396132`)
- **purpose**: companion node plus chat client.
- **paths**: `apps/ios/` (`Sources/OpenClawApp.swift`, `RootTabs.swift`, feature dirs `Chat`, `Camera`, `Voice`, `Location`, `Health`, `Push`, `Model`, `Gateway`, `Node`, `Onboarding`, `Settings`, `Usage`; `WatchApp`, `ShareExtension`, `ActivityWidget`, `LiveActivity`); shared kit `apps/shared/OpenClawKit`; docs `docs/platforms/ios.md`.
- **reach**: App Store, or build from source.
- **unique**: durable per-gateway outbox (50 messages, 48 h expiry, backoff, "May not have sent" state); read-only offline cache of ~50 recent sessions plus pins; long-press Send to flip between Queue and Steer; Siri/Shortcuts live voice; Apple Watch app and standalone Watch voice node; opt-in Health summaries; read-only workspace browsing (`docs/platforms/ios.md`, "What it does").
- AxCode: none.

### 3.6 Android app (node)

- **name**: OpenClaw for Android (`ai.openclaw.app`)
- **purpose**: companion node — pairing, connection recovery, chat, voice, device commands.
- **paths**: `apps/android/` (`app`, `wear`, `wear-shared`, `benchmark`, `release-validation`); docs `docs/platforms/android.md`.
- **reach**: Google Play, or a signed APK on selected GitHub Releases (with checksum verification).
- **unique**: "Settings → OpenClaw" dedicated Gateway-settings chat with masked secret input and restart-on-error; Threads → Automations view filter; sidebar attention markers for pending answers/approvals; wearable module; can mirror/control an Android device from a remote Mac (per doc `read_when`).
- AxCode: none.

### 3.7 Desktop app for Linux/Windows (Tauri)

- **name**: OpenClaw-Tauri
- **purpose**: cross-platform desktop shell over a local or remote Gateway.
- **paths**: `apps/linux/` (`src-tauri`, `ui`, `README.md`); docs `docs/platforms/linux.md`, `docs/platforms/windows.md`.
- **reach**: built from `apps/linux`; tray-resident.
- **unique**: discovers nearby Gateways over Bonjour, installs the CLI when local setup needs it, delegates service management to `openclaw gateway`, opens the selected Gateway's Control UI, embeds per-conversation browser tabs with snapshot/inspect/save, Quick Chat, Manage Gateways (`apps/linux/README.md:3-20`). On macOS it installs beside the native app as "OpenClaw-Tauri".
- AxCode: partial — Electron + Solid desktop exists (`packages/desktop`, `packages/app`). Comparable in role; no gateway discovery or multi-gateway switching.

### 3.8 Windows Hub (separate native app)

- **name**: Windows Hub (`OpenClawCompanion-Setup-x64.exe` / `-arm64.exe`)
- **purpose**: recommended Windows desktop app: setup, tray status, chat, Command Center diagnostics, Windows node capabilities.
- **paths**: external repo `openclaw/openclaw-windows-node`; documented in `docs/platforms/windows.md`.
- **reach**: signed installers from that repo's releases; installs without admin rights.
- **unique**: setup installs a local Gateway natively on Windows when possible, else in an app-owned WSL distro; publishes independently of the CLI/Gateway.
- AxCode: none.

### 3.9 Voice-first daemon — swabble

- **name**: swabble
- **purpose**: local wake-word hook daemon (macOS 26, SpeechAnalyzer + SpeechTranscriber); runs a command on wake word.
- **paths**: `apps/swabble/README.md` (Swift 6.2; `SwabbleKit` shared with iOS/macOS).
- **reach**: `swift run swabble setup` then `swift run swabble serve`; config `~/.config/swabble/config.json`.
- **unique**: fully on-device, default wake word `clawd` (alias `claude`), `--no-wake` bypass, hook commands with prefix/env/cooldown/min_chars/timeout, TXT or SRT transcription.
- AxCode: none.

### 3.10 Chat channels (largest surface)

- **name**: channels — one plugin per messaging platform.
- **purpose**: bring the assistant into apps people already use.
- **paths**: core channel runtime `src/channels/`; per-channel plugins `extensions/<id>/` (~215 extension directories present); catalog `docs/channels/index.md` (generated "official channel catalog"); docs per channel under `docs/channels/*.md`.
- **reach**: `openclaw channels add --channel <id> --token …`, or `openclaw onboard`, or Control UI channel cards; QR login via `openclaw qr`.
- **documented channels** (`docs/channels/*.md`): Discord, Slack (+ `slack-huddles`), Telegram, WhatsApp, Signal, iMessage (BlueBubbles or native imsg), Google Chat, Microsoft Teams, Matrix, Mattermost, Nextcloud Talk, Feishu, IRC, LINE, Nostr, SMS, Twitch, X, Zalo, Zalo User, WeChat, WeCom, QQ bot, Tlon, Buzz, ClickClack, Synology Chat, Raft, Reef, A2A, QA channel.
- **bundled vs plugin**: entries are labelled "bundled plugin", "official plugin" (install with `openclaw plugins install @openclaw/<id>`) or "external plugin" — `docs/channels/index.md`.
- **channel-level product features**: access groups, group messages, broadcast groups, ambient room events, bot-loop protection, location sharing, DM pairing, channel routing — `docs/channels/*.md`.
- **unique**: per-agent routing bindings (`--bind telegram:*` / `telegram:<account>`), member/role/sticker/thread message actions, Discord activities and realtime voice, Slack huddles.
- AxCode: none. AxCode's surface is editor/terminal only.

---

## 4. Every mode of running

| Mode | What it is for | How you reach it | Source |
|---|---|---|---|
| **Local Gateway (foreground)** | laptop/personal use; logs to stdout | `openclaw gateway` | `docs/concepts/architecture.md:120` |
| **Gateway as a service** | always-on with supervision | `openclaw gateway install|start|stop|restart`; wizard `openclaw onboard --install-daemon`; legacy alias `openclaw daemon` | `docs/platforms/index.md`, "Gateway service install (CLI)" |
| **Service targets** | platform-correct supervision | macOS LaunchAgent `ai.openclaw.gateway` (`ai.openclaw.<profile>`); Linux/WSL2 systemd user unit `openclaw-gateway[-<profile>].service`; Windows Scheduled Task plus Startup-folder fallback | `docs/platforms/index.md` |
| **Remote Gateway** | client machine ≠ Gateway machine | point at `OPENCLAW_GATEWAY_URL` or `--url`; SSH tunnel `ssh -N -L 18789:127.0.0.1:18789 user@host` | `docs/concepts/architecture.md:110-118` |
| **Tailscale / tailnet** | remote access without opening a port | `gateway.auth.allowTailscale: true` + Tailscale Serve | `docs/concepts/architecture.md:73-75` |
| **Multiplayer / shared claw** | one Gateway, many trusted people, shared sessions + roles | configuration only; roles under `gateway.roles.definitions` | `docs/start/multiplayer.md` |
| **Multi-device** | several clients and nodes on one Gateway | pair each; `openclaw devices`, `openclaw nodes` | `docs/cli/devices.md`, `docs/nodes/index.md` |
| **Node host (headless)** | machine that only contributes capabilities | `openclaw node run`, `openclaw node install`; or macOS app node mode | `docs/nodes/node-host.md` |
| **Worker / cloud device** | run agent work on a disposable remote machine | `openclaw worker`; "cloud device" in `GLOSSARY.md:69`; Labs "Cloud Worker Desktop" | `docs/cli/worker.md`, `src/worker/` |
| **Docker** | container deployment | `Dockerfile`, `docker-compose.yml`, `docker-entrypoint.mjs`; global `--container <name>` | repo root |
| **Fly.io** | hosted Gateway with volume + HTTPS | `fly.toml` (`node dist/index.js gateway --allow-unconfigured --port 3000 --bind lan`); hardened `deploy/fly.private.toml` | `docs/install/fly.md`, `fly.toml` |
| **Render** | managed web service | `render.yaml` | repo root |
| **Other hosts** | VPS, Azure, GCP, Hetzner, exe.dev, Daytona, EasyRunner (Podman + Caddy) | documented targets | `docs/platforms/index.md`, "VPS and hosting" |
| **Standalone runtime profile** | run without the managed service layout | `standalone-runtime-profile.mjs`, `docs/concepts/runtime-profiles.md` | repo root |
| **Sandboxed tool execution** | confine what agent tools touch | `openclaw sandbox list|recreate|explain`; `docs/gateway/sandboxing/` | `docs/cli/sandbox.md` |
| **Repo-managed worktrees** | isolated checkouts per session | Worktree option; `openclaw worktrees list|create|remove|restore|gc` | `docs/concepts/managed-worktrees.md` |

- "One Gateway per host. It is the only place that opens a WhatsApp session." — `docs/concepts/architecture.md:16`
- Node vs Bun: Node is "the primary, default, and recommended runtime"; Bun 1.4.4+ is an explicit opt-in — `docs/platforms/index.md:9-11`.
- A shared Gateway is one trust domain; mutually untrusted users need separate Gateways — `docs/start/multiplayer.md`, "One trust boundary".

AxCode: partial — local server plus desktop shell exist; no service installation, no remote-gateway mode, no docker/fly deployment path, no node/worker/cloud-device placement. Next: none for most rows.

---

## 5. The command surface

Index table: `docs/cli/index.md`, "Command pages". Full tree: same file, "Full command tree" accordion. 70 per-command pages exist under `docs/cli/`.

### 5.1 Setup and onboarding
`openclaw` (bare → TUI) · `setup` (baseline config + workspace; `--baseline` skips the guided flow) · `onboard` (guided wizard, `--install-daemon`) · `configure` (targeted re-config: model auth, gateway, channels, plugins, skills) · `config get|set|patch|unset|file|schema|validate` · `completion` · `doctor` (+ `--fix`) · `dashboard`
Sources: `docs/cli/index.md`, `docs/cli/setup.md`, `docs/cli/onboard.md`, `docs/cli/configure.md`, `docs/cli/config.md`, `docs/cli/doctor.md`.

### 5.2 Reset, backup, migration
`backup create|verify|restore|sqlite …|git …` · `database prepare-state|port|preflight|preflight-agent|verify-preservation|ownership` · `migrate list|plan <provider>|apply <provider>` · `storage list|init|test` · `reset` · `uninstall` · `update [wizard|status|repair]` — `docs/cli/index.md`.

### 5.3 Messaging and agents
`message send|broadcast|poll|react|reactions|read|edit|delete|pin|unpin|pins|permissions|search|thread|emoji|sticker|role|channel|member|voice|event|timeout|kick|ban` · `agent` (one-shot run) · `agents list|add|delete|bindings|bind|unbind|set-identity|render-blobster|team create` · `templates create|draft|validate|dev|build|inspect|add <source>|release <agent-id>` · `attach` · `acp` · `mcp serve|list|show|set|unset`
Sources: `docs/cli/index.md`, `docs/cli/agents.md`, `docs/cli/message.md`, `docs/cli/templates.md`, `docs/cli/mcp.md`, `docs/cli/acp.md`.

### 5.4 Health and sessions
`status` · `health` · `triage` · `sessions [cleanup]` · `resume` · `audit` · `tasks list|audit|maintenance|show|notify|cancel|flow list|show|cancel` — `docs/cli/index.md`, `docs/cli/status.md`, `docs/cli/sessions.md`.

### 5.5 Gateway and logs
`gateway call|usage-cost|health|stability|diagnostics export|status|probe|discover|install|uninstall|start|stop|restart|run` · `logs` · `system event|heartbeat last|enable|disable|presence`
Sources: `docs/cli/gateway.md`, `docs/cli/logs.md`, `docs/cli/system.md`.
Extra paths present in the startup catalog and not in the docs table: `gateway auth-token`, `gateway recover-lock`, `gateway suspend`, `gateway resume` — `src/cli/command-catalog.ts` (entries around lines 236-300).

### 5.6 Models and inference
`models list|status|set|set-image|aliases list|add|remove|fallbacks …|image-fallbacks …|scan|auth list|add|login|setup-token|paste-token|paste-api-key|login-github-copilot|auth order get|set|clear` · `promos list|claim <slug>` · `infer` (alias `capability`) with `model run|list|inspect|providers|auth …`, `image generate|edit|describe|describe-many|providers`, `audio transcribe|providers`, `tts convert|voices|personas|providers|status|enable|disable|set-provider|set-persona`, `video generate|describe|providers`, `web search|fetch|providers`, `embedding create|providers` · `memory status|index|search` · `wiki status|doctor|init|compile|lint|ingest|okf|search|get|apply|bridge|unsafe-local|chatgpt|obsidian`
Sources: `docs/cli/models.md`, `docs/cli/infer.md`, `docs/cli/memory.md`, `docs/cli/wiki.md`.

### 5.7 Network, nodes, devices, pairing
`connect` · `directory self|peers list|groups list|members` · `nodes status|describe|list|pending|approve|reject|rename|invoke|notify|push|canvas present|hide|navigate|camera list|snap|clip|screen record|location get` · `node run|status|install|uninstall|stop|restart` · `worker` · `id status|rebind|publish` · `pair` · `pairing` · `qr` · `devices list|remove|clear|approve|reject|rotate|revoke` · `users list|link-email|merge` · `channels list|status|capabilities|resolve|logs|dead-letters list|resubmit|add|remove|login|logout` · `dns`
Sources: `docs/cli/index.md`, `docs/cli/nodes.md`, `docs/cli/node.md`, `docs/cli/devices.md`, `docs/cli/users.md`, `docs/cli/id.md`, `docs/cli/channels.md`, `docs/cli/connect.md`, `docs/cli/dns.md`.

### 5.8 Runtime, sandbox, approvals, worktrees
`approvals get|set|allowlist add|remove` · `exec-policy show|preset|set` · `sandbox list|recreate|explain` · `tui` · `browser status|start|stop|reset-profile|…` · `worktrees list|create|remove|restore|gc`
Sources: `docs/cli/index.md`, `docs/cli/approvals.md`, `docs/cli/sandbox.md`, `docs/cli/tui.md`, `docs/cli/browser.md`.

### 5.9 Automation
`cron` (alias `automations`) `status|list|get|show|add|create|edit|rm|enable|disable|runs|run|scratch` · `hooks [list|info|check|enable|disable|install|update]` · `webhooks gmail setup|run` · `transcripts list|show|path`
Sources: `docs/cli/cron.md`, `docs/cli/hooks.md`, `docs/cli/webhooks.md`, `docs/cli/transcripts.md`.

### 5.10 Security, secrets, plugins, skills, proxy
`security audit` · `secrets reload|store|audit|configure|apply` · `skills search|install|update|verify|workshop list|changes|show|archive|restore|list|info|check` · `plugins list|search|inspect|install|uninstall|update|enable|disable|doctor|build|validate|pack|init|registry|marketplace list|entries|refresh` · `proxy`
Sources: `docs/cli/index.md`, `docs/cli/security.md`, `docs/cli/secrets.md`, `docs/cli/skills.md`, `docs/cli/plugins.md`, `docs/cli/proxy.md`.

### 5.11 Discovery, docs, legacy and plugin-provided
`docs` · `path resolve|find|set|validate|emit` · `policy` · `voicecall` · `workboard list|create|show|dispatch` · `file-transfer` — the last group are plugin-provided and appear only "if installed" (`docs/cli/index.md`). Legacy: `daemon` (gateway service) and the `clawbot` namespace.

### 5.12 Slash commands and chat commands

- Only text that starts with `/` is a command; prose containing slashes is untouched. Bash is `! <cmd>` with `/bash <cmd>` as an alias, run on the Gateway host or the session sandbox — `docs/tools/slash-commands.md` (intro).
- Three kinds — **commands** (standalone `/…`, must be the whole message), **directives** (`/think`, `/fast`, `/verbose`, `/trace`, `/reasoning`, `/elevated`, `/exec`, `/model`, `/queue`), **inline shortcuts** (`/help`, `/commands`, `/status`, `/whoami`) — `docs/tools/slash-commands.md`, "Three command types".
- Directive persistence: directive-only messages persist to the session and are acknowledged in history; directives with task text act as inline hints and do not persist, except model selection; `/exec security=/ask=/host=/node=` placement and security options have their own rules — same file, "Directive behavior details".
- Authorization via `commands.allowFrom`, otherwise sender authorization rules — same file.
- Also seen in product copy: `/steer` (iOS/Android alternates), `/reasoning on|off`, `/session`, `/acp …`, `/memory-import` (Control UI), `/openclaw` rescue (`docs/cli/AGENTS.md`).
- AxCode: partial — AxCode has slash commands in its TUI/session flow. Syntax, directive set and authorization model differ; nothing above should be assumed for AxCode without reading `packages/core`.

---

## 6. Automations, scheduling, triggers, webhooks, background jobs

Decision guide: schedule → Automations; multi-step orchestration → Lobster flows; react to lifecycle events → Hooks; persistent instructions → Standing Orders — `docs/automation/index.md` (flowchart + recommendation table).

| Surface | Purpose | Path / reach |
|---|---|---|
| **Automations (cron)** | "OpenClaw's built-in scheduler for all recurring and one-shot work, including periodic monitors. The scheduler persists jobs, wakes the agent at the right time, and can deliver output to a chat channel or webhook endpoint." | `docs/automation/index.md:58`; CLI `openclaw automations` / `openclaw cron`, `docs/cli/cron.md` |
| **One-shot reminders** | single precise run | `--at` flag, `docs/automation/index.md` table |
| **Scratch checklists** | small per-run checklist; `NO_REPLY` when nothing needs attention | `openclaw automations scratch`, `docs/cli/cron.md` |
| **Quiet hours / idle gates** | `activeHours`, `idleOnly` | `docs/automation/index.md`, "Periodic monitoring" |
| **Internal hooks** | handlers for command, message, session and Gateway events (`HOOK.md`) | `openclaw hooks`, `docs/cli/hooks.md`, `docs/automation/hooks.md` |
| **Plugin hooks** | typed `api.on(...)` interception inside the Gateway | `docs/plugins/hooks/` |
| **Inbound webhooks** | authenticated HTTP ingress that starts an agent | `docs/automation/cron-jobs.md#webhooks`; `src/gateway/server-http.ts`, `src/hooks/` |
| **Gmail Pub/Sub** | email as a trigger; auto-starts with `hooks.enabled=true` | `openclaw webhooks gmail setup|run`, `docs/cli/webhooks.md` |
| **IMAP** | sender-gated isolated reader sessions | `docs/automation/imap.md`, `extensions/imap` |
| **MCP events** | trigger from MCP server events | `docs/automation/mcp-events.md`, `extensions/mcp-events` |
| **Standing orders** | persistent instructions injected into every session | `docs/automation/standing-orders.md`, `docs/concepts/standing-intents.md` |
| **Heartbeat** | periodic liveness/health tick; inspect via `openclaw system heartbeat last|enable|disable` | `docs/cli/system.md`; `TICK_INTERVAL_MS = 30_000` and `HEALTH_REFRESH_INTERVAL_MS = 60_000` in `src/gateway/server-constants.ts`; monitor migration `docs/gateway/heartbeat.md` |
| **Dreaming** | background memory review — "keeps what is worth remembering long term" (`GLOSSARY.md:110`) | `src/gateway/server-cron-memory-dreaming-jobs.ts`; Control UI Memory tab |
| **Lobster flows** | multi-step flow orchestration | `src/flows/`, `extensions/lobster` |
| **Subagents** | delegated background runs with their own transcripts | `docs/tools/subagents/`, `src/agents/` |
| **Workboard** | board of work items with dispatch | `openclaw workboard list|create|show|dispatch`, `packages/workboard-contract` |

- Scheduler contract: one `GatewayScheduler` per Gateway; durable deadlines reconstructed at startup; late wakes dispatch each due registration once; missed ticks coalesced; `beginClose()` closes admission, `stop()` joins running work — `docs/concepts/architecture.md`, "Timed work and shutdown".
- Automation mutations require `operator.admin` and a running Gateway — `docs/cli/cron.md` note.
- AxCode: none — no cron, hooks, webhook ingress or heartbeat product surface. Background tool execution exists, but nothing user-schedulable.

---

## 7. Remote and mobile control: pairing, tokens, permissions

### 7.1 Pairing flows
- **DM pairing** — approve a person to DM an agent: `openclaw pairing approve <channel> <code>` (`README.md`, "Security"); docs `docs/channels/pairing.md`; implementation `src/cli/pairing-cli.ts`, `src/pairing/`.
- **Device pairing** — approve a device or browser with scopes: `openclaw devices approve|reject|rotate|revoke|list|remove|clear` (`docs/cli/devices.md`, `src/cli/devices-cli.ts`); Gateway routes `device.pair.*` and `node.pair.*` (`docs/web/control-ui/feature-reference.md`, "Devices").
- **Node pairing** — approve a node and its command surface: `openclaw nodes pending|approve|reject|rename` (`docs/nodes/pairing-and-status.md`, `docs/cli/nodes.md`).
- **Mobile setup codes** — created from the Devices card in Control UI.
- **Rules**: direct loopback may auto-approve; tailnet and LAN connects (including same-host tailnet binds) still need explicit approval; every connect signs a `connect.challenge` nonce, signature payload v3 binds platform and deviceFamily, and metadata changes force repair pairing — `docs/concepts/architecture.md:84-96`.
- **`openclaw pair`** and **`openclaw qr`** exist as their own commands (`docs/cli/pair.md`, `docs/cli/qr.md`, `src/cli/pair-cli.ts`, `src/cli/qr-cli.ts`).

### 7.2 Tokens and identity
- **Gateway secret** — one token or password used by browsers and apps (`GLOSSARY.md:65`). `gateway.auth.mode` selects token vs password; `gateway.auth.mode: "none"` is private-ingress only — `docs/concepts/architecture.md:68-71`.
- **Device tokens** — issued on pairing approval, rotatable and revocable (`device.pair.*`).
- **OpenClaw ID** — optional sign-in service that lets you open your OpenClaw from other devices and invite people without opening a port (`GLOSSARY.md:61`); CLI `openclaw id status|rebind|publish` (`docs/cli/id.md`, `src/cli/id-cli.ts`, `packages/openclaw-id-protocol`).
- **Recovery kit** — file saved when remote access is turned on; needed to get back in if every approved device is lost (`GLOSSARY.md:62`).
- **Shared connection** — a connection using the shared Gateway secret rather than a personal sign-in (`GLOSSARY.md:52`).

### 7.3 Permissions and roles
- Agent permission modes: Read only / Ask me / Auto-review / Full access (`GLOSSARY.md:53`); "Full access" is the agent mode, "Admin access" is a device setup level — kept explicitly distinct (`GLOSSARY.md:47,55`).
- Roles: admin, Teammate (formerly Operator), guest, creator, owner, automation owner, Claw owner (`GLOSSARY.md:44-52`); configured under `gateway.roles.definitions` (`docs/start/multiplayer.md`).
- Approvals: `openclaw approvals get|set|allowlist add|remove`, `openclaw exec-policy show|preset|set`; Control UI Approvals page keeps 30-day resolved history with resolver attribution.
- Public sharing: "Making a session readable by anyone with its public link, without signing in" (`GLOSSARY.md:54`).
- AxCode: none — no device pairing, token/role model, or public session sharing beyond local permission prompts.

---

## 8. Voice, media, attachments, files

### 8.1 Voice

| Feature | What it does | Path / reach |
|---|---|---|
| **Talk** | realtime spoken conversation; browser WebRTC, Gateway-relayed provider sockets, Google Live one-use token | `GLOSSARY.md:112`; `ui/src/pages/talk.tsx`, `talk-page.tsx`, `talk-transcription.tsx`; Settings → Talk; `docs/nodes/talk.md` |
| **Voice wake** | wake-word capture on a node | `docs/nodes/voicewake.md`, `docs/platforms/mac/voicewake` |
| **swabble** | macOS on-device wake word `clawd` → run a command | `apps/swabble/README.md` |
| **TTS** | `openclaw infer tts convert|voices|personas|providers|status|enable|disable|set-provider|set-persona` | `docs/cli/infer.md`, `src/tts/`, `extensions/elevenlabs`, `apps/macos-mlx-tts` |
| **Dictation / transcription** | speech→text in the composer and for transcripts | `src/realtime-transcription/`, `ui/src/pages/chat-composer-microphone*` |
| **voicecall plugin** | phone-call voice surface | `openclaw voicecall` (if installed), `docs/plugins/voice-call/` |
| **Node audio** | capture, voice notes, playback on paired devices | `docs/nodes/audio.md`, `docs/nodes/media-playback.md` |

### 8.2 Media generation and understanding
- CLI: `openclaw infer image generate|edit|describe|describe-many`, `audio transcribe`, `video generate|describe`, `web search|fetch`, `embedding create`, `model run` — `docs/cli/infer.md`.
- Core dirs: `src/image-generation/`, `src/video-generation/`, `src/music-generation/`, `src/media-generation/`, `src/media-understanding/`, `src/link-understanding/`.
- Packages: `packages/media-core`, `packages/media-generation-core`, `packages/media-understanding-common`.
- Provider plugins in `extensions/`: fal, runway, pixverse, comfy, kie, elevenlabs, deepgram, azure-speech, fish-audio-speech, senseaudio, inworld, gradium, onnx, and more.

### 8.3 Attachments and files
- Chat attachments in Control UI with preprocessing workers: `ui/src/pages/chat-attachment-*`, `chat-attachment-image.worker.ts`, `chat-attachment-video.worker.ts`, `chat-attachment-download.ts`.
- Gateway media and artifacts: `src/gateway/artifacts-*.ts`, `src/gateway/assistant-media-*`, `src/media/`; assistant images render through short-lived artifact URLs (`docs/platforms/macos.md`).
- **File Transfer plugin**: directory listing, fetch and write plus terminal uploads — `openclaw file-transfer`, `docs/nodes/file-transfers.md`, `extensions/file-transfer`.
- Node workspace transfer and read-only workspace browsing on iOS — `docs/platforms/ios.md`, `docs/nodes/file-transfers.md`.
- Canvas and media playback on nodes — `src/canvas/`, `extensions/canvas`, `docs/nodes/media-playback.md`.
- AxCode: partial — AxCode handles file/image attachments in session UX and has an image tool path. No nodes, no Talk, no TTS personas. Next: none for voice.

---

## 9. Onboarding and setup flows

| Flow | Purpose | Path / reach |
|---|---|---|
| **Installer scripts** | provision Node and install | `curl -fsSL https://openclaw.ai/install.sh \| bash`; `iwr -useb https://openclaw.ai/install.ps1 \| iex` — `README.md`, "Install" |
| **npm package** | managed-Node install | `npm install -g openclaw@latest --allow-scripts=openclaw` — `README.md` |
| **Wizard** | guided onboarding: verify inference first, then Gateway, workspace, channels, skills, health | `openclaw onboard [--install-daemon]`; `docs/start/wizard.md`, `docs/start/onboarding.md`; `src/wizard/`; UI `ui/src/pages/wizard-*` |
| **Quick start** | single prompt when a Claude Code/Codex login or API key already exists; verifies with a real completion, then offers a background service | `docs/start/getting-started.md`, "Try it in one command" |
| **Baseline setup** | config + workspace without the guided walk | `openclaw setup --baseline` — `docs/cli/index.md` |
| **Guided configure** | change one part of an existing setup | `openclaw configure` — `docs/cli/configure.md` |
| **Channel onboarding** | add an account after the baseline exists | `openclaw channels add`; guided with no flags, direct path with flags — `docs/cli/index.md` |
| **Doctor** | detect and repair config, state and migrations | `openclaw doctor [--fix]`; `docs/gateway/doctor/`, `docs/gateway/doctor/config-migrations.md` |
| **In-product onboarding** | first-run wizard inside the Control UI | `ui/src/pages/setup.tsx`, `wizard-runner.ts`, `wizard-view-solid.tsx` |
| **Telemetry choice** | anonymous feature stats opt-in, default off; update checks on by default, opt out with `update.checkOnStart: false` or `OPENCLAW_NO_AUTO_UPDATE=1` | `README.md`, "Update checks and telemetry"; `VISION.md`, "Security" |
| **Localization** | CLI and app text translated; commands, identifiers and protocol values unchanged | `VISION.md`, "Localization"; `docs/.i18n/`, `apps/.i18n/` |
| **AxCode** | partial — first-run auth/model setup exists in CLI and desktop; no installer script, no doctor, no channel wizard | — |

---

## 10. Marketplace / install / extension surface (user's point of view)

| Surface | What the user does | Path / reach |
|---|---|---|
| **ClawHub** | public catalog of skills, plugins and Templates; discovery, official publisher status, provenance, security review | `GLOSSARY.md:104`; `clawhub.ai` (named in `README.md`, `VISION.md`) |
| **Plugins CLI** | `openclaw plugins search|install|uninstall|update|enable|disable|inspect|doctor|marketplace list|entries|refresh` | `docs/cli/plugins.md`, `src/cli/plugins-cli.ts` |
| **Plugin marketplace feed** | curated store feed, readable offline | `src/cli/plugins-marketplace-list-command.ts` |
| **Skills CLI** | `openclaw skills search|install|update|verify|list|info|check|workshop`; install from ClawHub, Git or a local directory | `docs/cli/skills.md` |
| **Skill Workshop** | review, edit and undo skills an agent learned from its work | `GLOSSARY.md:102`; `docs/tools/skill-workshop/`; `ui/src/pages/skill-workshop-page.tsx` |
| **Templates** | add a ready-made agent (instructions, workspace files, skills, plugins, MCP servers, automations); "Add is a one-way action" | `GLOSSARY.md:41`; `docs/cli/templates.md`; `openclaw templates add @publisher/slug` |
| **Control UI catalog pages** | browse plugin store, skills by category, Templates under Customize → Templates | `docs/web/control-ui/feature-reference.md`; `ui/src/pages/plugins-*.tsx`, `templates-catalog-*.tsx` |
| **MCP servers** | add outside tool providers; Control UI edits `mcp.servers`; `openclaw mcp serve|list|show|set|unset` | `docs/cli/mcp.md`, `src/mcp/`, `extensions/mcp-relay` |
| **Plugin SDK** | author plugins against a versioned SDK | `packages/plugin-sdk`, `src/plugin-sdk/`, `docs/plugins/sdk-overview/` |
| **Bundled extension set** | ~215 plugin directories ship in-repo (channels, providers, tools, memory, diagnostics) | `extensions/` |

- Two plugin styles are a product distinction: **code plugins** (runtime hooks, providers, channels, tools) and **bundle-style plugins** (skills, MCP servers, related config), with bundle-style preferred where it can express the capability — `VISION.md`, "Plugins & Memory".
- Install policy warnings require explicit acknowledgement — `src/cli/install-policy-warning-acknowledgement.ts`.
- Memory is a single-slot plugin category: only one memory plugin active at a time — `VISION.md`.
- AxCode: partial — AxCode has agent/skill/plugin configuration and local install paths, but no public hosted catalog equivalent to ClawHub. Next: none known.

---

## 11. Not present / explicitly out of scope

- No paid tier, hosted service, or token — `README.md:35`.
- No long-lived config-key compatibility: runtime reads the current schema only; old shapes must be repaired by a Doctor migration — `VISION.md`, "Configuration compatibility".
- "What we will not merge (for now)": new core skills that could live on ClawHub, full-doc translation sets, vendor-specific service integrations in core, cloud sandbox providers as plugins (use Crabbox), wrapper channels without a capability or security gap, duplicate MCP/orchestration layers — `VISION.md`.
- Nodes deliberately cannot run the Gateway service or own channel connections — `docs/nodes/index.md:15`.
- Android cannot host the Gateway — `docs/platforms/android.md`, "Support snapshot".
- AxCode: nothing in this report is mapped onto AxCode beyond the four package names in the brief.

---

## Verification and limits

- Read in full: `README.md`, `VISION.md`, `GLOSSARY.md` (whole, 31 KB), `docs/concepts/architecture.md`, `docs/automation/index.md`, `docs/nodes/index.md`, `docs/platforms/index.md`, `docs/channels/index.md`, `docs/tools/slash-commands.md`, `docs/web/control-ui/feature-reference.md`, `docs/cli/index.md` (command tree truncated at `browser`), `docs/install/fly.md` (head), `docs/start/getting-started.md` (head), `docs/start/multiplayer.md` (head), `docs/platforms/{macos,ios,android,windows}.md` (heads), `docs/cli/{cron,hooks,webhooks,plugins,skills,templates}.md` (heads), `apps/linux/README.md`, `apps/swabble/README.md`, `package.json` (head), `src/cli/command-catalog.ts` (first ~300 lines), `src/cli/precomputed-help-commands.ts`.
- Listed but not read: `src/` (77 subdirs), `src/cli` (~1,449 files), `src/gateway` (~1,200 files), `src/tui`, `ui/src/pages` (~2,300 files), `extensions/` (~215 dirs), `packages/` (25 packages), `apps/` (7 dirs), `docs/` (33 subdirs), `taxonomy.yaml` (first ~300 of ~1,400 lines).
- Gaps: the tail of `docs/cli/index.md`'s command tree; `taxonomy.yaml` past the `release` profile; most `docs/gateway/**`; per-channel plugin internals; native app sources beyond directory listings.
- Glossary line numbers and `docs/concepts/architecture.md` line numbers were obtained by direct match and are exact. Where a section is cited instead of a line, the heading is named.
- AxCode comparisons rest only on the package layout in the brief (`packages/{cli,server,core,desktop,app}`); anything beyond "a CLI / server / desktop renderer exists" is marked partial or none rather than asserted.