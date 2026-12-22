# OpenClaw — skills, plugins, agents, commands, marketplaces

Scope: the extension model of `features/openclaw-main` — how instruction packs (SKILL.md), plugin
packages, agent definitions, commands and marketplaces are declared, discovered, precedence-resolved,
injected into model context, installed and configured.

Read-only extraction. Every claim below names the file it came from. Nothing here was executed; no
build, no test run.

**AxCode mapping convention.** Each section ends with a line naming where an equivalent would land in
AxCode (OpenCode fork: TS engine in `opencode-app/packages/{cli,server,core}`, renderer in
`packages/{desktop,app}`). Those mappings are *placement expectations*, not verified AxCode code — the
AxCode tree was not inspected for this report. `none` means no equivalent is known.

---

## 1. Skill format (SKILL.md)

### 1.1 File and directory layout

| What | Value | Source |
| --- | --- | --- |
| File name | `SKILL.md` — exactly this, per skill directory | `src/skills/loading/skill-root-discovery.ts:70` (`path.join(skillDir, "SKILL.md")`) |
| Directory layout | `<root>/<anything>/SKILL.md`, nested up to 6 levels; folder name is organisational only | `src/skills/loading/skill-root-discovery.ts:28` (`MAX_GROUPED_SKILL_SCAN_DEPTH = 6`) |
| Configured-root depth | 2 levels for roots declared in config; 6 for workspace roots | `src/skills/loading/skill-root-discovery.ts:30` (`MAX_CONFIGURED_ROOT_GROUPED_SKILL_SCAN_DEPTH = 2`) |
| Extra files | `SKILL.md` plus supporting scripts/references/assets in the same directory; optional `skill-card.md` ≤256 KiB | `docs/tools/skills.md` ("Path containment") |
| Name resolution | frontmatter `name`, else directory name; the slash command derives from it | `docs/tools/skills.md` (SKILL.md format) |
| Bundled root | `<install>/skills` — beside the compiled binary, else resolved from the package root | `src/skills/loading/bundled-dir.ts:21` |
| Custodian root | `<install>/custodian-skills`, sibling of `skills/`, configured Custodian agent only | `src/skills/loading/workspace-skill-sources.ts:159-166` |

