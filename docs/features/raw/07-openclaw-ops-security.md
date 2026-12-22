# OpenClaw — Operational and Security Capability

Extraction report for the OpenClaw monorepo (`features/openclaw-main`), area: operational and security
capability. Sources read directly: `security/`, `deploy/`, `qa/` (index level), `.github/` (structure and
policy files), `git-hooks/`, `docs/` (inventory + full read of ops/security subtrees), `examples/`, and
every top-level `.mjs` launcher/runtime script.

Read-only extraction. Nothing in the repository was modified.

**Legend**
- **Users** — changes what an operator or end user experiences or must configure.
- **Maintainers** — build/CI/contribution machinery; invisible at runtime.

---

## 1. Permission and sandbox model

### 1.1 The stated trust boundary

The normative document is `docs/gateway/security/trust-model.md` (title: *Security trust model*). What it
actually says, from source:

| Rule | Consequence |
| --- | --- |
| One trust boundary per gateway — a single operator or a mutually trusting team | Adversarial-user isolation is explicitly **not** supported on one Gateway |
| Everybody who can message a tool-enabled agent shares that agent's delegated tool authority | Agent access control is usability, not isolation |
| `tools.sessions.visibility` defaults to `all`; `tools.agentToAgent.enabled` defaults to `true` | Any tool-enabled unsandboxed agent can list/read/search/message every agent's sessions, including other users' transcripts |
| Sandboxed sessions stay clamped to their own spawn tree | Limiting callers does not hide their transcripts from unsandboxed agents |
| `sessionKey` (session IDs, labels) is a routing selector, **not** an authorization token | Session identity cannot be used as a capability |
| Anyone who can modify `~/.openclaw` (incl. `openclaw.json`) is a trusted operator | Host state write access == full authority |
| Authenticated operator access is a trusted control-plane role, not a per-user tenant role | Named operator roles are collaboration guardrails |
| Authority is checked when work starts; an admitted request may finish after a role or grant changes | Revocation is not retroactive mid-turn |

`SECURITY.md` (repo root) repeats the same model for triage and lists what is *not* treated as a vulnerability:
prompt injection without a boundary bypass, operator-intended local features, environment manipulation before
launch, a malicious plugin after trusted install, and multi-adversary-on-one-gateway.

The acceptance gate in `SECURITY.md` is concrete: exact vulnerable path with line range, tested version and
commit SHA, reproducible PoC against `main` **and** against the shipped tag when the claim targets a release,
demonstrated impact tied to a documented trust boundary, and an explicit statement that the report does not rely
on adversarial operators sharing one gateway. Reports missing these may be closed `invalid` or `no-action`.
Dependency CVEs additionally need proof the shipped version is affected *and* a PoC that reproduces impact
through OpenClaw — "showing that OpenClaw can reach a native parser is not enough by itself".

- Purpose: defines what a security report must cross to be valid; sets operator expectations.
- Paths: `docs/gateway/security/trust-model.md`, `SECURITY.md`.
- Affects: **users** (deployment decisions) and **maintainers** (triage policy).

### 1.2 Enforcement surfaces named in policy

`.github/security-review-policy.yml` is a maintainer-review tier mapping product categories to the source paths
that own them. It is effectively the authoritative list of what the project treats as a security control:

| Category | Owned paths (excerpt) | Review instruction in file |
| --- | --- | --- |
| `version-control` | `.gitignore` | "Check that local credentials and generated secret files stay ignored." |
| `gateway-auth` | `src/gateway/**/*auth*.ts`, `*pairing*`, `*operator-scopes*`, `*method-scopes*`, `*device-revocation*`, `src/pairing/**`, `src/gateway/origin-check.ts`, `ws-origin-policy.ts`, `src/shared/gateway-method-policy.ts` | "Check identity validation, scope checks, and revocation." |
| `credentials` | `src/secrets/**`, `src/agents/auth-profiles/**`, `**/*secret*.ts`, `**/*redact*.ts`, iOS `KeychainStore.swift`, `DeviceAuthStore.swift`, Android `SecurePrefs.kt`, `DeviceAuthStore.kt` | "Check storage permissions, credential scope, and exposure in logs or responses." |
| `execution` | `src/agents/agent-tools.policy.ts`, `src/agents/sandbox/**`, `*sandbox*`, `*tool-policy*`, `*exec-approval*`, `*exec-auto-review*`, `src/infra/exec-{approval,allow,safe,policy,wrapper-trust}*` | "Check filesystem and network isolation, approval scope, and command allowlists." |

Test, fixture, benchmark and `*.md` paths are excluded before category matching, so the tier fires only on
product code. `CODEOWNERS` holds SecOps-only paths separately.

- Paths: `.github/security-review-policy.yml`, `.github/CODEOWNERS`.
- Affects: **maintainers**.

### 1.3 Sandboxing (documented capability set)

Twelve documents under `docs/gateway/sandboxing/` define a pluggable sandbox with a common contract and
per-backend pages:

| Backend | Document | Purpose |
| --- | --- | --- |
| — | `modes-scope-and-backend.md` | Mode selection, scope, backend choice |
| — | `what-gets-sandboxed.md` | Which tools/operations are contained |
| — | `workspace-access.md` | What a sandboxed agent can see of the workspace |
| — | `multiple-folders-for-one-agent.md` | Multi-mount layout per agent |
| — | `images-and-setup.md` | Images and provisioning |
| — | `setup-command.md` | `setupCommand` one-time container setup |
| — | `supported-capability-matrix.md` | Which capabilities each backend supports |
| Docker | `docker-backend.md` | Docker isolation |
| Podman | `podman-backend.md` | Rootless/daemonless variant |
| OpenShell | `openshell-backend.md` | Dedicated OpenShell runtime |
| Crabbox | `crabbox-backend.md` | Remote VM/lease backend |
| SSH | `ssh-backend.md` | Remote host over SSH |

The policy split is documented separately: `docs/gateway/sandbox-vs-tool-policy-vs-elevated.md` distinguishes
sandbox containment, tool policy (allow/deny) and the elevated-exec path — three mechanisms that are easy to
confuse and are therefore given one document. `docs/tools/multi-agent-sandbox-tools.md` covers per-agent
sandbox tooling.

- Paths: `docs/gateway/sandboxing/**`, `docs/gateway/sandbox-vs-tool-policy-vs-elevated.md`,
  `docs/gateway/config-agents/sandbox.md`, `docs/cli/sandbox.md`, `src/agents/sandbox/**`.
- Affects: **users** (isolation choice), **maintainers** (sandbox source ownership).

### 1.4 Approval flows

Approval is a first-class subsystem with its own CLI, docs, Gateway RPC methods and QA scenarios:

| Element | Path | Purpose |
| --- | --- | --- |
| CLI | `docs/cli/approvals.md` | Inspect and act on pending approvals |
| Exec approvals | `docs/tools/exec-approvals.md`, `docs/tools/exec-approvals-advanced.md` | Per-command approval policy |
| Permission modes | `docs/tools/permission-modes.md`, `docs/gateway/permission-modes.md` | Mode ladder governing when approval is required |
| Elevated exec | `docs/tools/elevated.md` | Out-of-sandbox escape hatch, operator-gated |
| Gateway RPC | `docs/gateway/protocol/rpc-devices-nodes-and-approvals.md` | Wire-level approval methods |
| In-chat approvals | `qa/scenarios/channels/slack-approval-exec-native.yaml`, `whatsapp-approval-exec-native.yaml`, `matrix-approval-deny-reaction.yaml`, `system-agent-chat-approval.yaml`, `slack-approval-plugin-native.yaml`, `whatsapp-approval-plugin-native.yaml` | Approve or deny from the chat surface |
| Auto-review | `docs/tools/autoreview.md`, `src/agents/**/*exec-auto-review*` per review policy | Automated pre-review of exec requests |
| Policy engine | `docs/cli/policy.md` plus `docs/cli/policy/{attestation,authoring,findings,rules,running-checks,scopes}.md` | Declarative policy-as-code with scopes, rules, findings, attestations |
| Denial semantics | `qa/scenarios/personal/approval-denial-stop.yaml`, `qa/scenarios/jsonl-replay/approval-denial-retry.jsonl` | A denial stops the run; retry shape is encoded |

That last row matters: denial behaviour is tested as a contract, not described as an intention.

- Affects: **users**.

### 1.5 Path, network and file-operation restrictions

| Control | Path | Behaviour |
| --- | --- | --- |
| `$include` confinement | `.env.example` (`OPENCLAW_INCLUDE_ROOTS`) | Config `$include` is confined to the directory containing `openclaw.json` unless an explicit tilde-expanded allowlist is set; list separated by `:` (POSIX) or `;` (Windows) |
| Secure file operations | `docs/gateway/security/secure-file-operations.md` | Guarded JS paths. The document states plainly that no-clobber moves and Windows secure reads are **unavailable** — a recorded limit, not a claim of completeness |
| Network exposure | `docs/gateway/security/network-exposure.md`, `exposure-runbook.md`, `docs/network.md` | Exposure posture plus a pre-flight/rollback runbook required before changing remote access |
| Rate limiting | `docs/gateway/security/rate-limiting.md` | Request throttling |
| Network proxy | `docs/security/network-proxy.md`, `docs/gateway/secrets/secret-store-and-egress.md` | Managed egress proxy, enforced in code by a lint rule (1.6) |
| SSRF boundary | `.github/codeql/codeql-network-ssrf-boundary-critical-security.yml` | Dedicated CodeQL configuration |
| Tool permissions | `docs/gateway/security/tool-permissions.md`, `docs/plugins/sdk-entrypoints/tool-policy-and-sandbox.md` | Allow/deny per tool, per agent |
| Browser control | `docs/gateway/security/browser-control.md`, `docs/tools/browser/security.md` | Browser automation risk surface |
| Prompt injection | `docs/gateway/security/prompt-injection.md` | Position: injection alone is not a boundary bypass |

Path hygiene is enforced in the launchers themselves, not only documented:

- `resolveRecoveryPath()` in `node-runtime-recovery.mjs` rejects any candidate inside the current working
  directory (except POSIX `/`), walks every parent prefix to defeat symlink laundering, and refuses to create
  into a dangling symlink. Only a `trustedRoot` (the private recovery root under `~/.openclaw`) is exempt.
- `readSmallFile()` caps reads at 65 536 bytes, so a hostile or corrupt service definition cannot be used as a
  memory amplifier.
- Directory listings are capped at 256 entries (`directoryNames()`); nvm alias chasing is capped at depth 8.

