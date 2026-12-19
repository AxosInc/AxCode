export * as Config from "./config.js"

import { Record, Schema } from "effect"
import { ephemeral, inventory } from "./event.js"
import { Permission } from "./permission.js"
import { AbsolutePath, NonNegativeInt, optional } from "./schema.js"
import { ConfigAgent } from "./config/agent.js"
import { ConfigAutoJb } from "./config/auto-jb.js"
import { ConfigBudget } from "./config/budget.js"
import { ConfigMedia } from "./config/media.js"
import { ConfigCompaction } from "./config/compaction.js"
import { ConfigCommand } from "./config/command.js"
import { ConfigExperimental } from "./config/experimental.js"
import { ConfigFlag } from "./config/flag.js"
import { ConfigFormatter } from "./config/formatter.js"
import { ConfigHeartbeat } from "./config/heartbeat.js"
import { ConfigGuardrail } from "./config/guardrail.js"
import { ConfigGoal } from "./config/goal.js"
import { ConfigLSP } from "./config/lsp.js"
import { ConfigMCP } from "./config/mcp.js"
import { ConfigMarketplace } from "./config/marketplace.js"
import { ConfigPanel } from "./config/panel.js"
import { ConfigRemote } from "./config/remote.js"
import { ConfigModel } from "./config/model.js"
import { ConfigPlugin } from "./config/plugin.js"
import { ConfigPolicy } from "./config/policy.js"
import { ConfigProvider } from "./config/provider.js"
import { ConfigReference } from "./config/reference.js"
import { ConfigWebSearch } from "./config/websearch.js"
import { ConfigToolOutput } from "./config/tool-output.js"
import { ConfigWatcher } from "./config/watcher.js"
import { ConfigWarming } from "./config/warming.js"
import { ConfigWorktree } from "./config/worktree.js"

export class Info extends Schema.Class<Info>("Config.Info")({
  $schema: optional(Schema.String).annotate({
    description: "JSON schema reference for configuration validation",
  }),
  shell: Schema.String.pipe(optional).annotate({
    description: "Default shell to use for terminal and shell tool execution",
  }),
  model: ConfigModel.Selection.pipe(optional).annotate({
    description: "Default model to use when no session or agent model is selected",
  }),
  default_agent: Schema.String.pipe(optional).annotate({
    description: "Default primary agent to use when no session agent is selected",
  }),
  update: Schema.Literals(["disable", "notify", "auto"]).pipe(optional).annotate({
    description: "Disable updates, notify when one is available, or install updates automatically",
  }),
  share: Schema.Literals(["manual", "auto", "disabled"]).pipe(optional).annotate({
    description: "Control whether sessions may be shared manually, automatically, or not at all",
  }),
  enterprise: Schema.Struct({
    url: Schema.String.pipe(optional),
  })
    .pipe(optional)
    .annotate({
      description: "Enterprise sharing service configuration",
    }),
  username: Schema.String.pipe(optional).annotate({
    description: "Username displayed in conversations and used for telemetry identity",
  }),
  timezone: Schema.String.pipe(optional).annotate({
    description: "IANA time zone for schedules, e.g. America/Los_Angeles. Defaults to the server's local zone",
  }),
  automations: Schema.Boolean.pipe(optional).annotate({
    description:
      "Run prompts, shell commands or Code Mode actions on a timer, on a cron schedule, or on push events from connected MCP servers. Defaults to true; set false to disable.",
  }),
  permissions: Permission.Ruleset.pipe(optional).annotate({
    description: "Ordered tool permission rules applied to agent tool use",
  }),
  policies: ConfigPolicy.Info.pipe(Schema.Array, optional).annotate({
    description: "Ordered policies controlling access to providers, tools, and integrations",
  }),
  agents: Schema.Record(Schema.String, ConfigAgent.Info).pipe(optional).annotate({
    description: "Named built-in agent overrides and custom agent definitions",
  }),
  snapshots: Schema.Boolean.pipe(optional).annotate({
    description: "Enable snapshots used for undo and revert behavior",
  }),
  watcher: ConfigWatcher.Info.pipe(optional).annotate({
    description: "Filesystem watcher configuration",
  }),
  formatter: ConfigFormatter.Info.pipe(optional).annotate({
    description: "Enable built-in formatters or configure formatter overrides",
  }),
  lsp: ConfigLSP.Info.pipe(optional).annotate({
    description: "Enable built-in language servers or configure server overrides",
  }),
  media: ConfigMedia.Info.pipe(optional).annotate({
    description: "Media processing configuration",
  }),
  tool_output: ConfigToolOutput.Info.pipe(optional).annotate({
    description: "Tool output truncation thresholds",
  }),
  mcp: ConfigMCP.Info.pipe(optional).annotate({
    description: "MCP server configuration",
  }),
  compaction: ConfigCompaction.Info.pipe(optional).annotate({
    description: "Conversation compaction behavior",
  }),
  skills: Schema.String.pipe(Schema.Array, optional).annotate({
    description: "Additional paths or URLs to discover skills from",
  }),
  commands: Schema.Record(Schema.String, ConfigCommand.Info).pipe(optional).annotate({
    description: "Named slash command definitions",
  }),
  instructions: Schema.String.pipe(Schema.Array, optional).annotate({
    description: "Additional paths or URLs supplying ambient instructions",
  }),
  references: ConfigReference.Info.pipe(optional).annotate({
    description: "Named local directories or Git repositories available as external context",
  }),
  websearch: ConfigWebSearch.Selection.pipe(optional).annotate({
    description: "Web search provider selection",
  }),
  plugins: ConfigPlugin.Plugins.pipe(optional).annotate({
    description: "Ordered plugin enablement directives and external package declarations",
  }),
  worktree: ConfigWorktree.Info.pipe(optional).annotate({
    description: "Directory defaults for local worktree creation",
  }),
  warming: ConfigWarming.Warming.pipe(optional).annotate({
    description: "Keep recently active sessions warm with transient model requests (default: false)",
  }),
  heartbeat: ConfigHeartbeat.Info.pipe(optional).annotate({
    description:
      "Inspect local signals on an interval and speak only when something needs attention. Each target becomes an automation named heartbeat:<id>.",
  }),
  guardrail: ConfigGuardrail.Info.pipe(optional).annotate({
    description:
      "Stop tool calls that touch secret files or run destructive commands before they happen, unless an allow entry matches.",
  }),
  goal: ConfigGoal.Info.pipe(optional).annotate({
    description:
      "Verification commands a /goal loop must run, and see pass, before it reports the work complete.",
  }),
  budget: ConfigBudget.Info.pipe(optional).annotate({
    description:
      "Hard cost and token limits per session or per agent; further steps are refused before exceeding them.",
  }),
  marketplace: ConfigMarketplace.Info.pipe(optional).annotate({
    description:
      "Read Claude Code style plugin marketplaces and adapt their skills, commands, agents and MCP servers into this config.",
  }),
  panel: ConfigPanel.Info.pipe(optional).annotate({
    description:
      "A small PIN-guarded browser panel on the local network: session and automation state, alerts, prompts.",
  }),
  remote: ConfigRemote.Info.pipe(optional).annotate({
    description:
      "Telegram and Discord bots that answer a closed set of commands from an allow list of chats or channels.",
  }),
  auto_jb: ConfigAutoJb.Info.pipe(optional).annotate({
    description:
      "A Markdown file per model, attached to that model's requests as extra instructions while the switch is on.",
  }),
  providers: Schema.Record(Schema.String, ConfigProvider.Info).pipe(optional),
  experimental: ConfigExperimental.Info.pipe(optional),
}) {}