AxCode: `packages/core` skill loader (nearest analogue: OpenCode's skill registry; path unverified).

### 1.2 Frontmatter keys

Parsed by `parseSkillFrontmatter` (`src/skills/loading/frontmatter.ts:26`): YAML first, single-line-only
fallback parser, nested `metadata` blocks flattened to JSON and re-parsed as JSON5 so the block form
`metadata: { "openclaw": … }` works.

| Key | Type | Meaning | Source |
| --- | --- | --- | --- |
| `name` | string | Skill identity and slash-command name | `docs/tools/skills.md` |
| `description` | string | Model-facing trigger text | `docs/tools/skills.md` |
| `homepage` | string (URL) | "Website" link in the macOS Skills UI | `src/skills/loading/frontmatter.ts:131`, `docs/tools/skills.md` |
| `user-invocable` | bool, default `true` | Exposes the skill as a user slash command | `src/skills/loading/frontmatter.ts:153` |
| `disable-model-invocation` | bool, default `false` | Keeps instructions out of the prompt while keeping the slash command | same |
| `command-dispatch` | `"tool"` | Slash command bypasses the model, dispatches straight to a tool | `src/skills/types.ts:75-95` |
| `command-tool` | string | Tool used with `command-dispatch: tool` | same |
| `command-arg-mode` | `"raw"` (default) | Raw arg forwarding; tool receives `{command, commandName, skillName}` | same |
| `metadata.openclaw` | JSON5 object | Eligibility, UX and installer metadata | `src/skills/types.ts:23` |

`metadata.openclaw` fields (`src/skills/types.ts:23-46`):

| Field | Type | Meaning |
| --- | --- | --- |
| `always` | bool | Include whenever `os` matches; bypasses `requires.*` |
| `skillKey` | string | Config key when it differs from the skill name (`skills.entries.<skillKey>`) |
| `primaryEnv` | string | Env var paired with `skills.entries.<key>.apiKey` |
| `emoji` | string | UI glyph |
| `homepage` | string | UI link |
| `os` | `("darwin"\|"macos"\|"linux"\|"win32")[]` | Hard platform filter; `always` cannot override |
| `requires.bins` | string[] | All must exist on PATH |
| `requires.anyBins` | string[] | At least one must exist |
| `requires.env` | string[] | All env vars present (process or config) |
| `requires.config` | string[] | All `openclaw.json` paths truthy |
| `install[]` | `SkillInstallSpec[]` | Dependency installers for the UI |

`SkillInstallSpec` (`src/skills/types.ts:6-22`): `kind: "brew" | "node" | "go" | "uv" | "download"`, plus
`id`, `label`, `bins`, `os`, `formula`, `package`, `module`, `url`, `sha256`, `archive`, `extract`,
`stripComponents`, `targetDir`. Each spec is validated by per-kind regex and dropped when it yields no
target — brew/uv/go/npm/download normalisers in `src/skills/loading/frontmatter.ts:44-129`.

AxCode: `packages/core` skill config schema; `none` for installer specs.

### 1.3 Discovery order and precedence

`resolveWorkspaceSkillSourcePlan` (`src/skills/loading/workspace-skill-sources.ts:102`) appends roots
**low → high**; `mergeSkillRecords` (`src/skills/loading/skill-precedence.ts:106`) writes into a `Map`
keyed by skill name, so the **last writer wins**. The comment at
`src/skills/loading/workspace-skill-roots.ts:57` states the rule: "low-to-high local precedence".

| Append order | Tier | Root | Source label | Code |
| --- | --- | --- | --- | --- |
| 1 (lowest) | extra | `skills.load.extraDirs[]` | `openclaw-extra` | `workspace-skill-sources.ts:136-141` |
| 2 | extra | plugin-declared skill roots | `openclaw-extra` | `workspace-skill-sources.ts:143-155` |
| 3 | bundled | `<install>/skills` | `openclaw-bundled` | `workspace-skill-sources.ts:156-158` |
| 4 | bundled | `<install>/custodian-skills` (Custodian agent only) | `openclaw-custodian` | `workspace-skill-sources.ts:159-166` |
| 5 | workshop | `<state>/agents/<agentId>/agent/<agentSkillsDir>` | `openclaw-workshop` | `workspace-skill-sources.ts:167-175` |
| 6 | managed | `<state-dir>/skills` | `openclaw-managed` | `workspace-skill-sources.ts:176` |
| 7 | personal | `~/.agents/skills` (default state dir only) | `agents-skills-personal` | `workspace-skill-sources.ts:177-182` |
| 8 | workspace | `<workspace>/.agents/skills` | `agents-skills-project` | `workspace-skill-roots.ts:63-69` |
| 9 (highest) | workspace | `<workspace>/skills` | `openclaw-workspace` | `workspace-skill-roots.ts:63-66` |

The same table stated "highest first" is in `docs/tools/skills.md` ("Loading order"). Nuances:

- The **first** declared `extraDirs` root has priority over later ones; plugin roots interleave with a
  decrementing `order` so Agent-Plugin container children can be scanned individually
  (`workspace-skill-sources.ts:143-155`).
- A session with a different execution workspace loads that workspace's `skills/` and
  `.agents/skills/` **after** the whole agent catalog, so they win (`docs/tools/skills.md`).
- Inside one plugin root, a published SDK link breaks name ties; otherwise the last directory in
  discovery order wins (`docs/tools/skills.md`, "Plugins and skills").

**Collision reporting** — `reportSkillPrecedenceCollisions`
(`src/skills/loading/skill-precedence.ts:12`) groups collisions by
(winnerRoot, loserRoot, winnerSource, loserSource), digests the group, and logs once per change as
`"<winner> shadows N skills from <loser> (a, b, c)"`. Identical content hash + name + description +
invocation flag stays silent. Workspace-shadowing-bundled logs at **warn**; the rest at info.

AxCode: `packages/core` source-priority list — same single ordered array plus last-wins map.

### 1.4 Injection into model context (progressive disclosure)

Two stages; instruction bodies never enter the prompt.

1. **Catalog injection.** Eligible skills render into an XML block appended to the system prompt by
   `formatSkillsForPromptCore` (`src/skills/loading/skill-contract.ts:135`):

       The following skills provide specialized instructions for specific tasks.
       Read a skill's file at its listed location when the task matches its description.
       When a skill file references a relative path, resolve it against the skill directory …
       <available_skills>
         <skill>
           <name>…</name>
           <description>…</description>
           <location>…</location>
           <location_note>…</location_note>
         </skill>
       </available_skills>

   Builder: `formatSkillCatalog` (`skill-contract.ts:100-133`); tags at `skill-contract.ts:68`.
2. **Body on demand.** The model reads the `SKILL.md` at `<location>` only when the task matches.
   Locations are `~`-compacted where safe (`src/skills/loading/skill-paths.ts:70-100`) and rewritten per
   session by `projectSkillsPromptCatalog` / `mapSkillsPromptCatalog`
   (`src/skills/loading/skill-prompt-catalog.ts:15-70`), which can drop entries or move them to a
   `workspace-skill://` locator.

**Budget / degradation ladder** (`src/skills/loading/skill-prompt-limits.ts:10-29`):

- `DEFAULT_MAX_SKILLS_IN_PROMPT = 150`, `DEFAULT_MAX_SKILLS_PROMPT_CHARS = 18_000`; per-agent override
  via `skillsLimits`.
- Full format → compact format with truncated descriptions (`COMPACT_DESCRIPTION_MAX_CHARS = 220`) →
  descriptions omitted → fewer skills (`largestFittingValue` binary search) → last resort full format
  without the truncation notice.
- Truncation emits: `⚠️ Skills truncated: included N of M … Run `openclaw skills check` to audit.`
- A second pass, `compactSkillsPromptForContext` (`skill-contract.ts:60`), shrinks only `<description>`
  text to fit `contextTokenBudget / 5` chars, keeping names and locations as an identity floor.

**Snapshot lifecycle.** `SkillSnapshot` (`src/skills/types.ts:118-160`) is taken at session start and
carries `promptFormatVersion`; `WORKSPACE_SKILLS_PROMPT_FORMAT_VERSION = 8` guards cached prompts. A
cached prompt with an unavailable secret owner or a legacy skill identity is **rebuilt**, not filtered
(`src/skills/loading/workspace-skill-prompt.ts:88-150`); `resolveSkillsPrompt` is at line 145.

AxCode: `packages/core` system-prompt assembly plus the read-instructions tool.

### 1.5 Eligibility gating

Three distinct states — inventory, readiness, visibility — documented in `docs/tools/skills.md`
("check separates inventory, readiness, and visibility") and enforced by
`src/skills/loading/config.ts:78` (`BUNDLED_SOURCES`) plus `requires` evaluation.
`always: true` bypasses `requires.*` but never `os`.

Discovery caps (`src/skills/loading/skill-root-discovery.ts:21-30`):
`DEFAULT_MAX_CANDIDATES_PER_ROOT = 300`, `DEFAULT_MAX_SKILLS_LOADED_PER_SOURCE = 200`,
`DEFAULT_MAX_SKILL_FILE_BYTES = 256_000`, raw-entry scans 1 000–10 000 per directory. Overridable at
`skills.limits.{maxCandidatesPerRoot,maxSkillsLoadedPerSource,maxSkillFileBytes}` via
`resolveSkillDiscoveryLimits` (same file, line 47). Walk budget: directory scans = candidates × 6,
raw entries = scanLimit × (candidates + 1). Symlinks are followed at root level;
`skills.load.allowSymlinkTargets` whitelists target roots (`workspace-skill-sources.ts:184-190`).

AxCode: `packages/core` skill materialisation gates.

---

## 2. Bundled skill inventory

51 skills in `skills/` (one `skills/<name>/SKILL.md` each) and 4 in `custodian-skills/`. Descriptions
are the shipped frontmatter `description` values.

### 2.1 `skills/` — bundled with the install

| Skill | Purpose | Source |
| --- | --- | --- |
| 1password | Set up and use 1Password CLI for sign-in, desktop integration, secret injection | `skills/1password/SKILL.md` |
| apple-notes | Create/view/edit/delete/search/move/export Apple Notes via the `memo` CLI | `skills/apple-notes/SKILL.md` |
| apple-reminders | List/add/edit/complete/delete Apple Reminders via `remindctl` | `skills/apple-reminders/SKILL.md` |
| bear-notes | Create, search and manage Bear notes via `grizzly` | `skills/bear-notes/SKILL.md` |
| blogwatcher | Monitor blogs and RSS/Atom feeds for updates | `skills/blogwatcher/SKILL.md` |
| blucli | BluOS CLI (`blu`): discovery, playback, grouping, volume | `skills/blucli/SKILL.md` |
| camsnap | Frames/clips from RTSP/ONVIF cameras and USB PTZ webcams | `skills/camsnap/SKILL.md` |
| clawhub | Find an integration when asked to install/connect an app; search ClawHub plugins, skills and Templates; install, verify, update, uninstall, publish, sync | `skills/clawhub/SKILL.md` |
| coding-agent | Delegate coding to Codex/Claude Code/OpenCode as background workers; opt-in via `skills.entries.coding-agent.enabled` | `skills/coding-agent/SKILL.md` |
| control-ui | Operate and troubleshoot the Control UI: clients, sessions, dashboards, Tailscale Gateways | `skills/control-ui/SKILL.md` |
| create-blobster | Design, render, preview and apply a custom Blobster avatar/icon | `skills/create-blobster/SKILL.md` |
| create-template | Draft a shareable Template (role, plugins, automations) for review | `skills/create-template/SKILL.md` |
| creative-project | Branding, visual identities, logos, posters, illustrations, social assets | `skills/creative-project/SKILL.md` |
| diagram-maker | SVG/HTML or Excalidraw diagrams for concepts, architecture, flows | `skills/diagram-maker/SKILL.md` |
| eightctl | Eight Sleep pods: status, temperature, alarms, schedules | `skills/eightctl/SKILL.md` |
| gemini | Gemini CLI one-shot prompts, summaries, generation, skills, hooks, MCP, Gemma routing | `skills/gemini/SKILL.md` |
| gh-issues | Issue-to-PR fixes and review-feedback fixes with background workers | `skills/gh-issues/SKILL.md` |
| gifgrep | Search GIF providers, download, extract stills/sheets | `skills/gifgrep/SKILL.md` |
| github | GitHub CLI for issues, PRs, CI logs, comments, reviews, releases, `gh api` | `skills/github/SKILL.md` |
| gog | Google Workspace CLI: Gmail, Calendar, Drive, Contacts, Sheets, Docs | `skills/gog/SKILL.md` |
| goplaces | Google Places text search, details, resolve, reviews, scriptable JSON | `skills/goplaces/SKILL.md` |
| healthcheck | Audit/harden OpenClaw hosts: SSH, firewall, updates, exposure, backups, disk encryption | `skills/healthcheck/SKILL.md` |
| himalaya | IMAP/SMTP mail CLI: list, read, search, compose, reply, forward, copy, move, delete | `skills/himalaya/SKILL.md` |
| mcporter | List/configure/authenticate/call/inspect MCP servers and tools over HTTP or stdio | `skills/mcporter/SKILL.md` |
| meme-maker | Meme template search, format suggestions, local or hosted generation | `skills/meme-maker/SKILL.md` |
| model-usage | Summarise CodexBar local cost logs by model for Codex or Claude | `skills/model-usage/SKILL.md` |
| nano-pdf | Edit PDFs with natural-language instructions | `skills/nano-pdf/SKILL.md` |
| node-connect | Diagnose Control UI browser and native Android/iOS/macOS node connection failures | `skills/node-connect/SKILL.md` |
| node-inspect-debugger | Node.js debugging: `node inspect`, breakpoints, CDP, heap and CPU profiles | `skills/node-inspect-debugger/SKILL.md` |
| notion | Notion CLI/API for pages, content, data sources, files, comments, search, raw API | `skills/notion/SKILL.md` |
| obsidian | Obsidian vaults via the official CLI: notes, tasks, links, properties, plugins | `skills/obsidian/SKILL.md` |
| openai-whisper | Local speech-to-text via the Whisper CLI, no API key | `skills/openai-whisper/SKILL.md` |
| openai-whisper-api | OpenAI Audio Transcriptions API via curl (gpt-4o-transcribe, mini, diarize, whisper-1) | `skills/openai-whisper-api/SKILL.md` |
| openhue | Philips Hue lights and scenes via OpenHue CLI | `skills/openhue/SKILL.md` |
| oracle | Second-model review/debug/refactor/design with selected files, dry-run token checks | `skills/oracle/SKILL.md` |
| ordercli | Foodora past and active orders (Deliveroo WIP) | `skills/ordercli/SKILL.md` |
| peekaboo | Capture and automate macOS UI | `skills/peekaboo/SKILL.md` |
| python-debugpy | Python debugging: pdb, `breakpoint()`, post-mortem, debugpy remote attach | `skills/python-debugpy/SKILL.md` |
| sag | ElevenLabs text-to-speech with mac-style `say` UX | `skills/sag/SKILL.md` |
| sherpa-onnx-tts | Offline local TTS via sherpa-onnx | `skills/sherpa-onnx-tts/SKILL.md` |
| skill-creator | Author/review AgentSkills: create, repair, validate, restructure SKILL.md and resources | `skills/skill-creator/SKILL.md` |
| songsee | Spectrograms and feature-panel audio visualisations | `skills/songsee/SKILL.md` |
| sonoscli | Sonos speakers: discover/status/play/volume/group | `skills/sonoscli/SKILL.md` |
| spike | Throwaway prototypes to validate feasibility, compare approaches, report a verdict | `skills/spike/SKILL.md` |
| spotify-player | Terminal Spotify playback/search via `spogo` or `spotify_player` | `skills/spotify-player/SKILL.md` |
| summarize | Summarise/transcribe URLs, videos, podcasts, articles, transcripts, PDFs, local files | `skills/summarize/SKILL.md` |
| things-mac | Things 3 todos, inbox, today, projects, areas, tags | `skills/things-mac/SKILL.md` |
| tmux | tmux sessions/panes for interactive CLIs: capture, send keys, paste, monitor prompts | `skills/tmux/SKILL.md` |
| trello | Trello boards, lists and cards via the REST API | `skills/trello/SKILL.md` |
| visualize | Inline visuals for code/explanations; persistent dashboard widgets via `show_widget` | `skills/visualize/SKILL.md` |
| weather | Weather and forecasts via `web_fetch`, wttr.in curl fallback | `skills/weather/SKILL.md` |
| xurl | `xurl` CLI for authenticated X posts, replies, search, DMs, media upload, raw v2 API | `skills/xurl/SKILL.md` |

`skills/pyproject.toml` ships the validator `skill-creator` uses; per `docs/tools/skills.md` it works
without PyYAML.

User-facing trigger: the model sees name + description inside `<available_skills>` and reads the file
when the task matches; the user can also call the skill as a slash command (`/weather`).

AxCode: `packages/core` bundled skill pack, `packages/app` skill list.

### 2.2 `custodian-skills/` — bundled, Custodian agent only

| Skill | Purpose | Source |
| --- | --- | --- |
| add-model-provider | Add and live-prove a model provider with non-interactive one-liners, never exposing credentials | `custodian-skills/add-model-provider/SKILL.md` |
| cloud-image-bake | Bake, select, prove and safely retire a Cloud Worker image with crabbox | `custodian-skills/cloud-image-bake/SKILL.md` |
| configure-channel | Configure and prove a chat channel with one-liners; secrets only as SecretRefs | `custodian-skills/configure-channel/SKILL.md` |
| diagnose-gateway | Diagnose Gateway, config, secrets, channels and port failures read-only | `custodian-skills/diagnose-gateway/SKILL.md` |

Gated by `resolveCustodianSkillAgentId` — only for the configured ambient-owner agent
(`src/skills/loading/workspace-skill-sources.ts:88-100`, roots pushed at 159-166).

AxCode: `none` (role-gated admin skill tier).

### 2.3 `.agents/skills/` — project agent skills in this checkout

58 skills under `.agents/skills/<name>/SKILL.md`, loaded at the `agents-skills-project` tier. These are
OpenClaw's own maintenance playbooks, not product content. Observed names include:
`openclaw-pr-maintainer`, `openclaw-testing`, `openclaw-writing`, `openclaw-performance`,
`openclaw-debugging`, `control-ui-e2e`, `solid`, `test-audit`, `pr-simplify`, `security-triage`,
`auto-qa`, `claw-score`, `clawsweeper`, `clawdtributor`, `openclaw-qa-testing`,
`openclaw-release-validation`, `openclaw-update`, `openclaw-live-updater`, `openclaw-ci-limits`,
`openclaw-docker-e2e-authoring`, `openclaw-parallels-smoke`, `openclaw-test-heap-leaks`,
`openclaw-test-performance`, `openclaw-refactor-docs`, `openclaw-repair-sweep`,
`openclaw-changelog-update`, `openclaw-debugging`, `plugin-sdk-impact`, `labs-graduation`,
`agent-transcript`, `autoreview`, `proof-video`, `prototype-openclaw-tui`, `tag-duplicate-prs-issues`,
`channel-message-flows`, `parallels-discord-roundtrip`, plus release skills
`release-openclaw-announcement`, `release-openclaw-ci`, `release-openclaw-mac`,
`release-openclaw-maintainer`, `release-openclaw-plugin-testing`, `verify-release`, channel E2E skills
`discord-e2e`, `discord-clawd`, `discord-user-post`, `slack-e2e`, `telegram-e2e-userbot`, `ios-e2e`,
and archive-search skills `discrawl`, `gitcrawl`, `graincrawl`, `notcrawl`, `slacrawl`.

Trigger: contributor work in this repo (root `AGENTS.md` cites
`.agents/skills/openclaw-pr-maintainer/SKILL.md#maintainer-authority` and
`.agents/skills/security-triage/SKILL.md#cyber-classifier-interruptions` by name).

AxCode: `opencode-app/AGENTS.md` plus project-scoped skill directory.

### 2.4 `.claude/` and `.openclaw/`

- `.claude/settings.json` — a `SessionStart` hook command running
  `node scripts/worktree-setup.mjs source`. This is the Claude-compat surface: `docs/plugins/manifest.md`
  states OpenClaw reads "Claude `settings.json` defaults" and Claude command roots from a Claude bundle.
- `.claude/skills/` — empty in this checkout.
- `.openclaw/worktree-profiles/gateway` — per-worktree profile directory (no skills inside).
- `.agents/resume/`, `.agents/setup/` — scripts, not skills.

AxCode: `packages/core` Claude-compat loader; `none` for `settings.json` hooks.

---

## 3. Extension / plugin format

### 3.1 Files that make a plugin

| File | Role | Source |
| --- | --- | --- |
| `openclaw.plugin.json` | Native manifest, validated **without executing plugin code** | `extensions/github/openclaw.plugin.json`; `docs/plugins/manifest.md` |
| `package.json#openclaw.extensions[]` | Runtime entry point(s), relative to package root | `extensions/github/package.json` (`"openclaw": { "extensions": ["./index.ts"] }`) |
| `index.ts` / `api.ts` | Entry module and public barrel; core imports only via `openclaw/plugin-sdk/*` | `extensions/github/index.ts`, `extensions/github/api.ts`, `extensions/AGENTS.md` |
| Compatible bundle manifests | `plugin.json` (Agent Plugins), `.codex-plugin/plugin.json`, `.claude-plugin/plugin.json`, `.cursor-plugin/plugin.json` — auto-detected, not schema-validated | `docs/plugins/manifest.md:14-24` |

A package declaring multiple entries registers each as `<id>/<entry-basename>`, and that entry-scoped id
is the `plugins.entries` key (`docs/plugins/manifest.md:248`, `id` row).

### 3.2 Manifest fields

Observed in `extensions/github/openclaw.plugin.json` (●) and enumerated from `docs/plugins/manifest.md`
(field table at line 248 plus the child-page field list at lines 60-200).

| Field | Type | Purpose | Seen in |
| --- | --- | --- | --- |
| `id` | string, required | Plugin id; key for `plugins.entries.<id>` | ● |
| `configSchema` | object, required | Inline JSON Schema for plugin config, strict | ● |
| `name` | string | Display name | ● |
| `description` | string | One-line purpose | ● |
| `version` | string | Manifest version | docs |
| `categories` | string[] | Catalog grouping (`developer-tools`) | ● |
| `enabledByDefault` | `true` | Bundled plugin enabled unless config says otherwise | ● |
| `enabledByDefaultOnPlatforms` | string[] | Same, per Node platform | docs |
| `activation` | object | Control-plane activation hints (`{ "onStartup": true }`) | ● (line 8) |
| `contracts` | object | Static capability ownership: `tools[]`, `gatewayMethodDispatch[]` | ● |
| `toolMetadata` | record | Per-tool `profiles`, `replaySafe`, `loading` | ● |
| `uiCapabilities` | string[] | Declared UI surfaces (`link-reader`) | ● |
| `recommendedPrompts` | string[] | Suggested prompts for the plugin surface | ● |
| `uiHints` | record | Config UI label/placeholder/`sensitive` | docs |
| `providers`, `providerNames` | string[], record | Provider ids and human names owned | docs |
| `providerCatalogEntry` | string | Lazily loaded provider-catalog module path | docs |
| `modelSupport` | object | Model-family shorthand (`modelPrefixes`) | docs |
| `modelCatalog`, `modelIdNormalization`, `modelPricing` | object | Catalog, id normalisation, pricing | docs |
| `providerEndpoints`, `providerRequest` | object | Endpoint classification, request family | docs |
| `imageGenerationProviderMetadata`, `videoGenerationProviderMetadata`, `musicGenerationProviderMetadata` | object | Media-generation provider metadata | docs |
| `mediaUnderstandingProviderMetadata` | object | Media-understanding metadata | docs |
| `setup`, `setup.providers` | object | Onboarding descriptors, env vars, setup rows | docs |
| `providerAuthChoices`, `providerAuthAliases`, `providerUsageAuthEnvVars` | array/object | Auth method choices and CLI flags | docs |
| `configGroups` | object | Config UI grouping | docs |
| `channels` | string[] | Channel ids owned (discovery + validation) | docs |
| `channelConfigs` | record | Per-channel config metadata incl. `preferOver` replacement | docs |
| `channelAccountKeyPolicies` | record | Account-key policy per channel | docs |
| `cliCommands` | object | Root CLI command names, descriptions, subcommand markers | docs |
| `commandAliases` | object | Aliases for plugin commands | docs |
| `cliBackends`, `syntheticAuthRefs` | string[] | CLI backend ids, synthetic auth refs | docs |
| `kind` | `"memory"` \| `"context-engine"` \| both | Exclusive slot kinds for `plugins.slots.*` | docs |
| `memoryBackends` | bool | Memory slot owner opt-in; other memory plugins load as passive backends | docs |
| `mcpServers` | object | Static MCP servers while enabled | docs |
| `themes` | object | Theme definitions | docs |
| `controlUi`, `dashboard`, `catalog` | object | Control UI panels, widget data bindings/action verbs, catalog rows | docs |
| `transcriptSources` | object | Transcript source registrations | docs |
| `backupResources` | object | Durable/regenerable backup resources | docs |
| `doctorContract`, `doctorHealthChecks`, `sessionRouteStateOwners` | object | Doctor and session-route ownership metadata | docs |
| `qaRunners` | object | `openclaw qa` runner metadata | docs |
| `configContracts` | object | Config contract declarations | docs |
| `secretProviderIntegrations` | object | Secret-provider presets | docs |
| `requiresPlugins` | string[] | Plugin ids that must also be installed | docs |
| `legacyPluginIds` | string[] | Ids that normalise to this one | docs |
| `autoEnableWhenConfiguredProviders` | string[] | Auto-enable when these providers appear in auth/config/model refs | docs |
| `generationOverlap` | bool | Opt into overlapping plugin generations during replacement | docs |

AxCode: `packages/core` plugin manifest schema; renderer half (panels/themes) → `packages/app`.

### 3.3 Lifecycle hooks

Hook phases appear as typed modules with their own contracts and tests under `src/plugins/`:

| Hook | Contract file | Phase |
| --- | --- | --- |
| before-agent-start | `hook-before-agent-start.types.ts` | run begins |
| before-agent-finalize / agent-finalize | `hook-before-agent-finalize.ts`, `hook-agent-finalize.types.ts` | run ends |
| before-agent-reply | `before-agent-reply.ts` | reply produced |
| before-model-request | `hooks.before-model-request.test.ts` | model call built |
| before-tool-call / tool-result | `hooks.before-tool-call.test.ts`, `hook-before-tool-call-result.ts` | tool dispatch |
| before-dispatch / reply-dispatch | `hooks.before-dispatch.test.ts`, `hook-reply-dispatch-event.types.ts` | channel dispatch |
| before-install | `hooks.before-install.test.ts` | plugin install |
| channel-ingress, channel-pairing | `hook-channel-ingress.ts`, `hook-channel-pairing.types.ts` | inbound traffic |
| skill | `hook-skill.types.ts` | skill load/injection |
| prompt-context, model | `hook-prompt-context.ts`, `hook-model.ts` | prompt assembly |
| post-turn, run-stopped | `hooks.post-turn.test.ts`, `hook-run-stopped.types.ts` | turn lifecycle |
| policy decisions, claim admission | `hook-policy-decisions.ts`, `hook-claim-admission.ts` | authorisation |
| gateway, exec env | `hook-gateway.types.ts`, `hook-resolve-exec-env.test.ts` | gateway / exec |
| host hooks (JSON-serialisable) | `host-hooks.ts`, `host-hook-runtime.ts` | out-of-process hooks |
| cleanup / retirement / isolation | `host-hook-cleanup.ts`, `hook-isolation.ts` | teardown |

Timeout and eligibility rules: `hook-timeout.ts`, `hook-context-eligibility.ts`,
`hook-registration-select.ts`, `hook-runner-global.ts`.

AxCode: `packages/core` hook bus mapping onto OpenCode plugin events; renderer none.

### 3.4 What a plugin may register

Registration modules observed under `src/plugins/`:

- **Tools** — `agent-tool-result-middleware.ts`, `manifest-tool-availability.ts`,
  `manifest-tool-operations.ts`; manifest `contracts.tools` + `toolMetadata`.
- **Commands** — `plugin-command-registry.ts`, `plugin-command-execution.ts`,
  `plugin-command-metadata.ts`, `command-specs.ts`, `manifest-command-aliases.ts`.
- **Channels** — `channel-catalog-registry.ts`, `bundled-channel-runtime.ts`,
  `bundled-channel-config-metadata.ts`, `channel-presence-policy.ts`, `channel-startup-policy.ts`,
  `channel-validation.ts`.
- **Providers / models** — `bundled-provider-compat.ts`, `embedding-provider-runtime.ts`,
  `official-external-provider-endpoints.ts`, `manifest-model-provider-normalizers.ts`,
  `provider-setup-cold-imports.test.ts`.
- **Memory / context engine** — `memory-backend.ts`, `memory-provider-runtime.ts`,
  `context-engine-install-lifecycle.test.ts`, `memory-state.ts`.
- **HTTP routes** — `http-registry.ts`, `http-route-owner.ts`, `http-route-overlap.ts`.
- **Gateway methods** — `gateway-events.ts`, `gateway-access-policy-registration.ts`;
  `contracts.gatewayMethodDispatch` in the github manifest.
- **CLI backends** — `cli-backend-registration.ts`, `cli-backend-errors.ts`, `cli-registry-loader.ts`.
- **UI** — `manifest-control-ui.ts`, `control-ui-assets.ts`, `manifest-themes.ts`,
  `dashboard-capabilities.ts`, `inline-view.ts`.
- **Services / long-lived work** — `lifecycle.ts`, `lazy-service-module.ts`, `capability-lease.ts`.
- **Interactive surfaces** — `interactive.ts`, `interactive-registry.ts`.
- **Computer use / document extractors** — `computer-use-registration.ts`,
  `document-extractors.runtime.ts`.

### 3.5 Activation planning and channel replacement

`PluginManifestActivation` (`src/plugins/manifest-types.ts:175`) controls when the plugin is imported:

| Field | Purpose |
| --- | --- |
| `onStartup` | Import during Gateway startup |
| `onProviders` | Include when these provider ids are in play |
| `onAgentHarnesses` / `agentHarnessesUseProviderId` | Include for agent-harness runtimes |
| `onCommands` | Include when these command ids are used |
| `onChannels` | Include when these channel ids are used |
| `onRoutes` | Include for these route kinds |
| `onConfigPaths` | Include when these root-relative config paths are set |

Capability hints are typed `PluginManifestActivationCapability = "provider" | "channel" | "tool" | "hook"`
(`manifest-types.ts:161`); the types say planner metadata only — runtime behaviour still comes from
`register()`. Planning code: `src/plugins/activation-planner.ts`, `activation-context.ts`,
`activation-source-config.ts`, `gateway-startup-plugin-plan.ts`.

Manifest format is a closed union — `PluginFormat = "openclaw" | "bundle"` with
`PluginBundleFormat = "agent" | "codex" | "claude" | "cursor"` (`manifest-types.ts:45-51`), which is what
`plugins list` prints as `Format: openclaw` / `Format: bundle` plus the bundle subtype.

Channel replacement: `PluginManifestChannelConfig` carries `preferOver?: string[]`
(`manifest-types.ts:86-96`), normalised and merged in
`src/plugins/bundled-channel-config-metadata.ts:143-165`, so a plugin can declare it replaces another
channel plugin id (`docs/plugins/manifest/surfaces`: "replacing-another-channel-plugin").
Diagnostics use a closed `PluginDiagnosticCode` union (`manifest-types.ts:54-66`) rather than message
matching — codes include `sdk-incompatible`, `plugin-verification`, `plugin-install-path-missing`,
`configured-plugin-path-unavailable`, `backup-resource-declaration-invalid`,
`dashboard-declaration-invalid`, `workspace-scope-omitted`.

AxCode: `packages/core` plugin activation planner; diagnostics surface in `packages/app`.

AxCode: `packages/core` registries; UI registrations → `packages/app`.

### 3.6 Bundled extension inventory (families)

`extensions/` holds **189** plugin packages, **186** of which ship an `openclaw.plugin.json`. One line per
family, with representative ids (all paths `extensions/<id>/`):

| Family | Representative plugins | Source |
| --- | --- | --- |
| Model providers | `anthropic`, `openai`, `google`, `xai`, `deepseek`, `moonshot`, `zai`, `minimax`, `mistral`, `cohere`, `groq`, `cerebras`, `together`, `openrouter`, `requesty`, `ollama`, `lmstudio`, `vllm`, `sglang`, `qianfan`, `novita`, `nvidia`, `huggingface`, `fireworks`, `deepinfra`, `baseten`, `chutes`, `venice`, `synthetic`, `gmi`, `arcee`, `fastino`, `celeris`, `stepfun`, `longcat`, `kilocode`, `kimi-coding`, `liquid-ai`, `featherless`, `alibaba`, `byteplus`, `tencent`, `xiaomi`, `volcengine`, `meta`, `microsoft` | `extensions/*/openclaw.plugin.json` |
| Cloud gateways / regions | `amazon-bedrock`, `amazon-bedrock-mantle`, `anthropic-vertex`, `microsoft-foundry`, `cloudflare`, `cloudflare-ai-gateway`, `vercel-ai-gateway`, `google`, `azure-speech` | same |
| Chat channels | `discord`, `slack`, `telegram`, `whatsapp`, `signal`, `imessage`, `sms`, `imap`, `irc`, `line`, `matrix`, `mattermost`, `msteams`, `nextcloud-talk`, `nostr`, `feishu`, `googlechat`, `synology-chat`, `tlon`, `twitch`, `zalo`, `zalouser`, `facetime` | same |
| Meetings / voice | `google-meet`, `teams-meetings`, `zoom-meetings`, `slack-huddles`, `voice-call`, `talk-voice` | same |
| Coding CLIs / harnesses | `codex`, `copilot`, `copilot-proxy`, `github-copilot`, `opencode`, `opencode-go`, `acpx` | same |
| Speech / audio | `azure-speech`, `deepgram`, `elevenlabs`, `fish-audio-speech`, `gradium`, `inworld`, `onnx`, `tts-local-cli` | same |
| Media generation | `image-generation-core`, `comfy`, `fal`, `kie`, `pixverse`, `runway`, `particle`, `beam` | same |
| Search / retrieval | `brave`, `duckduckgo`, `exa`, `firecrawl`, `perplexity`, `searxng`, `tavily`, `parallel`, `subq`, `rerank`, `web-readability`, `deep-research` | same |
| Memory / context | `memory-core`, `memory-lancedb`, `memory-wiki`, `active-memory`, `knowledge` | same |
| Tools and surfaces | `browser`, `canvas`, `diffs`, `diffs-language-pack`, `document-extract`, `file-transfer`, `geolocation`, `mcp-relay`, `mcp-events`, `code-mode-quickjs`, `cua-computer`, `computer-use`-adjacent, `workboard`, `logbook`, `session-share`, `skill-workshop`, `autoreview`, `advisor`, `agent-guidance`, `agentsapi`, `abliteration` | same |
| Ops / admin / infra | `admin-http-rpc`, `a2a`, `policy`, `diagnostics-otel`, `diagnostics-prometheus`, `device-pair`, `linux-node`, `bonjour`, `oc-path`, `openshell`, `vault`, `onepassword`, `openclaw-id-access`, `visitor-access`, `radius`, `crabbox`, `qa-lab`, `qa-channel`, `test-support`, `typesafe`, `team-reports`, `session-share` | same |
| Migration | `migrate-claude`, `migrate-hermes` | same |

Trigger for every one: enabled by config (`plugins.entries.<id>.enabled`) or `enabledByDefault`, imported
when its `activation` conditions match.

AxCode: `packages/core` plugin pack; `none` for the provider catalogue breadth.

---

## 4. Install / uninstall / enable / disable

| Concern | Evidence | Notes |
| --- | --- | --- |
| Install roots | `src/plugins/install-root-context.ts`, `install-paths.ts`, `install-root-context.ts` | Managed and workspace roots |
| Sources | `install-source-spec.ts`, `git-install.ts`, `git-source-spec.ts`, `install-npm.ts`, `install-npm-pack.ts`, `install-managed-npm.ts` | npm, npm pack, git |
| Transactions / rollback | `install-transaction.ts`, `install-record-commit.ts`, `management-uninstall.ts`, `management-service.install-compensation.test.ts` | Staged install with compensation |
| Enable / disable | `enable.ts`, `default-enablement.ts`, `plugin-config-enablement.ts`, `effective-plugin-ids.ts` | `plugins.entries.<id>.enabled` |
| Version pinning | `min-host-version.ts`, `install-compatibility.ts`, `official-external-plugin-catalog-vendor-pins.test.ts` | Host-version floor, catalog vendor pins |
| Update / reload | `installed-plugin-index-*.ts`, `bundled-plugin-dev-reload.ts`, `payload-verification.ts` | Index-driven state, dev reload |
| Security scan | `install-security-scan.ts`, `install-policy-context.ts`, `install-policy-notice.ts` | allow / warn / block posture |
| Signature and trust | `official-external-plugin-catalog-signing.test-support.ts`, `official-external-install-trust.ts`, `clawhub-archive-verification.ts` | Signed catalog envelope, archive verification |
| Skill install path | `src/skills/lifecycle/install.ts`, `source-install.ts`, `archive-install.ts`, `clawhub-install-core.ts`, `clawhub-install-rollback.ts`, `install-download.ts`, `skill-tree-digest.ts` | Digest-recorded installs |

Skill install behaviour verified in full from `docs/cli/skills.md`:

- `install @owner/<slug>` (ClawHub), `skills-sh:<owner>/<repo>/<slug>` (ClawHub resolves to a pinned
  GitHub commit; shown as "Not scanned by ClawHub"), `git:owner/repo[@ref]`, `./path`.
- Slug from frontmatter `name`, else directory or repo name; `--as <slug>` overrides.
- `--version` is ClawHub-only; `--force` overwrites differing digests; `--force-install` installs before
  the scan completes; `--global` targets the shared managed directory; `--agent <id>` targets one
  agent workspace.
- `security.installPolicy: warn` prints findings and requires typing
  `type: '<skill>' to install anyway`; `--acknowledge-install-policy-warning` is the non-interactive
  approval. `block` cannot be overridden by `--force`.
- Tracking data: `.clawhub/lock.json` per workspace, `.clawhub/origin.json` per installed skill.
- Private ZIP path is gated by `skills.install.allowUploadedArchives`
  (`skills.upload.begin/chunk/commit` then `skills.install({source:"upload"})`).

AxCode: `packages/cli` install commands, `packages/core` install records.

### 4.1 Plugin install locators (verified: `docs/cli/plugins/install.md`)

| Locator | Meaning | Notes |
| --- | --- | --- |
| `<package>`, `@scope/name`, `@scope/name@beta` | ClawHub by default — **no npm fallback** | Package specs, including `@openclaw/*`, resolve to ClawHub |
| `clawhub:<package>` | Explicit ClawHub | Same source, named |
| `npm:<package>[@version]` | npm registry directly | Deliberate external-package escape hatch |
| `npm-pack:<path.tgz>` | Local npm-pack tarball | Must be on the Gateway host |
| `git:github.com/<owner>/<repo>[@ref]` | Git repository | Must be on the Gateway host when local |
| `<path>`, archive | Local path or archive | `--link` links instead of copying |
| bare plugin id, no version | Bundled copy, else official-catalog source order | The only shortcut that bypasses the ClawHub default |
| `--bundled <id>` | The copy shipped with OpenClaw | Works from any directory |
| `<plugin>@<marketplace>` or `--marketplace <name>` | Marketplace shorthand | Needs a local Gateway; the Control UI offers official and ClawHub sources only |

`plugins search` queries ClawHub for `code-plugin` and `bundle-plugin` packages — not skills;
`openclaw skills search` is the skill path. Default `--limit` 20, capped at 100, read-only.

### 4.2 Trust, pinning and consent

| Rule | Behaviour | Source |
| --- | --- | --- |
| Trusted sources | ClawHub packages and the bundled/official catalog | `docs/cli/plugins/install.md` (Warning blocks) |
| Arbitrary source | npm, `npm-pack:`, git, local path/archive, marketplace → warn and confirm; non-interactive requires `--force` | same |
| `--force` scope | Confirms the source and overwrites the install target; does **not** bypass `security.installPolicy` or remaining safety checks | same |
| `--pin` | Pins the resolved npm version; unversioned ClawHub installs stay unversioned so `plugins update` follows releases | same |
| `--no-enable` | Installs and records without touching `plugins.allow`/`plugins.deny`, the enabled entry or the exclusive slot | same |
| `--accept-capabilities` | Capability consent for local/unverified sources; bundled and verified first-party plugins are exempt | same |
| `--acknowledge-install-policy-warning` | Non-interactive approval of `security.installPolicy` warnings | same |
| Nix mode | `OPENCLAW_NIX_MODE=1` makes config immutable: install/update/uninstall/enable/disable refuse, reload still allowed | `docs/cli/plugins.md` |
| Artifact verification | ClawPack `.tgz` digest header plus artifact digest; legacy `files[]` path + SHA-256 verification; ZIP entries differing only by case or Unicode normalisation rejected on every platform | `docs/cli/plugins/install.md` |
| Beta / extended-stable | Fresh beta installs target the installed core's exact beta version for eligible official plugins; extended-stable pins official plugins to the core release cohort | same |

### 4.3 Marketplace feeds (verified: `docs/cli/plugins/marketplace.md`)

- `plugins marketplace list <source>` accepts a local marketplace path, a `marketplace.json` path, a
  GitHub shorthand `owner/repo`, a GitHub repo URL or a git URL; `--json` prints the resolved source
  label plus the parsed manifest and plugin entries.
- `plugins marketplace entries` reads the configured hosted OpenClaw feed, falling back to the latest
  accepted snapshot or bundled data. `--offline` reads the accepted snapshot without fetching,
  `--feed-profile <name>` selects a configured profile, `--feed-url <url>` takes an explicit hosted URL
  (no credentials, query strings or fragments).
- `plugins marketplace refresh` persists a validated hosted payload and reports whether it accepted
  hosted data, a hosted snapshot or bundled fallback. `--expected-sha256` fails unless a fresh payload
  matches the pin (`sha256:<hex>` or a bare 64-hex digest).
- Signed feeds: DSSE envelope verification with optional `feedId` payload-identity binding. The built-in
  `clawhub-public` profile expects identity `clawhub-official` and does not grant signed-feed install
  authority until the production key ships. Public keys must come from a trusted release or operator
  channel, never from the feed host. The retired root `marketplaces` config key is not restored.
- The Gateway must be stopped for a hosted-feed refresh and for non-offline `entries`, because those
  write the snapshot.

AxCode: `packages/cli` marketplace commands, `packages/server` feed snapshot store, `packages/app`
marketplace browse UI.

---

## 5. Agent definitions

There is no per-agent markdown-with-frontmatter definition file. An agent is a config entry plus
workspace files.

| Element | Where | Source |
| --- | --- | --- |
| Agent record | `agents.entries.<id>` in config; `agents.defaults` supplies inheritance | `docs/cli/agents.md`; `docs/tools/skills.md` allowlist example |
| Workspace | `agents.entries.<id>.workspace`, containing `skills/`, `.agents/skills/`, `AGENTS.md`, `SOUL.md`, `IDENTITY.md`, `USER.md`, `BOOTSTRAP.md` | `docs/cli/agents.md` |
| Skill restriction | `agents.defaults.skills` / `agents.entries.*.skills`; a non-empty entry list is final (not merged), `[]` = no skills | `docs/tools/skills.md` ("Agent allowlists") |
| Identity fields | `identity.{name,theme,emoji,avatar}`; falls back to `IDENTITY.md` | `docs/cli/agents.md` ("Set identity") |
| Ambient/default agent | `agents.defaults.systemAgent.agentId` | `docs/cli/agents.md` ("agents list") |
| Routing | `agents bind/unbind --bind <channel>[:<accountId>]`, `*` wildcard | `docs/cli/agents.md` |
| Delegation | `subagents.allowAgents`, `delegationMode: "prefer"` | `docs/cli/agents.md` ("Team preset") |
| Reserved ids | `openclaw`, `crestodian` (case-insensitive), never user agents | `docs/cli/agents.md` ("Reserved agent IDs") |
| Role templates | `--role coordinator\|researcher\|writer\|reviewer`; each role dir has `CLAW.md` (identity + SOUL content) and `workspace/AGENTS.md`; seeds `AGENTS.md`, `SOUL.md`, `IDENTITY.md` | `docs/cli/agents.md` ("Role templates") |
| Runtime selection | config resolution via `resolveAgentEntry` (`src/agents/agent-scope-config.ts`, imported at `src/skills/loading/workspace-skill-prompt.ts:1`) plus routing bindings | code + docs |
| Per-agent sandbox | `agents.defaults.sandbox.docker.setupCommand` | `docs/tools/skills.md` |

Per-agent skill code: `resolveAgentDir` / `resolveAgentSkillsRoot`
(`src/skills/loading/skill-paths.ts:20-33`), `tryResolveAmbientOwnerAgentId`
(`workspace-skill-sources.ts:88-100`), agent filter at load time
(`src/skills/discovery/agent-filter.ts`, `src/skills/loading/workspace-skill-filter.ts`).

AxCode: `packages/core` agent config plus `packages/app` agent settings UI.

---

## 6. Command definitions

| Kind | Declaration | Handling | Source |
| --- | --- | --- | --- |
| Skill slash commands | `SKILL.md` `name` + `user-invocable` (default true) | discovery → model turn or direct tool dispatch | `src/skills/discovery/chat-commands.ts`, `command-specs.ts`, `command-name.ts`, `skill-command-provenance.ts` |
| Tool dispatch | `command-dispatch: tool`, `command-tool`, `command-arg-mode: raw` | tool receives `{command, commandName, skillName}` | `src/skills/types.ts:75-95` |
| Plugin CLI commands | manifest `cliCommands` | root CLI registration | `docs/plugins/manifest.md` |
| Plugin command aliases | manifest `commandAliases` | alias resolution | `src/plugins/manifest-command-aliases.ts` |
| Plugin chat commands | plugin command registry | execution, metadata, matching | `src/plugins/plugin-command-registry.ts`, `plugin-command-execution.ts`, `plugin-command-matcher.ts` |
| Command permissions / scopes | declared command scopes | registration capability checks | `src/plugins/commands.required-scopes.test.ts`, `command-registration.runtime-capabilities.test.ts` |
| Command visibility | per-agent filters | discovery-time filtering | `src/skills/discovery/filter.ts`, `agent-filter.ts` |

Skill slash commands come from `prepareSkillCommandsForWorkspace`
(`src/skills/discovery/chat-commands.ts:122`; the older `listSkillCommandsForWorkspace` is deprecated with
a compatibility end date of 2026-12-31), building `SkillCommandSpec[]` through
`buildWorkspaceSkillCommandSpecs` (`src/skills/discovery/command-specs.ts:144`). Name collisions with
core chat commands are avoided by `listReservedChatSlashCommandNames`
(`src/skills/discovery/chat-commands.ts:14`, `src/auto-reply/commands-registry.data.ts:14`).
Invocation resolution — including explicit `$skill`-style references — lives in
`resolveSkillCommandInvocation` / `expandExplicitSkillReferences`
(`src/skills/discovery/chat-command-invocation.ts:87`). Command discovery receives the same agent
filter, skill overrides and library selections as the prompt catalog
(`resolveEffectiveAgentSkillFilter`, `sessionEntry.skillLibrarySelections`, `toolOverrides.skills`),
so a command is listed only when the skill is actually invocable for that agent and session.

AxCode: `packages/cli` command registry plus `packages/core` chat-command parser; palette → `packages/app`.

---

## 7. Config files and scopes

| File / key | Scope | Keys | Source |
| --- | --- | --- | --- |
| `<state-dir>/openclaw.json` (default `~/.openclaw/openclaw.json`) | user | `skills.entries.<key>.{enabled, apiKey, env, config}`, `skills.entries.allowBundled`, `skills.load.{extraDirs, allowSymlinkTargets, watch}`, `skills.limits.{maxCandidatesPerRoot, maxSkillsLoadedPerSource, maxSkillFileBytes}`, `skills.install.{nodeManager, allowUploadedArchives}`, `agents.{defaults,entries}.skills`, `agents.defaults.systemAgent.agentId`, `worktreeRoot`, `security.installPolicy` | `docs/tools/skills.md` (Config overrides), `workspace-skill-sources.ts:136-190`, `skill-root-discovery.ts:47` |
| same file, plugin keys | user | `plugins.entries.<id>` (`enabled` + plugin `configSchema` fields), `plugins.slots.{memory,context-engine}` | `docs/plugins/manifest.md` |
| `openclaw.plugin.json` | per plugin package | see §3.2 | `extensions/*/openclaw.plugin.json` |
| `package.json#openclaw` | per plugin package | `extensions[]` entry points | `extensions/github/package.json` |
| `<workspace>/skills/` | project | skill directories | `workspace-skill-roots.ts:63-66` |
| `<workspace>/.agents/skills/` | project | project agent skills | `workspace-skill-roots.ts:67` |
| `<state-dir>/skills/` | user, shared across agents | managed skills | `workspace-skill-sources.ts:176` |
| `~/.agents/skills/` | user, default state only | personal agent skills | `workspace-skill-sources.ts:177-182` |
| `<state-dir>/plugin-skills/` | generated | links for plugin skill roots | `src/skills/loading/skill-paths.ts:35-42` |
| `<state-dir>/agents/<agentId>/agent/<agentSkillsDir>/` | per agent | Workshop (learned) skills; the dir name must match `/^[A-Za-z0-9][A-Za-z0-9._-]*$/` | `workspace-skill-sources.ts:167-175`, `skill-paths.ts:18-33` |
| `<workspace>/.clawhub/lock.json`, `<skill>/.clawhub/origin.json` | project | install tracking, verification origin | `docs/cli/skills.md` |
| `state/openclaw.sqlite`, `skill-library/<skill-id>/revisions/<hash>/` | gateway state | managed skill library records and immutable bundles | `docs/tools/skills.md` ("Revisions and session selection") |
| `.claude/settings.json` | repo | Claude-compat hook pack | observed file |
| `AGENTS.md` (root and per directory) | repo | contributor instructions | observed |

AxCode: `packages/core` config schema with project + global scopes.

---

## 8. Discovering and installing from inside the app

| Surface | Behaviour | Source |
| --- | --- | --- |
| Control UI → **Plugins → Skills** | Create a skill, import a `SKILL.md` or ZIP bundle, add from ClawHub; editor keeps supporting files; **Undo** restores the last removed file | `docs/tools/skills.md` ("Personal skills on a shared Gateway") |
| Skills library | per-profile ownership, **Share with team**, **transfer to team**, immutable revisions, rollback; a new session selects up to 64 enabled library skills | same |
| Listing and search | `openclaw skills list [--eligible|--json|--verbose|--agent]`, `skills search [query] [--limit] [--json]` (no query = ClawHub Trending), `skills info <name>`, `skills check`, `skills lint` | `docs/cli/skills.md` |
| Install confirmation | interactive run prints `security.installPolicy` findings and requires typing `'<skill>' to install anyway`; aborts if the rendered review exceeds 4 000 characters | `docs/cli/skills.md`, `src/cli/clawhub-install-confirmation.ts` |
| Restart needs | new sessions re-check prerequisites; existing sessions keep their snapshot until a refresh trigger; Gateway restart reconciles sandbox skill copies; node-hosted skills need a node host restart after edits | `docs/tools/skills.md` ("Snapshots and refresh", "Node-hosted skills") |
| Plugin catalog / marketplace | `src/plugins/marketplace.ts`, `catalog-search.ts`, `catalog-discovery.ts`, `clawhub.ts`, `management-service.ts`, `management-catalog.ts`, `installed-plugin-overview.ts` | code |
| Plugin docs | `docs/cli/plugins.md`, `docs/plugins/manage-plugins.md`, `docs/plugins/plugin-inventory.md`, `docs/plugins/feature-plugins.md` | covered in §3.6 and §4.1 |

AxCode: `packages/app` marketplace/settings UI, server side in `packages/server`.

---


## 9. Residual gaps

Everything above is sourced. These remain unexamined and no claims are made about them:

1. `src/plugins/marketplace.ts`, `clawhub.ts`, `catalog-search.ts`, `management-service.ts` — code-level
   marketplace source list, ranking and install-confirmation copy (§4.3 covers CLI behaviour only).
2. `src/plugins/loader.ts`, `loader-*.ts` — runtime load order and generation-replacement execution.
3. `src/skills/security/{scanner,skill-bundle-scan,workspace-audit}.ts`, `src/plugins/install-security-scan.ts`
   — the concrete scan rules behind `security.installPolicy` allow/warn/block.
4. `src/skills/library/*` — the managed skill library service (revisions, ownership, selection authority);
   covered here only from `docs/tools/skills.md`.
5. The 58 `.agents/skills/` entries are listed by name; their bodies were not read.
6. `docs/cli/plugins/{list,inspect-and-diagnose,uninstall-and-update}.md` — verb-level detail beyond the
   command list in `docs/cli/plugins.md`.
7. `src/skills/discovery/command-name.ts`, `command-specs.ts` — exact slash-name sanitising and argument
   splitting (only the entry points are cited).

Report written read-only from `features/openclaw-main`; no source file was modified.