### 1.6 Enforcement as code — the OpenGrep rulepack

`security/opengrep/precise.yml` is a compiled rulepack — **148 rules**, generated `2026-04-30T09:09:41.198Z`,
each rule traceable to an advisory. It is the project's regression firewall against re-introducing boundary
bugs it has already fixed.

| Component | Path | Purpose | Audience |
| --- | --- | --- | --- |
| Compiled rules | `security/opengrep/precise.yml` | 148 precise rules, blocking in CI | Maintainers |
| Compiler | `security/opengrep/compile-rules.mjs` | Walks source rule YAMLs, rewrites IDs to `<source-id>.<original-id>`, injects metadata, validates with `opengrep scan --no-strict` against an empty target, drops parser-invalid rules, appends only new IDs (or `--update-existing` / `--replace-precise`) | Maintainers |
| Metadata gate | `security/opengrep/check-rule-metadata.mjs` | Enforces durable provenance on every committed rule | Maintainers |
| Policy rules | `security/opengrep/rules/openclaw-policy/no-raw-http2-connect.yml` | Forbids raw `http2.connect()` outside `src/infra/push-apns-http2.ts` so APNs honours managed proxy policy (CWE-441). Scoped to `src/**` and `extensions/**`, tests excluded | Maintainers |
| Advisory rules | `security/opengrep/rules/ghsa-82g8-464f-2mv7/` (skill env → `process.env`), `ghsa-fv94-qvg8-xqpw/` (SSH sandbox upload), `ghsa-j425-whc4-4jgc/` (host env overrides), `ghsa-qxgf-hmcj-3xw3/` (image download) | One directory per advisory: source `.yml` plus TS/JS scanner fixtures that must reproduce | Maintainers |
| Exclusions | `.semgrepignore` | Single source of truth for skipped paths; consumed automatically by opengrep/semgrep. States "Real product code should never match anything in this file" | Maintainers |

Metadata contract enforced on every rule (`check-rule-metadata.mjs`): `advisory-url`, `detector-bucket` (always
`precise`), `source-rule-id`, plus `ghsa` **or** `advisory-id`.

Rule examples worth naming because they encode security intent:

- `ghsa-2qj5-gwg2-xwc4.openclaw.prompt-unsanitized-literal-interpolation` — taint mode. Workspace paths
  (`workspaceDir`, `containerWorkspaceDir`, `cwd`, `mountPath`, `browserNoVncUrl`, `canvasRootDir`, …) flowing
  into a prompt-builder string literal without `sanitizeForPromptLiteral` or `wrapUntrustedPromptDataBlock`.
  The message cites CVE-2026-27001: Unicode control/format characters in paths break LLM prompt structure.
- `ghsa-25pw-4h6w-qwvm.openclaw.imessage-group-allowlist-merged-with-pairing-store` — CWE-863. DM pairing-store
  identities must never be merged into a group allowlist, and group authorization stays explicit.
- `ghsa-2prf-9cw7-fq62.whatsapp-reaction-requires-allowfrom-guard` — CWE-862/20. Reaction sends must pass
  `resolveWhatsAppOutboundTarget` first.
- `ghsa-25gx-x37c-7pph.openclaw-novnc-x11vnc-missing-auth` — CWE-306. Regex detector for `x11vnc -nopw`.
- `ghsa-82g8-464f-2mv7` — taint from `$CONFIG.skills.entries` / `skillConfig.env` into `process.env` writes,
  with explicit tuple-loop propagators and an *exact* sanitizer match on `sanitizeSkillEnvOverrides(...).allowed`.

The rule-quality contract in `security/README.md` is itself a statement of standards. A rule ships only as
(1) variant detector, (2) scoped behavioural regression, (3) exact regression canary, or (4) not at all — and
every current finding must be classified as the original issue or a true variant before the rule is committed.
Precise rules "should be silent on corresponding fixed behavior when a fix exists".

- Affects: **maintainers**; user-visible only insofar as fixed classes stay fixed.

---

## 2. Authentication, identity and sessions

### 2.1 Local tokens

| Mechanism | Evidence | Notes |
| --- | --- | --- |
| Gateway token | `.env.example` `OPENCLAW_GATEWAY_TOKEN` | Auto-generated on first start if unset; operator may supply `openssl rand -hex 32`. **The gateway refuses to start if the token equals the documented example placeholder** — a deliberate guard against copying tutorial values verbatim |
| Password alternative | `OPENCLAW_GATEWAY_PASSWORD` | Token **or** password, not both |
| Token files | `gateway-run-argv.mjs` — `--token-file`, `--password-file` | File-based supply so secrets need not appear in argv |
| Auth mode flag | `gateway-run-argv.mjs` — `--auth` | Selects auth mode at launch |
| Render blueprint | `render.yaml` — `OPENCLAW_GATEWAY_TOKEN: generateValue: true` | Platform-generated |
| Compose | `docker-compose.yml` — `OPENCLAW_GATEWAY_TOKEN: ${OPENCLAW_GATEWAY_TOKEN:-}` | Empty by default; operator must set it |
| Insecure-WS escape | `OPENCLAW_ALLOW_INSECURE_PRIVATE_WS` | Explicit opt-in for private-network plaintext WS |

Documentation: `docs/gateway/authentication.md`, `docs/gateway/protocol/auth.md`, `docs/cli/security.md`,
`docs/gateway/security/access-control.md`, `docs/gateway/trusted-proxy-auth.md`, `docs/gateway/1password.md`,
`docs/gateway/cloudflare-access.md`, `docs/gateway/operator-scopes.md`.

- Affects: **users**.

### 2.2 Pairing, devices and device identity

| Element | Path |
| --- | --- |
| Pairing CLI | `docs/cli/pair.md`, `docs/cli/pairing.md` |
| Devices CLI | `docs/cli/devices.md` |
| Pairing semantics | `docs/channels/pairing.md`, `docs/gateway/pairing.md`, `docs/nodes/pairing-and-status.md` |
| Protocol | `docs/gateway/protocol/rpc-devices-nodes-and-approvals.md` |
| Identity | `docs/cli/id.md` (OpenClaw ID), `docs/specs/native-local-personal-identity.md` |
| Device model | `docs/reference/device-models.md` |
| Device storage (iOS) | `apps/{ios,shared/OpenClawKit}/Sources/**/DeviceAuthStore.swift` (per security review policy) |
| Device storage (Android) | `apps/android/app/src/main/java/ai/openclaw/app/gateway/DeviceAuthStore.kt` |
| Revocation | `src/gateway/**/*device-revocation*.ts`, `*device-worker-revocation*` |
| Pairing policy hot-reload | `test/e2e/qa-lab/runtime/gateway-config-hot-reload-pairing.ts` |
| Bot/self-identity gating | `qa/scenarios/channels/matrix-allowbots-*.yaml` (7 scenarios) |

Node-host identity is bound in-process, not just in config: `cli-invocation.mjs` writes
`OPENCLAW_CLI_RESPAWN_PARENT` = parent PID, and `cli-parent-lifetime.mjs` consumes and **deletes** it
immediately, then rejects a different parent. That prevents a detached worker from inheriting the
parent-lifetime contract.

- Affects: **users**.

### 2.3 Session scope and expiry

| Concern | Evidence |
| --- | --- |
| Session identity is routing, not auth | `docs/gateway/security/trust-model.md`: "`sessionKey` … is a routing selector, not an authorization token" |
| Per-room vs shared sessions | `qa/scenarios/channels/dm-per-room-session.yaml`, `dm-shared-session.yaml`, `group-scope-main-binding.yaml`, `thread-isolation.yaml`, `session-scope-continuity.yaml` |
| Visibility default | `tools.sessions.visibility` = `all`; alternatives `agent`, `self`, `tree` |
| Session method scopes | `src/shared/session-method-scopes*.ts`, `src/gateway/**/*session-method-policy*.ts` |
| Pruning and state | `docs/concepts/session-pruning.md`, `docs/concepts/session-state.md`, `docs/reference/session-management-compaction/**` |
| Wire versioning | `docs/gateway/protocol/versioning.md` |
| Scored capability | `taxonomy.yaml`: `session-memory.cli-session-and-transcript-management`, `token-management`, `session-routing` |

**Gap stated plainly:** no per-session wall-clock expiry is documented in the material read. The documents
found describe scopes, visibility, pruning and compaction — not an expiry timer. This is "not documented", not
"not implemented".

- Affects: **users**.

### 2.4 Multi-user