export const Patch = Schema.Struct({
  shell: Schema.NullOr(Schema.String).pipe(optional),
  agents: Schema.Struct({
    title: Schema.Struct({
      model: Schema.NullOr(ConfigModel.Short).pipe(optional),
    }).pipe(optional),
  }).pipe(optional),
  experimental: Schema.Struct(
    Record.map(ConfigFlag.registry, () => Schema.Boolean.pipe(optional)),
  )
    .pipe(optional)
    .annotate({ description: "Per-flag switches, written as experimental.<key> in the highest-priority config file" }),
  panel: Schema.Struct({
    enabled: Schema.Boolean.pipe(optional),
    host: Schema.String.pipe(optional),
    port: NonNegativeInt.pipe(optional),
    // null removes the PIN, which also turns a wildcard bind back into a refused one.
    pin: Schema.NullOr(Schema.String).pipe(optional),
    readOnly: Schema.Boolean.pipe(optional),
    directory: Schema.String.pipe(optional),
  })
    .pipe(optional)
    .annotate({ description: "Panel listener settings, written under panel.<key> in the highest-priority config file" }),
  remote: Schema.Struct({
    enabled: Schema.Boolean.pipe(optional),
    bots: ConfigRemote.Bot.pipe(Schema.Array, optional),
  })
    .pipe(optional)
    .annotate({ description: "Bot switches and bots, written under remote.<key> in the highest-priority config file" }),
  heartbeat: Schema.Struct({
    enabled: Schema.Boolean.pipe(optional),
  })
    .pipe(optional)
    .annotate({ description: "Heartbeat switch, written under heartbeat.<key> in the highest-priority config file" }),
  auto_jb: Schema.Struct({
    enabled: Schema.Boolean.pipe(optional),
    entries: ConfigAutoJb.Entry.pipe(Schema.Array, optional),
  })
    .pipe(optional)
    .annotate({
      description: "Per-model instruction files, written under auto_jb.<key> in the highest-priority config file",
    }),
}).annotate({ identifier: "Config.Patch" })
export interface Patch extends Schema.Schema.Type<typeof Patch> {}

export class Document extends Schema.Class<Document>("Config.Document")({
  type: Schema.Literal("document"),
  path: AbsolutePath.pipe(optional),
  info: Info,
}) {}

export class Directory extends Schema.Class<Directory>("Config.Directory")({
  type: Schema.Literal("directory"),
  path: AbsolutePath,
}) {}

export const Entry = Schema.Union([Document, Directory]).annotate({
  identifier: "Config.Entry",
})
export type Entry = typeof Entry.Type

const Updated = ephemeral({
  type: "config.updated",
  schema: {},
})

export const Event = { Updated, Definitions: inventory(Updated) }