`docs/concepts/multi-user.md`, `docs/cli/users.md`, `docs/gateway/operator-scopes.md` (named operator roles
bounding what a teammate's connection can do), `docs/concepts/user-model.md`, `docs/start/multiplayer.md`.

The trust model is unambiguous that this is collaboration, not tenancy: named roles are "collaboration
guardrails, not tenant isolation". Adversarial separation requires separate Gateways, ideally separate OS
users or hosts. `tools.agentToAgent.allow` and per-agent `send-only` delegation exist as narrowing controls —
and the docs state that send-only is "permission to ask a privileged agent to act, not a guarantee that it will
refuse to disclose data".

- Affects: **users**.

---

## 3. Deployment

### 3.1 Container

`Dockerfile` — multi-stage, digest-pinned, works with Docker, Buildx and Podman.

| Property | Value from source |
| --- | --- |
| Build base | `docker.io/library/node:24.22.1-trixie@sha256:e8bc2eed…` |
| Runtime base | `docker.io/library/node:24.22.1-trixie-slim@sha256:43b9ba11…` — the file states the runtime image "is always trixie-slim" |
| Bun | `docker.io/oven/bun:1.4.4@sha256:1d22548f…`, copied from the official image rather than curl-fetched |
| Pinning rationale | In-file: "Base images are pinned to SHA256 digests for reproducible builds. Dependabot refreshes these reviewed base snapshots" |
| Plugin opt-in | `--build-arg OPENCLAW_EXTENSIONS="diagnostics-otel,matrix"` — manifest ids or source directory names |
| Build memory | `OPENCLAW_DOCKER_BUILD_NODE_OPTIONS="--max-old-space-size=8192"`; dependency install uses 2048 MB with an explicit comment about exit 137 on small VMs |
| Provenance | `GIT_COMMIT`, `OPENCLAW_BUILD_TIMESTAMP`, `OPENCLAW_DOCKER_BUILD_VERSION` placed **after** the dependency layer so a new timestamp does not invalidate install |
| Stage hygiene | Manifest-only extraction stage; both installs start without `node_modules` so pnpm never renames an OverlayFS-inherited directory |
| Native check | `scripts/docker/verify-native-addons.sh`, run twice (prod deps and build) |
| Permissions | `find /app … -exec chmod a+rX` normalises host modes copied in |

`docker-entrypoint.mjs` is a 42-line activation shim: resolves `argv[0]` through `PATH` with
`fs.constants.X_OK` + `statSync().isFile()` + `realpathSync`, then `process.execve()`s so **tini keeps
supervising the original command directly** rather than a shell. Unknown command → exit 127, with a message.

### 3.2 Compose

`docker-compose.yml` — two services, `openclaw-gateway` and `openclaw-cli`.

| Hardening | Value |
| --- | --- |
| Capabilities | `cap_drop: [NET_RAW, NET_ADMIN]` on both services |
| Privilege escalation | `security_opt: [no-new-privileges:true]` on both |
| Init | Gateway `init: true`; the CLI deliberately has no init because the Gateway is PID 1 in the shared namespace and reaps orphans — "a second docker-init would warn on every run" |
| CLI namespaces | `network_mode: service:openclaw-gateway` **and** `pid: service:openclaw-gateway`. The PID namespace is required: state writes verify the running Gateway's lock holder, and "without it, config and channel writes are refused" |
| Env pinning | `OPENCLAW_STATE_DIR`, `OPENCLAW_CONFIG_PATH`, `OPENCLAW_CONFIG_DIR`, `OPENCLAW_WORKSPACE_DIR` pinned container-side, with a comment recording that a macOS host path imported from `.env` previously caused `mkdir '/Users' EACCES` |
| Secrets mount | `OPENCLAW_AUTH_PROFILE_SECRET_DIR` → `/home/node/.config/openclaw`, i.e. auth-profile key material lives **outside** the mounted state dir |
| Sandbox | Docker socket mount is commented out and documented, with `DOCKER_GID` guidance and `OPENCLAW_SANDBOX=1` setup path |
| Health | `node dist/docker-healthcheck.js`, 30 s interval, 5 s timeout, 5 retries, 20 s start period |
| Restart | `unless-stopped` |
| Host reach | `extra_hosts: host.docker.internal:host-gateway` so local model providers are reachable on Linux Docker Engine too |

### 3.3 Fly.io

| File | Posture |
| --- | --- |
| `fly.toml` | Public: `http_service` on internal port 3000, `force_https = true`, `min_machines_running = 1`, health check `GET /startupz` (15 s interval, 2 m grace), 2 GB volume at `/data`, `NODE_OPTIONS=--max-old-space-size=1536` |
| `deploy/fly.private.toml` | Hardened: **no `[http_service]` block at all** — no public ingress allocated. Access only via `fly proxy`, WireGuard or `fly ssh console`. The header names the intended use: outbound-only, tunnel-based webhooks, hidden from scanners |

Both run `node dist/index.js gateway --allow-unconfigured --port 3000 --bind lan`.

### 3.4 Render

`render.yaml`: Docker runtime, starter plan, `dockerCommand: node openclaw.mjs gateway --allow-unconfigured`.
The file explains the flag itself: the image CMD has no `--allow-unconfigured`, and a fresh disk without
`openclaw.json` would exit before binding — Render has no shell before first boot, so it must come from the
blueprint. Health check `/startupz`; generated `OPENCLAW_GATEWAY_TOKEN`; 1 GB disk at `/data`.

### 3.5 Optional self-hosted browser engine

`deploy/lightpanda/` — provenance and licence dossier for the optional CDP engine.

| File | Content |
| --- | --- |
| `README.md` | AGPL boundary analysis: the OpenClaw adapter is MIT; Lightpanda 1.0.2 is AGPL with an upstream declaration inconsistency (`AGPL-3.0-only` in LICENSING.md versus "or later" in the source header). States explicitly that this "is not an MIT-only stack or a certification that every deployment is legally compliant" and that the sample "does not establish that mirroring or repackaging them satisfies redistribution obligations" |
| `compose.yaml` | Pinned image index `sha256:5d1d724c…`; `LIGHTPANDA_DISABLE_TELEMETRY=1`, `LIGHTPANDA_DISABLE_CORE_DUMP=1`; `cap_drop: [ALL]`; `no-new-privileges`; `stop_signal: SIGTERM`; healthcheck does a real CDP WebSocket-upgrade probe via `/dev/tcp` rather than a `--version` call |
| `compose.host.yaml` | Host-native Gateway variant |
| `SHA256SUMS` | All four official Linux/macOS x86-64/ARM64 digests |

Verification results are recorded honestly, including a failure: shadow-DOM clicking failed in Playwright's
hit-target check (`root.elementsFromPoint is not a function`), and no forced click, page polyfill or action
replay was used to bypass it. Docker route execution, Windows, Linux ARM64 and both macOS architectures are
marked **unverified**.

### 3.6 Release channels and auto-update

| Artifact | Content |
| --- | --- |
| `appcast.xml` | Sparkle RSS appcast, latest `2026.12.10`, `sparkle:version 2612001090`, `minimumSystemVersion 26.2`, release HTML in `<description><![CDATA[…]]>` |
| `appcast-arm64.xml`, `appcast-x86_64.xml` | Per-architecture appcasts |
| `package.json` `openclaw` block | Update/migration contract: `updateAdmissionProtocol: 1`, `updatePreflightProtocol: 1`, `nodeLauncherTransport: "byte-pipe-v1"`, `schemaVersions: { state: 42, agent: 48 }`, `databaseEngines: [sqlite, postgres]` |

The schema pair is load-bearing, not decoration: `node-host-launcher.mjs` refuses to activate a new runtime when
`schemaVersions.state` or `.agent` differ — "Automatic node activation cannot change database schema versions."

Update documentation: `docs/install/updating.md` plus `docs/install/updating/{automatic-updates,implementation-background,rollback-and-recovery,update-methods}.md`,
`docs/cli/update.md` plus `docs/cli/update/{how-updates-run,repair-and-recovery,status-and-history}.md`,
`docs/install/development-channels.md`, `docs/install/update-troubleshooting.md`.

### 3.7 CI policy

| File | Content |
| --- | --- |
| `.ci-policy.md` | One paragraph, normative: "CodeQL batches main scans hourly to reduce repeated work under high merge volume; PR and manual scans remain enabled, and successful per-category proof expires after 24 hours." |
| `.github/workflows/` | 133 workflows |
| `.github/codeql/` | 24 CodeQL configurations plus a custom query pack |
| `.crabbox.yaml` | Remote-proof profiles: `provider: boat`, `market: on-demand` (explicitly not spot — the comment says regional spot quota is too small), `capacity.strategy: most-available`, an env allowlist of roughly 90 `OPENCLAW_*` variables, and sync excludes (`.artifacts`, `.codex`, `playwright-report`, `test-results`) |
| `.github/package-trusted-sources.json`, `.github/retired-sticky-disks.json` | Trusted-source and retired-infrastructure ledgers |
| `.github/dependabot.yml`, `.github/labeler.yml`, `.github/ISSUE_TEMPLATE/**`, `.github/pull_request_template.md` | Contribution machinery |

CodeQL configurations are named by the boundary they defend, which makes them the most legible statement of
perceived attack surface: `actions`, `agent-runtime`, `android`, `channel-runtime`, `config-boundary`,
`core-auth-secrets`, `gateway-runtime`, `macos`, `mcp-process`, `memory-runtime`, `network-runtime`,
`network-ssrf`, `plugin-boundary`, `plugin-sdk-package-contract`, `plugin-sdk-reply-runtime`, `plugin-trust`,
`process-exec`, `provider-runtime`, `session-diagnostics`, `ui-control-plane`, `web-media-runtime` — each in a
`critical-security` and/or `critical-quality` variant.

Custom query pack `.github/codeql/openclaw-boundary/`: `qlpack.yml`, `codeql-pack.lock.yml`, and two queries —
`managed-proxy-runtime-mutation.ql` and `raw-socket-callsite-classification.ql` — with expected-output test
fixtures covering `.js`, `.mjs`, `.mts` and `.ts` source shapes plus an explicit `unrelated/src/client.ts`
negative case.

CI documentation: `docs/ci.md` plus `docs/ci/{adaptive-testing,capacity,checkout,local-proof,pipeline,routing-costs,runners,scheduled-workflows,scope-and-routing,watching-runs,release-validation}.md`,
`docs/ci/scope-and-routing/{job-budgets,manual-dispatches,node-test-lanes,selection}.md`, and
`docs/ci/release-validation/{full-release-validation,install-smoke-and-docker-e2e,live-and-e2e-shards,package-acceptance,plugin-prerelease}.md`.

### 3.8 Security-relevant workflows

`security-review.yml`, `opengrep-precise.yml` (PR diff: `--changed --sarif --error`),
`opengrep-precise-full.yml` (manual dispatch, full tree), `dependency-audit.yml`, 25 `codeql*.yml`,
`workflow-sanity.yml`, `node-runtime-compat.yml`, `node-runtime-conformance.yml`, `install-smoke.yml`,
`package-acceptance.yml`, `update-migration.yml`, `sandbox-common-smoke.yml`,
`stable-release-source-compatibility.yml`, `ios-signing-keychain` action (temporary keychain for signing).

- Affects: **maintainers** (mechanics); **users** transiting to product through release gates.

---

## 4. Runtime resilience — every top-level `.mjs`

Each entry states the problem the file solves, because these files are invisible until they fail.

| File | Problem it solves | Audience |
| --- | --- | --- |
| `openclaw.mjs` (746 lines, `bin`) | The single entry point. Sequence: parent-death watchdog → Node/SQLite admission → private-runtime recovery → compile-cache respawn decision → release-launcher forwarding → browser native-host fast path → version/help fast paths → package lifecycle completion → warning filter → import `dist/entry.(m)js`. Ordering is deliberate: "Resolve Node before loading pending package lifecycle code or any built runtime modules" | Users |
| `cli-invocation.mjs` | Owns executable identity across packaging modes. Reads and validates `manifest.json` beside the executable: `schemaVersion 1`, `mode` ∈ {jit, bytecode, aot}, non-blank `executable.path` / `runtime.path` / `openclaw.version` / `bun.version`; rejects absolute paths and any `..` escape; a standalone executable **cannot** run another installation's entry script. Also carries `BUN_BE_BUN=1` so a compiled Bun binary can execute disk programs | Users (packaged installs), maintainers |
| `cli-parent-lifetime.mjs` | Solves orphaned CLI children. Writes the parent PID to `OPENCLAW_CLI_RESPAWN_PARENT`, **deletes it from the environment** so detached workers cannot inherit it, validates against `process.ppid`, then watches IPC `disconnect`. On parent death: SIGTERM, then SIGKILL after `GATEWAY_SHUTDOWN_RESERVE_MS` | Users |
| `cli-root-options.mjs` | Solves pre-Commander argv ambiguity — launchers must classify a command *before* loading the CLI. Defines root grammar (`--dev`, `--no-color`, `--profile`, `--log-level`, `--container`), the `--` terminator, negative-number value acceptance, and `rewriteUpdateFlagArgv` for the legacy root `--update` spelling | Maintainers |
| `gateway-run-argv.mjs` | Detects a **foreground** `gateway [run]` so respawn logic knows an extra parent would wrap a long-lived server. Flag inventory includes `--port`, `--bind`, `--token`, `--token-file`, `--auth`, `--password`, `--password-file`, `--tailscale`, `--ws-log`, `--raw-stream-path`, `--allow-unconfigured`, `--reset`, `--update-canary`, `--compact` | Users |
| `gateway-shutdown-budget.mjs` | One arithmetic source of truth for stop policies: drain 315 s, reserve 10 s, supervisor exit margin 5 s, replacement window 60 s, force-kill grace 1 s, update signal grace 35 min. Includes floor arithmetic so a supervisor deadline under 20 s still yields a positive budget | Maintainers |
| `node-version.mjs` | Zero-dependency version contract usable before `dist`. Floors: `>=24.16.0 <25` or `>=26.1.0` (Node 26 recommended); Bun floor 1.4.4. Separate **security** floors 24.22.1 / 26.12.1 emit a warning about TLS trusting certificates signed with keys compromised in the October 2026 eMudhra incident — a warning, not an admission block. Also classifies which commands may run on an unsupported Node: a command qualifies as "diagnostic" only if it never opens a live database writable and never starts a Gateway or repair agent | Users |
| `node-sqlite.mjs` | Turns "does this runtime work" into a verdict: node:sqlite present; TEXT round-trips embedded NUL (nodejs/node#61954 truncation bug); blob and json round-trip; SQLite WAL-reset-safe; Node line supported. Caches the result on `globalThis` so launcher and runtime chunks share one probe | Users |
| `node-sqlite-capabilities.mjs` | The probe itself: `:memory:` database, `CREATE TABLE probe`, insert `"a\u0000b\u0000"` as text/blob/json, read back and byte-compare, read `sqlite_version()`. Also `isSqliteWalResetSafeVersion` (3.51.3+, 3.50.7+, 3.44.6+) | Maintainers |
| `node-runtime-env.mjs` | Environment hygiene before anything else loads. Detects `NODE_DEBUG_NATIVE` inspector-server logging at startup (which would conflict with the inspector); implements Node's `NODE_OPTIONS` grammar (spaces, double quotes, backslash escapes inside quotes only); detects any startup hook (`--import`, `--require`, `--loader`, `-r`); can strip them for dedicated process owners; rewrites `PATH` so lifecycle children use the selected Node | Maintainers |
| `node-runtime-recovery.mjs` | The rescue path when the current Node cannot run OpenClaw. Discovers candidates in fixed order — managed Gateway service definition, `PATH`, nvm default, fnm, Volta, Homebrew `node@26`/`node@24` — and verifies each by spawning a probe with a **sanitized environment** (only `SystemRoot`, `WINDIR`, `TEMP`, `TMP`, `TMPDIR` pass through, so preload hooks, native-library overrides and app secrets never reach the probe), 5 s timeout, `SIGKILL`, 64 KB output cap. Service definitions are *data*: launchd plist, systemd unit and Windows `gateway.cmd` are parsed, and the code states "Never execute a shell, service wrapper, or manager shim". Windows `.cmd` reading handles BOMs, an `@chcp` preamble, an `@rem openclaw-launcher-encoding=` marker, and refuses undecodable code pages rather than guessing. Also owns `runRespawnedChild`: IPC stdio, signal forwarding, bounded escalation, exit-code preservation (130/143, `128+signal`) | Users |
| `node-runtime-update.mjs` | Offers a **private, per-user** Node install under `<state>/tools/cli-node` when recovery finds nothing. Gated hard: x64/arm64 only; glibc runtime required on Linux (Alpine's apk/sudo path excluded); interactive TTY only; refused under `CI`, `--non-interactive`, `--json`, `--yes`; prompt is `Y/N [N]` defaulting to **no**; the message states it "will not change system Node.js, shell settings, or Gateway services". Runs `scripts/install.ps1 -NodeOnly` or `scripts/install-cli.sh --node-only`, then re-probes the published alias through the same trust checks | Users |
| `node-host-launcher.mjs` | Supervises `node run` / `connect` across runtime changes without dropping the agent. Private framed JSON channel (4-byte length prefix, 1 MB frame cap, 256 concurrent writes, 4 MB backlog) with Node IPC fallback; `nodeLauncherTransport: byte-pipe-v1` lets mixed-version updates interoperate. Managed runtimes live in `<state>/node-runtime/releases` behind a `current` junction; activation takes an `O_EXCL` `0600` lock containing `pid:uuid` and releases it only if **dev + inode + contents** still match; refuses schema changes; enforces a 12-hour minimum between automatic restarts; a candidate has 5 minutes to report ready or the previous runtime is restored; `current.previous` exists because Windows cannot replace a directory junction | Users |
| `node-compile-cache.mjs` | Node bytecode cache lifecycle without leaking disk or stalling the event loop. Namespaces the cache `openclaw/<version>/<build-marker>` (marker = sha256 of `dist/build-info.json` `buildId`, else package mtime+size); disables itself when `process.permission` is set (a detached process cannot inherit permission grants) or when IPC is connected; caps Windows cache paths at 200 characters due to nodejs/node#66438 (hangs at 240/245); a detached maintenance process prunes with hard limits of 512 MB, 4096 files, 7 days, 30 s budget and 16 384 visits, using a lock **outside** the namespace so acquiring it cannot claim completion. In a foreground Gateway the main thread skips synchronous flushes because they stall the loop | Users |
| `gateway-prewarm.mjs` | Warms bytecode without side effects: imports only `dist/gateway-prewarm.js`, never starts a Gateway, never reads configuration or state, then `flushCompileCache()` | Users (startup latency) |
| `worker-heap-flag.mjs` | Solves per-worker heap inheritance. If a heap flag is already in `execArgv`/`NODE_OPTIONS`, resets future isolates with `--max-old-space-size=0 --max-heap-size=0` via `setFlagsFromString`; emits a warning instead when immutable flags (`--freeze-flags-after-init`, `--abort-on-contradictory-flags`) make the change un-catchable. Also `setFutureWorkerSemiSpaceMiB` | Maintainers |
| `docker-entrypoint.mjs` | Explained in 3.1 | Users |
| `release-launcher-forward.mjs` | Solves the post-update identity split: service definitions, PATH shims and scripts written before conversion keep naming the old tree. Reads `.openclaw-launcher` (or `.git/openclaw-launcher`); when running as root it requires the whole launcher path chain to be root-owned and not group/other-writable, and refuses with an explanatory error otherwise; sets `OPENCLAW_RELEASE_LAUNCHER_FORWARDED=1` and imports the launcher | Users |
| `standalone-runtime-profile.mjs` | Reports whether the executing image is `embedded-aot` or `dynamic-execution`, from compiler-owned `__openclawStandaloneBuildInfo` | Maintainers |
| `runtime-process-bootstrap.generated.mjs` | Generated entrypoint resolver for external/tooling/dependency entries (`sourceCli`, `cliLauncher`, `gatewayEntry`, `gatewayIndex`, `preinstall`, `postinstall`, `fsSafePrebuild`, Kysely/npm-lock/test-selector tools) so generated bundles find the real root | Maintainers |
| `runtime-process-scripts.generated.mjs` | Generated script assets, materialized with `mode 384` (0o600) and `wx` (no overwrite) into `openclaw-script-*` temp directories with explicit disposal. Assets: `bunSqliteLibraryProbe`, `packageCliNodeProbe`, `nodeRuntimeProbe`, `daemonRuntimeProbe`, `updateStateSizes`, `updateNativeGate`, `managedUpdateHandoff` (`handoff.cjs`), `workspaceQuiescence`. Also the **plugin runtime process manifest** — every worker/daemon entrypoint per plugin: browser native-host and relay daemon, browser profile filesystem and setup, quickjs code-mode, codex stdio/catalog/session-history, Discord audio, document extractor, web readability, file-transfer dir-fetch and dir-list, iMessage chat-db, knowledge registry and storage, mxc launcher, 1Password and Vault secret-ref resolvers, memory search/index/publication/standing-intents/entry-origins, memory-lancedb stats, memory-wiki query, OpenAI realtime audio and socket, telegram ingress and widget check, ONNX inference, team-reports store and run, logbook store, workboard sqlite | Maintainers |
| `*.d.mts` siblings | Type declarations for the above, shipped per `package.json` `files` | Maintainers |

Two properties here are security properties rather than plumbing:

1. **The probe environment is an allowlist, not a filter.** `isUsableNode()` builds `{ NODE_NO_WARNINGS: "1" }`
   plus five system variables. Everything else — preload hooks, `NODE_OPTIONS`, API keys — is dropped.
2. **A service definition is data.** `managedServiceNode()` extracts a `node`/`node.exe` path from launchd,
   systemd or a Windows `.cmd`, and returns it only if absolute with a basename matching `node(.exe)?`.

Also worth recording: `node-runtime-recovery.mjs` and the generated probes deliberately duplicate logic
(`formatRespawnErrorDetail` mirrors `packages/normalization-core/src/error-coercion.ts`) because "Startup-only
bootstrap cannot depend on dist or installed packages". That duplication is intentional and documented in the
file, not an oversight.

---

## 5. Diagnostics

### 5.1 Commands

| Command | Docs | Purpose |
| --- | --- | --- |
| `doctor` | `docs/cli/doctor.md`, `docs/cli/doctor/{running,checks,lint,health-contract,recovery,state-migrations,sqlite-maintenance}.md`, `docs/gateway/doctor/**` (7 files) | Diagnose and repair config, state, services, providers, workspace |
| `status` | `docs/cli/status.md` | Gateway/agent/channel status snapshot |
| `health` | `docs/cli/health.md`, `docs/gateway/health.md` | Health contract |
| `logs` | `docs/cli/logs.md`, `docs/logging.md`, `docs/gateway/logging.md`, `docs/platforms/mac/logging.md` | Log reading and tailing, including remote tailing (`test/e2e/qa-lab/runtime/remote-log-tailing-runtime.ts`, `qa/scenarios/cli/remote-log-tailing.yaml`) |
| `triage` | `docs/cli/triage.md` | Guided issue triage and export |
| `audit` | `docs/cli/audit.md`, `docs/gateway/audit.md` | Audit records. Repo `AGENTS.md` requires approval for changes here and states "provenance isn't authority" |
| `security` | `docs/cli/security.md`, `docs/gateway/security/running-the-audit.md`, `audit-checks.md` | Security audit and its checks |
| `backup` | `docs/cli/backup.md`, `docs/install/backups.md` | State backup |
| `storage` | `docs/cli/storage.md`, `docs/concepts/storage-locations.md` | Where state lives |
| `system` | `docs/cli/system.md` | System-level operations |
| support export | `test/e2e/qa-lab/runtime/gateway-support-export-runtime.ts`, `qa/scenarios/observability/gateway-support-export.yaml`, `qa/scenarios/personal/share-safe-diagnostics-artifact.yaml` | Redacted diagnostic bundle |
| diagnostics | `docs/diagnostics/flags.md` | Diagnostic flags |

`doctor` has a documented **health contract** (`docs/cli/doctor/health-contract.md`) and machine-readable
output: `test/e2e/doctor-json-errors.built-cli.e2e.test.ts` asserts the JSON error shape. And
`classifyUnsupportedNodeCommand()` in `node-version.mjs` lets `doctor`, `status`, `triage --json` and
`update status` run on an unsupported Node precisely because they never open a live database writable — a
deliberate "diagnose the broken runtime with the broken runtime" carve-out, with the exemption defined by flag
whitelists rather than by intent.

### 5.2 Health checks

| Mechanism | Evidence |
| --- | --- |
| Container health | `docker-compose.yml` → `node dist/docker-healthcheck.js` |
| Platform probes | `fly.toml` / `render.yaml` → `GET /startupz` |
| Cached health snapshots | `test/e2e/qa-lab/runtime/cached-health-snapshot-boundaries.ts`, `qa/scenarios/observability/cached-health-snapshot-boundaries.yaml`, `qa/scenarios/cli/cli-status-health-snapshots.yaml` |
| Channel health monitor | `qa/scenarios/observability/channel-health-monitor-lifecycle.yaml` plus its runtime |
| Account health over RPC | `qa/scenarios/observability/gateway-rpc-account-health.yaml`, `test/e2e/qa-lab/runtime/gateway-rpc-account-health.ts` |
| Stability runtime | `qa/scenarios/observability/gateway-stability-runtime.yaml` |
| Startup recovery | `test/e2e/qa-lab/runtime/doctor-gateway-startup-recovery.ts` |
| Gateway lock | `docs/gateway/gateway-lock.md`; the lock holder is verified by the CLI before state writes |

### 5.3 Crash reporting and telemetry

| Concern | Evidence |
| --- | --- |
| No in-house crash reporter found | No Sentry/Bugsnag/Crashpad dependency or module surfaced in the areas read. Do not assume one exists |
| Telemetry is outbound and opt-in | `docker-compose.yml` enumerates only `OTEL_EXPORTER_OTLP_*` variables, all defaulting to empty. Comment: "OpenTelemetry export is outbound OTLP/HTTP from the Gateway. Prometheus uses the existing authenticated Gateway route; it does not need a port" |
| Privacy stance | `docs/gateway/opentelemetry/privacy-and-trace-context.md` — a dedicated privacy document |
| OTel set | `docs/gateway/opentelemetry.md` plus `docs/gateway/opentelemetry/{configuration,model-calls-and-metrics,privacy-and-trace-context,setup,spans-and-events}.md` |
| Prometheus | `docs/gateway/prometheus.md`; `qa/scenarios/observability/diagnostics-prometheus-plugin-install.yaml`; the `observability` maturity profile scores `observability.prometheus` **and** `observability.prometheus-api-auth` — the metrics endpoint's auth is scored, not assumed |
| Telemetry doc | `docs/gateway/telemetry.md` |
| Boundary tests | `test/e2e/qa-lab/runtime/telemetry-runtime-boundaries.e2e.test.ts`, `diagnostic-events-boundary-runtime.ts`, `logging-file-boundary-runtime.ts` |
| Redaction | `qa/scenarios/personal/redaction-no-secret-leak.yaml`; `docs/gateway/security/secrets-and-storage.md`; repo `AGENTS.md`: "Never log message or tool content. Redact logs at export" |

- Affects: **users** (what leaves their host), **maintainers** (what may enter shared output).

---

## 6. Quality infrastructure

### 6.1 Pre-commit and staged-content guard

| Layer | Path | Standard enforced |
| --- | --- | --- |
| Git hook | `git-hooks/pre-commit` (7 lines) | `exec node scripts/pre-commit/guard-staged-content.mjs`; fails closed if the checkout root cannot be located |
| Framework | `.pre-commit-config.yaml` | Installed via `prek` (`prek install`), not classic `pre-commit` |
| Hygiene | `pre-commit-hooks` v6.0.0 | trailing-whitespace, end-of-file-fixer (both excluding `docs/`), check-yaml multi-document, large-file cap **500 KB**, check-merge-conflict |
| Shell | shellcheck v0.11.0 | `--severity=error` only — the comment says "Only fail on errors, not warnings/info" |
| Workflows | actionlint (pinned SHA, comment cites a ShellCheck stdin deadlock fix), zizmor v1.31.1 | zizmor at `--min-severity=medium --min-confidence=medium`, `--persona=regular` |
| Python | ruff v0.17.3 on `skills/**/*.py`, plus `pytest -q -c skills/pyproject.toml skills` | Skills scripts are actually tested before commit |
| Secrets | `node scripts/detect-private-keys.mts` | Private-key detection over all text types; the scanner owns its own exclude list |
| Supply chain | `node scripts/ci-production-audit.mjs` | **Advisory only** — "Advisory findings are visible but never block commits" |
| Lint | `oxlint --type-aware src test` | Type-aware, not syntax-only |
| Format | `oxfmt --check src test` | Checked, never rewritten |
| Swift | swiftlint plus `swiftformat --lint` | Excludes `**/OpenClawProtocol`, `**/HostEnvSecurityPolicy.generated.swift` |

### 6.2 Maturity scorecard

`taxonomy.yaml` plus `qa/maturity-scores.yaml` form a scored model of the product, and `docs/AGENTS.md`
forbids editing generated pages by hand ("Use `claw-score`. Edit `taxonomy.yaml` and `qa/maturity-scores.yaml`,
never generated pages").

| Field | Value |
| --- | --- |
| `version` / `process_version` | 1 / 3 |
| `snapshot` | `2026-05-26`, `origin/main@41eef4a7965` |
| Profiles | `smoke-ci` (deterministic PR proof, mock providers, Crabline channel driver), `personal-agent` (local assistant reliability via semantic coverage), `observability` (telemetry proof), `release` (live providers, channels, artifacts; `channelDriver: live`) |

`qa/maturity-scores.yaml` holds the numbers: **50 active surfaces, 280 category scores**.

| Rollup | Quality | Completeness |
| --- | --- | --- |
| Surface average | 65 (Alpha) | 71 (Beta) |
| Category average | 66 (Alpha) | 73 (Beta) |

Example surface: `gateway` — level Stable (M4), quality 80 Stable, completeness 88 Stable, LTS `partial`
(11 of 13 categories), last scored 2026-09-19 by `codex` at a recorded source ref. Categories carry
`lts.supported` with `lts.reason: human_override`, so overrides are recorded with a reason rather than applied
silently.

The `release` profile's category list is the project's own inventory of what it holds itself to, and it is
where security is enumerated explicitly: `security.approval-policy-and-tool-safeguards`,
`security.gateway-auth-and-remote-access`, `security.channel-access-control`, `security.device-and-node-pairing`,
`security.plugin-trust`, `security.credential-and-secret-hygiene`, plus the personal-profile additions
`security.approval-policy-approval-denial` and `security.redaction-personal-redaction`.

Docs: `docs/maturity/scorecard.md`, `docs/maturity/taxonomy.md`; workflow `maturity-scorecard.yml`.

### 6.3 Lint, format and build configs

`.oxlintrc.json`, `.oxfmtrc.jsonc`, `.npmrc`, `.gitattributes`, `.gitignore`, `.dockerignore`,
`tsconfig*.json` (7 project files: root, core, extensions, extensions.projects, packages, scripts, ui),
`vitest.config.ts`, `tsdown.config.ts`, `tsdown.ai.config.ts`, `actionlint.yaml`, `config/shellcheckrc`,
`config/swiftlint.yml`, `config/swiftformat`.

- Affects: **maintainers**.

---

## 7. `docs/` inventory

Roughly 1 100 Markdown/MDX documents. Exhaustive at directory level; per-file one-liners for every document in
the security and operations subtrees. Deep product subtrees are enumerated as directories with counts — naming
~600 provider and plugin pages individually would add no decision-relevant information.

### 7.1 Directory map

| Directory | Count | Covers |
| --- | --- | --- |
| `docs/` root | 12 | `index`, `AGENTS`, `docs.json`, `docs_map`, `ci`, `logging`, `network`, `vps`, `date-time`, `prose`, `agent-runtime-architecture`, `openclaw-agent-runtime` |
| `.generated/` | 1 | `README` plus config-baseline hash/count baselines and the SQLite session-transcript schema baseline |
| `.i18n/` | 2 | `README`, `translation-workflow`, plus 16 per-locale navigation JSONs |
| `announcements/` | 1 | BlueBubbles removal and the imsg iMessage path |
| `architecture/` | 1 | Writer admission authority |
| `automation/` (+`cron-jobs` 8, `hooks` 5) | 6 | Cron, hooks, IMAP, MCP events, standing orders |
| `channels/` | 49 | 30+ channel surfaces plus shared access control, groups, pairing, routing, bot-loop protection, ambient rooms |
| `channels/{discord,feishu,imessage,matrix,msteams,slack,telegram}` | 10/7/8/7/8/11/10 | Per-channel guides incl. access control, rich messages, threads, E2EE, troubleshooting |
| `ci/` (+`release-validation` 5, `scope-and-routing` 4) | 11 | See 3.7 |
| `cli/` | 70 | One page per command |
| `cli/{doctor,gateway,mcp,plugins,policy,update}` | 7/5/6/6/6/3 | Command groups |
| `concepts/` | 62 | Agent loop, context engine, memory, sessions, compaction, models, failover, presence, queue, retry, multi-user, soul, system prompt |
| `concepts/{active-memory,model-providers,qa-e2e-automation}` | 9/4/8 | Memory, providers, QA automation |
| `gateway/` | 62 | Runbook, config, auth, doctor, secrets, security, sandboxing, protocol, OTel, discovery, Tailscale, Cloudflare, 1Password |
| `gateway/{cloud-workers,config-agents,config-channels,config-tools,configuration,doctor,opentelemetry,protocol,sandboxing,secrets,security,troubleshooting}` | 12/8/6/6/4/7/5/13/12/5/16/6 | Grouped above |
| `help/` (+`faq` 13, `faq-first-run` 2, `testing` 10, `testing-live` 6) | 12 | FAQ, debugging, environment, support, test guides |
| `install/` (+`docker` 4, `updating` 4) | 40 | Per-provider install pages (fly, render, railway, hetzner, gcp, azure, digitalocean, oracle, northflank, daytona, exe-dev, nix, kubernetes, podman, docker, raspberry-pi, jetson, omarchy, …), migration, uninstall |
| `maturity/` | 2 | Scorecard and taxonomy |
| `nodes/` (+`talk` 4) | 21 | Node host, device commands, camera, screen, audio, location, exec, pairing |
| `platforms/` (+`mac` 17) | 10 | macOS/iOS/Android/Linux/Windows/ChromeOS incl. signing, permissions, notarization, health |
| `plugins/` | 75 | Authoring, SDK, harness, manifest, hooks, marketplace |
| `plugins/architecture-internals` | 8 | Load pipeline, gateway routes, provider hooks, packaging |
| `plugins/codex-harness` + `-reference` + `-runtime` | 9+9+9 | Codex integration incl. approval-and-sandbox, restricted turns, permissions |
| `plugins/knowledge` | 12 | Knowledge store, ingestion, provenance, retrieval |
| `plugins/manifest` | 7 | Capabilities, config-and-secrets, models, providers, surfaces |
| `plugins/reference/` | 186 | One page per bundled plugin or provider |
| `plugins/sdk-*` | 8+7+8+8+8+5+8 | Entrypoints, runtime, provider plugins, channel plugins, migration |
| `providers/` (+`ollama` 9, `openai` 9) | 88 | One page per model provider |
| `refactor/` | 3 | Internal refactor designs |
| `reference/` (+`database-schemas` 10, `full-release-validation` 7, `scripts` 7, `session-management-compaction` 6, `templates` 12, `test` 6) | 24 | AGENTS default, credits, DB schemas, device models, releasing, RPC, token use, transcript hygiene, secret conventions |
| `releases/` (+`2026.8.1` 23) | 47 | Per-version release notes |
| `security/` (+`THREAT-MODEL-ATLAS` 8) | 5 | See 7.2 |
| `specs/` | 2 | Codex supervision, native local identity proposal |
| `start/` (+`why-openclaw` 7) | 14 | Onboarding, wizard, docs directory, lore, multiplayer |
| `tools/` (+subdirs: `acp-agents` 7, `browser` 10, `code-mode` 9, `subagents` 7, `tts` 7, `skill-workshop` 1) | 72 | Every tool: exec, browser, code-mode, subagents, skills, TTS, media generation, search |
| `web/` (+`control-ui` 10) | 10 | Dashboard, control UI, webchat, TUI, notifications, URLs |

### 7.2 Security and trust — every document

| Document | Covers |
| --- | --- |
| `docs/security/THREAT-MODEL-ATLAS.md` | Threat model index: trust boundaries, data flows, risk matrix, recommendations summary, ATLAS technique mapping |
| `docs/security/THREAT-MODEL-ATLAS/reconnaissance.md` | AML.TA0002 — reconnaissance threats |
| `docs/security/THREAT-MODEL-ATLAS/initial-access.md` | AML.TA0004 — initial access |
| `docs/security/THREAT-MODEL-ATLAS/execution.md` | AML.TA0005 — execution. T-EXEC-001 direct prompt injection and siblings, each with ATLAS id, attack vector, affected components, current mitigations, residual risk and recommendations |
| `docs/security/THREAT-MODEL-ATLAS/persistence.md` | AML.TA0006 — persistence |
| `docs/security/THREAT-MODEL-ATLAS/defense-evasion.md` | AML.TA0007 — defense evasion |
| `docs/security/THREAT-MODEL-ATLAS/discovery.md` | AML.TA0008 — discovery |
| `docs/security/THREAT-MODEL-ATLAS/collection-and-exfiltration.md` | AML.TA0009 / TA0010 — collection and exfiltration |
| `docs/security/THREAT-MODEL-ATLAS/impact.md` | AML.TA0011 — impact |
| `docs/security/CONTRIBUTING-THREAT-MODEL.md` | How to contribute a threat entry |
| `docs/security/formal-verification.md` | Formal verification of security models |
| `docs/security/incident-response.md` | Incident response plan (linked from `SECURITY.md`) |
| `docs/security/network-proxy.md` | Network proxy behaviour |

| `docs/gateway/security/*` | Covers |
| --- | --- |
| `index.md` | Section landing |
| `trust-model.md` | The trust boundary (1.1) |
| `access-control.md` | Allowlists and access control |
| `tool-permissions.md` | Tool and agent permissions |
| `prompt-injection.md` | Prompt injection position |
| `rate-limiting.md` | Rate limiting |
| `network-exposure.md` | Network exposure and firewall rules |
| `exposure-runbook.md` | Pre-flight/rollback checklist before remote access changes |
| `hardened-baseline.md` | Hardened deployment baselines |
| `audit-checks.md` | What the security audit checks |
| `running-the-audit.md` | How to run it |
| `secrets-and-storage.md` | Secrets, storage and logs |
| `secure-file-operations.md` | Guarded file operations and their documented gaps |
| `browser-control.md` | Browser control risks |
| `dependency-locking.md` | Dependency locking policy |
| `operator-incident-response.md` | What an operator does when compromised |

| `docs/gateway/secrets/*` | Covers |
| --- | --- |
| `runtime-model.md` | How secrets resolve at runtime |
| `secretref-contract.md` | SecretRef contract and provider configuration |
| `secret-store-and-egress.md` | Shared secret store and egress proxy |
| `operations.md` | Operations and behaviour |
| `integration-examples.md` | Worked integrations |

| `docs/gateway/sandboxing/*` | Covers |
| --- | --- |
| `modes-scope-and-backend.md` | Mode, scope and backend selection |
| `what-gets-sandboxed.md` | Containment surface |
| `workspace-access.md` | Workspace visibility inside the sandbox |
| `multiple-folders-for-one-agent.md` | Multi-mount layout |
| `images-and-setup.md` | Images and provisioning |
| `setup-command.md` | `setupCommand` |
| `supported-capability-matrix.md` | Backend capability matrix |
| `docker-backend.md`, `podman-backend.md`, `openshell-backend.md`, `crabbox-backend.md`, `ssh-backend.md` | Per-backend detail |

### 7.3 Operations documents at the `docs/` root and in `start/why-openclaw`

| Document | Covers |
| --- | --- |
| `docs/index.md` | Docs entry |
| `docs/logging.md` | Logging model |
| `docs/network.md` | Networking |
| `docs/vps.md` | Linux server deployment |
| `docs/ci.md` | CI pipeline landing |
| `docs/docs_map.md` | Docs map source stub (generated expansion happens at publish) |
| `docs/auth-credential-semantics.md` | Auth credential semantics |
| `docs/agent-runtime-architecture.md`, `docs/openclaw-agent-runtime.md` | Runtime architecture |
| `docs/diagnostics/flags.md` | Diagnostic flags |
| `docs/prose.md` | OpenProse removal and migration |
| `docs/start/why-openclaw/the-trust-boundary.md` | Trust boundary rationale |
| `docs/start/why-openclaw/secrets.md` | Secrets rationale |
| `docs/start/why-openclaw/policy-as-code.md` | Policy-as-code rationale |
| `docs/start/why-openclaw/provenance.md` | Provenance rationale |
| `docs/start/why-openclaw/versioned-state-guarded-upgrades.md` | Versioned state and guarded upgrades |
| `docs/start/why-openclaw/identity-and-roles.md` | Identity and roles |

### 7.4 Reference documents that govern operations behaviour

`docs/reference/secret-placeholder-conventions.md` (fake credentials in all docs — enforced by `docs/AGENTS.md`),
`docs/reference/secretref-credential-surface.md` plus `secretref-user-supplied-credentials-matrix.json`,
`docs/reference/database-schemas/{code-change-rules,integrity-and-recovery,versioning,worker-access,worker-access-inventory,personal-data}.md`,
`docs/reference/RELEASING.md`, `docs/reference/full-release-validation/**`,
`docs/reference/pull-request-review-flow.md`, `docs/reference/transcript-hygiene.md`,
`docs/reference/token-use.md`, `docs/reference/api-usage-costs.md`.

- Affects: **users** and **maintainers** depending on the page.


### 7.5 Every `docs/cli/` page

Command reference is one page per command — this is the complete set, with the title the page carries.

| Page | Command group |
| --- | --- |
| `cli/index.md` — CLI reference | Landing |
| `cli/openclaw.md` — OpenClaw setup agent | Setup agent |
| `cli/setup.md` — Setup CLI | Setup |
| `cli/onboard.md` — Onboard | Onboarding |
| `cli/configure.md` — Configure | Config editing |
| `cli/config.md` — Config | Config read/write |
| `cli/completion.md` — Completion | Shell completion |
| `cli/gateway.md` — Gateway | Gateway control |
| `cli/agent.md` — Agent · `cli/agents.md` — Agents | Agent management |
| `cli/sessions.md` — Sessions · `cli/transcripts.md` — Transcripts CLI | Sessions and transcripts |
| `cli/resume.md` — Resume · `cli/attach.md` — Attach CLI | Reattach to work |
| `cli/tui.md` — openclaw tui · `cli/dashboard.md` — Dashboard CLI | Terminal and dashboard UI |
| `cli/status.md` — openclaw status · `cli/health.md` — Health | Status and health |
| `cli/doctor.md` — Doctor CLI (+7 subpages, 7.2) | Repair |
| `cli/logs.md` — Logs | Log access |
| `cli/triage.md` — Triage | Issue triage |
| `cli/audit.md` — Audit records | Audit trail |
| `cli/security.md` — Security CLI · `cli/policy.md` — Policy (+6 subpages) | Security and policy |
| `cli/secrets.md` — Secrets CLI · `cli/proxy.md` — Proxy | Secrets and egress |
| `cli/approvals.md` — Approvals | Approval queue |
| `cli/sandbox.md` — Sandbox CLI | Sandbox control |
| `cli/pair.md` — Pair · `cli/pairing.md` — Pairing CLI · `cli/qr.md` — QR | Pairing |
| `cli/devices.md` — Devices · `cli/id.md` — OpenClaw ID | Device identity |
| `cli/node.md` — Node · `cli/nodes.md` — Nodes CLI | Node hosts |
| `cli/users.md` — Users | Operator accounts |
| `cli/channels.md` — Channels · `cli/message.md` — Message | Channel ops and sends |
| `cli/webhooks.md` — Webhooks · `cli/hooks.md` — Hooks CLI | Inbound and hook automation |
| `cli/cron.md` — Automations (cron) | Scheduled work |
| `cli/worker.md` — Worker · `cli/infer.md` — Inference CLI | Cloud workers and inference |
| `cli/models.md` — Models | Model catalogue |
| `cli/memory.md` — Memory | Memory store |
| `cli/skills.md` — Skills CLI · `cli/wiki.md` — Wiki | Skills and knowledge |
| `cli/plugins.md` — Plugins CLI (+6 subpages) | Plugin lifecycle |
| `cli/mcp.md` — MCP (+5 subpages) | MCP servers and clients |
| `cli/browser.md` — Browser · `cli/file-transfer.md` — File transfers | Tools |
| `cli/acp.md` — ACP · `cli/agents.md` — Agents | External agent protocols |
| `cli/templates.md` — Templates · `cli/promos.md` — Promos | Workspace and prompt assets |
| `cli/voicecall.md` — Voicecall | Voice |
| `cli/clawbot.md` — Clawbot | Bot surface |
| `cli/workboard.md` — Workboard CLI | Task board |
| `cli/directory.md` — Directory · `cli/dns.md` — DNS · `cli/docs.md` — Docs | Lookup helpers |
| `cli/path.md` — Path · `cli/storage.md` — storage · `cli/system.md` — System | Layout and system ops |
| `cli/backup.md` — Backup · `cli/migrate.md` — Migrate · `cli/reset.md` — Reset · `cli/uninstall.md` — Uninstall CLI | State lifecycle |
| `cli/update.md` — Update (+3 subpages) | Updates |
| `cli/connect.md` — Connect · `cli/daemon.md` — Daemon | Connection and background service |

### 7.6 Every `docs/gateway/`, `docs/install/` and `docs/reference/` page

Gateway root (62 pages): `index` (runbook), `authentication`, `audit`, `background-process`, `bonjour`,
`cli-backends`, `clients`, `cloud-sessions`, `cloud-workers`, `cloudflare-access`, `configuration`,
`configuration-examples`, `configuration-reference`, `config-agents`, `config-automation`,
`config-browser-ui-desktop`, `config-channels`, `config-cloud-workers`, `config-extensions`,
`config-gateway`, `config-hooks`, `config-observability`, `config-runtime`, `config-secrets-env`,
`config-tools`, `diagnostics`, `discovery`, `doctor`, `embedding`, `external-apps`, `gateway-lock`,
`health`, `heartbeat`, `local-models`, `local-model-services`, `logging`, `multiple-gateways`,
`openai-http-api`, `openresponses-http-api`, `openshell`, `openshell-workers`, `opentelemetry`,
`operator-scopes`, `pairing`, `permission-modes`, `portals`, `postgresql`, `prometheus`, `protocol`,
`remote`, `restart-recovery`, `sandboxing`, `sandbox-vs-tool-policy-vs-elevated`, `secrets`,
`secrets-plan-contract`, `stable-https-url`, `tailscale`, `telemetry`, `tools-invoke-http-api`,
`troubleshooting`, `trusted-proxy-auth`, `1password`.

Subdirectories covered above: `cloud-workers` (12, incl. `security-model`, `session-lifecycle`),
`config-agents` (8, incl. `sandbox`), `config-channels` (6), `config-tools` (6, incl. `tool-policy`),
`configuration` (4, incl. `hot-reload`, `environment-variables`, `config-rpc`), `doctor` (7),
`opentelemetry` (5), `protocol` (13, incl. `auth`, `handshake`, `transport`, `versioning`,
`rpc-devices-nodes-and-approvals`), `sandboxing` (12), `secrets` (5), `security` (16), `troubleshooting` (6).

Install (40 pages + 8 in subdirectories): `index`, `installer` (internals), `node`, `node-compatibility`,
`bun`, `bun-compatibility`, `updating` (+4), `update-troubleshooting`, `development-channels`,
`backups`, `uninstall`, `migrating`, `migrating-claude`, `migrating-hermes`, `standalone`,
`standalone-aot-actions`, `docker` (+4: `compose-operations`, `environment-variables`,
`networking-and-storage`, `sandbox-and-troubleshooting`), `docker-vm-runtime`, `podman`, `fly`,
`render`, `railway`, `northflank`, `hetzner`, `digitalocean`, `gcp`, `azure`, `oracle`,
`hostinger`, `cloudflare`, `daytona`, `exe-dev`, `boat`, `upstash`, `kubernetes`, `nix`,
`ansible`, `macos-vm`, `raspberry-pi`, `jetson`.

Reference (24 root + 10 database-schemas + 7 full-release-validation + 7 scripts + 6
session-management-compaction + 6 test): `AGENTS.default`, `api-usage-costs`, `credits`,
`database-engines`, `database-schemas`, `device-models`, `full-release-validation`, `memory-config`,
`openclaw-ai`, `prompt-caching`, `pull-request-review-flow`, `release-performance-sweep`,
`RELEASING`, `rich-output-protocol`, `rpc`, `secret-placeholder-conventions`,
`secretref-credential-surface`, `session-management-compaction`, `session-start-measurement`,
`team-immutable-update-design`, `test`, `token-use`, `transcript-hygiene`,
`control-ui-warm-transcript-design`. Database schemas: `layout`, `versioning`,
`agent-schema-history`, `state-schema-history`, `integrity-and-recovery`, `personal-data`,
`storage-changes`, `code-change-rules`, `worker-access`, `worker-access-inventory`. FRV:
`stages`, `dispatch`, `continuation`, `profiles`, `release-checks`, `extended-stable`, `evidence`.
Maintainer scripts: `pr-preparation`, `pr-tooling`, `merge-admission`, `merge-recovery`,
`github-transport`, `prior-ci`, `remote-gates`. Test: `local`, `lanes`, `docker`, `performance`,
`remote-proof`, `runner-internals`. Templates: `AGENTS`/`AGENTS.dev`, `SOUL`/`SOUL.dev`,
`IDENTITY`/`IDENTITY.dev`, `USER`/`USER.dev`, `BOOT`, `BOOTSTRAP`, plus retired `HEARTBEAT`
and `TOOLS`, and four role packs (coordinator, researcher, reviewer, writer) each with `CLAW.md` and
`workspace/AGENTS.md`.

Two retirements are recorded as documentation rather than deletions: `reference/templates/TOOLS.md` is
titled "TOOLS.md retired" and `HEARTBEAT.md` is titled "Retired HEARTBEAT.md workspace file" — the project
documents removed surfaces instead of erasing them.

---

## 8. `examples/`

Two examples. Both are real and runnable, and both demonstrate a *contract* rather than a feature tour.

| Example | Purpose | What it demonstrates | Files |
| --- | --- | --- | --- |
| `examples/ai-chat` | "Smallest possible consumer of the published `@openclaw/ai` package" | `createLlmRuntime()` gives an isolated registry — nothing is registered globally by importing the package. `registerBuiltInApiProviders()` opts into eight transports (Anthropic, OpenAI Completions/Responses, Azure OpenAI, ChatGPT Responses, Google, Vertex, Mistral) with lazy SDK loading. Text deltas stream to stdout; stop reason and token usage go to **stderr**. Host policy (custom fetch, secret redaction, strict-tool defaults, logging) is injectable via `configureAiTransportHost`, with inert defaults. Plain ESM so bare `node index.mjs` runs | `index.mjs`, `package.json`, `README.md` |
| `examples/inline-incident` | Complete synthetic plugin tool returning a **data descriptor** for a native inline view | Interface version 1 independent of package version; no tool or model rerun when history mounts; the saved payload holds only an incident id so each mount may fetch fresh state (deliberately not a snapshot); acknowledgement goes through an `operator.write` Gateway method, **not** a model turn; rendering uses `textContent`, never HTML interpolation; explicit warning that production backends must check ACLs for the current viewer and must never treat a persisted id or the original tool caller's privileges as authority | `index.ts`, `control-ui.ts`, `control-ui.css`, `openclaw.plugin.json`, `package.json`, `README.md` |

The `inline-incident` README is the clearest short statement of plugin trust rules in the repo: missing or
unsupported renderers leave the saved summary **and** payload intact; the demo records are explicitly
documented as shared by all authorized operators with state reset on plugin reload.

- Affects: **users** developing against the SDK; **maintainers** as documentation fixtures.

---

## 9. `qa/` and `test/`

### 9.1 `qa/` (633 files)

| Element | Path | Purpose |
| --- | --- | --- |
| Scenario pack | `qa/scenarios/index.yaml` | Canonical QA pack, kickoff mission, operator identity |
| Scenarios | `qa/scenarios/<theme>/*.yaml` | One runnable scenario per file, roughly 560 files across `agents`, `channels` (largest — per-channel identity, access control, approvals, E2EE, media), `character`, `cli`, `config`, `goals`, `media`, `memory`, `models`, `observability`, `personal`, `plugins` |
| Replays | `qa/scenarios/jsonl-replay/*.jsonl` | Canned event streams: approval denial retry, gateway restart recovery, plan-mode boundaries, plugin lifecycle searchable tools, partial session recovery, repo triage tool loop, workspace edit loop |
| Credential broker | `qa/convex-credential-broker/` | Standalone Convex v1 lease broker for **pooled live credentials** — `credentials.ts`, `crons.ts`, `http.ts`, `payload_validation.ts`, `schema.ts`. This is how live-channel tests lease real accounts without shipping them |
| Maturity scores | `qa/maturity-scores.yaml` | 50 surfaces / 280 categories (6.2) |
| Frontier plan | `qa/frontier-harness-plan.md` | Big-model bakeoff and tuning loop |
| Docs | `qa/README.md`, `qa/scenarios.md` | Operator workflow: `qa suite` (executable frontier subset), `qa manual` (personality and style pass after the subset is green), `qa coverage` (scenario coverage inventory) |

Three properties from `qa/README.md` that are standards rather than conveniences:

1. Reply assertions wait for a **completion boundary** (`waitForCompletedQaReply`,
   `transport.waitForCompletedReply`). "Adapters without a completion boundary fail explicitly rather than
   falling back to the first matching outbound observation."
2. Restart traces are **content-free**: `restartTrace` in `qa-suite-summary.json` names the first failed step
   and its one-based YAML action path, and the README says "Share the trace, not the surrounding transcript or
   error details."
3. Generated-media scenarios count attachment deliveries **separately** from text progress and verify saved
   bytes plus the persisted completion reply.

- Affects: **maintainers**; indirectly users, because this is what is proven before release.

### 9.2 `test/` (1 096 files)

| Group | Examples | Covers |
| --- | --- | --- |
| CLI contract e2e | `cli-json-stdout.*.e2e.test.ts` (10 files), `cli-json-stdout-contract.test-support.ts` | The `--json` output contract per command group |
| Authority integration | `channel-message-read-authority.integration.test.ts`, `channel-verified-owner.integration.test.ts`, `cli-message-authority.integration.test.ts`, `codex-worker-authority.test-support.ts` | Message read authority, verified owner, worker authority |
| Runtime/e2e lab | `test/e2e/qa-lab/runtime/` (~230 files) | `agent-tool-safety-approvals`, `openclaw-sandbox-workspace-isolation`, `openclaw-tool-policy-gates`, `openclaw-workspace-mutation-tools`, `openclaw-exec-process-lifecycle`, `gateway-exec-approvals`, `gateway-node-exec-approvals`, `gateway-plugin-approvals`, `gateway-tls-pinning`, `gateway-ssh-tunnels`, `gateway-loopback-lan-access`, `gateway-protocol-artifacts`, `event-protocol-authz`, `native-cancellation-authz`, `doctor-auth-secretref-checks`, plus redaction and logging/file boundary runtimes |
| Doctor and state migration | `doctor-copied-state-migration`, `doctor-lease-contention`, `doctor-legacy-roster-deletion-journal`, `doctor-guest-session-upgrade`, `doctor-legacy-whatsapp-ack-migration` | Migration and repair safety |
| Built-CLI e2e | `test/e2e/*.built-cli.e2e.test.ts` | `gateway-unsafe-home`, `doctor-json-errors`, `gateway-run-launcher`, `backup-config-recovery`, `devices-list`, `browser-doctor` |
| Self-tests | `docker-entrypoint.test.ts`, `appcast.test.ts`, `architecture-smells.test.ts`, `control-ui-import-boundary.test.ts` | The launcher is tested; appcast parsing is tested; architecture rules and import boundaries are tested |
| Per-directory rule | `test/AGENTS.md` | One line of policy: call `vi.useFakeTimers()` directly so classification selects `vitest.unit-fast-fake-timers`; parallel `unit-fast` shares globals (`isolate: false`) |

`architecture-smells.test.ts` and `control-ui-import-boundary.test.ts` are notable because they test the
project's own structural rules rather than behaviour.

- Affects: **maintainers**.

---

## 10. Secrets and credentials

| Concern | Mechanism | Path |
| --- | --- | --- |
| Env precedence | process env → `./.env` → `~/.openclaw/.env` → `openclaw.json` `env` block; existing non-empty process env vars are **not** overridden | `.env.example` header |
| Placeholder guard | Gateway refuses to start when `OPENCLAW_GATEWAY_TOKEN` equals the documented placeholder | `.env.example` |
| Shell-env import | `OPENCLAW_LOAD_SHELL_ENV`, `OPENCLAW_SHELL_ENV_TIMEOUT_MS=15000` (bounded) | `.env.example` |
| Auth-profile key material | `OPENCLAW_AUTH_PROFILE_SECRET_DIR` kept **outside** the mounted state directory; `/home/node/.config/openclaw` in Compose | `.env.example`, `docker-compose.yml` |
| SecretRef contract | Declarative secret references resolved by providers | `docs/gateway/secrets/secretref-contract.md`, `docs/reference/secretref-credential-surface.md`, `src/secrets/**` |
| Secret store and egress | Shared store plus egress proxy so secrets need not be handed to the model process | `docs/gateway/secrets/secret-store-and-egress.md` |
| External resolvers | 1Password (`extensions/onepassword/onepassword-secret-ref-resolver.js`), Vault (`extensions/vault/vault-secret-ref-resolver.js`), both registered as runtime process entrypoints | `runtime-process-scripts.generated.mjs` |
| Keychain (Apple) | `KeychainStore.swift` under `apps/{ios,shared/OpenClawKit}/Sources` | `.github/security-review-policy.yml` |
| Secure prefs (Android) | `SecurePrefs.kt` under `apps/android/app/src/main/java/ai/openclaw/app` | ditto |
| Redaction modules | `**/*redact*.ts` across `src/{agents,config,gateway,infra,logging,plugins,proxy-capture,state}` and six `packages/*` | ditto |
| Commit-time secret gate | `scripts/detect-private-keys.mts` | `.pre-commit-config.yaml` |
| Docs placeholder convention | Every doc uses fake credentials | `docs/reference/secret-placeholder-conventions.md`, `docs/AGENTS.md` |
| Live test credentials | Pooled leases via `qa/convex-credential-broker` with TTL, heartbeat, role and payload caps (`OPENCLAW_QA_CREDENTIAL_LEASE_TTL_MS`, `_ROLE`, `_PAYLOAD_MAX_BYTES`, `_PAYLOAD_MAX_CHUNKS`, `_OWNER_ID`) | `qa/convex-credential-broker/**`, `.crabbox.yaml` env allowlist |
| Skill env injection | The known bug class (skill config → `process.env`) is blocked by a taint rule with an exact sanitizer match | `security/opengrep/rules/ghsa-82g8-464f-2mv7/` |
| Log hygiene | Repo `AGENTS.md`: never log message or tool content; redact logs at export. Boundary tests exist | `test/e2e/qa-lab/runtime/logging-file-boundary-runtime.ts` |
| Compile-cache isolation | Maintenance subprocess drops `NODE_OPTIONS`/`BUN_OPTIONS` and sets `NODE_DISABLE_COMPILE_CACHE=1`; cache maintenance is skipped entirely when `process.permission` is active | `node-compile-cache.mjs` |
| Probe isolation | Node recovery probes receive a five-variable env allowlist, so application secrets are never handed to a candidate binary | `node-runtime-recovery.mjs` |

`docs/auth-credential-semantics.md` is the semantic contract for what an auth credential is, linked from the
root `AGENTS.md` alongside `docs/gateway/secrets.md` and `SECURITY.md`.

- Affects: **users** (credential handling), **maintainers** (rules that keep it that way).

---

## 11. Overlap with AxCode

AxCode is the OpenCode fork with its engine in `D:\apps\Jewish-Code\opencode-app\packages\{cli,server,core}`.
Comparison is by capability, not by code.

| Capability | OpenClaw | AxCode verdict |
| --- | --- | --- |
| Runtime version admission plus SQLite feature probing | Explicit floors, NUL-round-trip probe, WAL-reset-safe version check, unsupported-Node command classification | **Not present as a launcher concern.** AxCode targets Bun and does not gate on `node:sqlite` capability. Net-new if wanted |
| Parent-lifetime watchdog for CLI respawns | `cli-parent-lifetime.mjs` with a private preload data URL | Not present. AxCode relies on process-tree teardown |
| Node discovery, recovery and private per-user install | `node-runtime-recovery.mjs`, `node-runtime-update.mjs` | Not applicable in the same form. The discovery pattern (PATH / nvm / fnm / volta / homebrew, probe with sanitized env) is portable |
| Compile-cache lifecycle with a bounded detached pruner | `node-compile-cache.mjs` | No equivalent cache-maintenance policy |
| Managed runtime activation (releases/current junction, inode-checked lock, schema guard, 12 h interval) | `node-host-launcher.mjs` | Overlaps in intent with AxCode's update flow; the schema-version refusal at activation is the notable extra |
| Advisory-traceable static analysis rulepack | 148 compiled OpenGrep rules, metadata gate, `.semgrepignore` as single source of truth | AxCode has lint and type checks but no regression firewall tied to advisories |
| Threat model and incident response documents | 13 ATLAS documents plus incident response and formal verification | Not present at this depth |
| Container hardening baseline | `cap_drop NET_RAW,NET_ADMIN`, `no-new-privileges`, PID/network namespace sharing rules, healthcheck | AxCode ships a container image; these specific drops and the PID-namespace lock-holder note are worth copying |
| Sandbox abstraction with five backends | `src/agents/sandbox/**` plus 12 documents | No multi-backend sandbox layer |
| Approval subsystem (CLI, RPC, in-chat, auto-review) | Yes, with QA coverage and denial semantics as contract | AxCode has permissions; it has no in-channel approval UX |
| OTel and Prometheus export with auth | Yes, with `prometheus-api-auth` as a scored capability | Partial overlap |
| Maturity scorecard as a product artifact | `taxonomy.yaml`, `maturity-scores.yaml`, rendered docs | Not present |

---

## 12. Gaps and limits of this extraction

Stated plainly so the report is not read as more than it is.

1. **`docs/` is inventoried exhaustively by directory; by file in the security, operations, CLI, gateway,
   install and reference subtrees.** Roughly 600 provider, plugin, channel, tool and concept pages are counted
   by directory, not individually described.
2. **Permission and approval internals were read from policy, docs and file names, not from
   `src/agents/sandbox/**` source.** The enforcement map in `.github/security-review-policy.yml` is accurate; the
   control flow inside those files is not asserted here.
3. **No session expiry feature was found.** Absence in the documents read is not proof of absence in source; it
   is reported as "not documented", not "not implemented".
4. **`qa/` was read at index level**, plus `README.md` and `scenarios.md`. The roughly 560 scenario files were
   enumerated by name and theme, not read individually.
5. **`test/` was enumerated by name and grouped by theme**; individual test bodies were not read.
6. **`security/opengrep/precise.yml` was read partially** — the first several rules plus the policy rule and one
   advisory rule. The count of 148 and the metadata contract come from the file header and
   `check-rule-metadata.mjs`, not from reading all 148 rules.
7. **`.github/workflows/` file names were enumerated (133)** and the security, CI, dependency and release subset
   identified; individual workflow bodies were not read, except `.ci-policy.md` and
   `.github/security-review-policy.yml`.
8. **No crash-reporter integration was found.** Stated as absence-of-evidence: nothing surfaced in the areas
   read, which does not prove the absence of any optional plugin providing one.