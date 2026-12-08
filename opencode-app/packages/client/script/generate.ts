import { NodeFileSystem } from "@effect/platform-node"
import { compile, emitEffectImported, emitEffectShape, emitPromise, write } from "@axcode/httpapi-codegen"
import {
  ClientApi,
  clientNamespace,
  deprecatedClientPaths,
  effectOmitEndpoints,
  groupNames,
  promiseOmitEndpoints,
} from "@axcode/protocol/client"
import { Agent } from "@axcode/schema/agent"
import { Artifact } from "@axcode/schema/artifact"
import { Automation } from "@axcode/schema/automation"
import { BlobStore } from "@axcode/schema/blob-store"
import { Command } from "@axcode/schema/command"
import { Config } from "@axcode/schema/config"
import { Credential } from "@axcode/schema/credential"
import { Event } from "@axcode/schema/event"
import { EventLog } from "@axcode/schema/event-log"
import { FileDiff } from "@axcode/schema/file-diff"
import { FileSystem } from "@axcode/schema/filesystem"
import { Form } from "@axcode/schema/form"
import { Generate } from "@axcode/schema/generate"
import { Instruction } from "@axcode/schema/instruction"
import { InstructionEntry } from "@axcode/schema/instruction-entry"
import { Integration } from "@axcode/schema/integration"
import { Job } from "@axcode/schema/job"
import { Location } from "@axcode/schema/location"
import { Mcp } from "@axcode/schema/mcp"
import { Model } from "@axcode/schema/model"
import { Money } from "@axcode/schema/money"
import { Permission } from "@axcode/schema/permission"
import { PermissionSaved } from "@axcode/schema/permission-saved"
import { Plugin } from "@axcode/schema/plugin"
import { Project } from "@axcode/schema/project"
import { Worktree } from "@axcode/schema/worktree"
import { AgentAttachment, FileAttachment, Prompt, PromptMention } from "@axcode/schema/prompt"
import { PromptInput } from "@axcode/schema/prompt-input"
import { Provider } from "@axcode/schema/provider"
import { Pty } from "@axcode/schema/pty"
import { Push } from "@axcode/schema/push"
import { PtyTicket } from "@axcode/schema/pty-ticket"
import { Question } from "@axcode/schema/question"
import { Reference } from "@axcode/schema/reference"
import { AbsolutePath, RelativePath } from "@axcode/schema/schema"
import { Session } from "@axcode/schema/session"
import { SessionMessage } from "@axcode/schema/session-message"
import { SessionInbox } from "@axcode/schema/session-inbox"
import { Shell } from "@axcode/schema/shell"
import { Skill } from "@axcode/schema/skill"
import { Snapshot } from "@axcode/schema/snapshot"
import { UsageLimits } from "@axcode/schema/usage-limits"
import { Vcs } from "@axcode/schema/vcs"
import { WebSearch } from "@axcode/schema/websearch"
import { Workspace } from "@axcode/schema/workspace"
import { Effect, Schema } from "effect"
import { fileURLToPath } from "url"

const promiseContract = compile(ClientApi, {
  groupNames,
  omitEndpoints: promiseOmitEndpoints,
  namespace: clientNamespace,
  aliases: deprecatedClientPaths,
})
const effectContract = compile(ClientApi, {
  groupNames,
  omitEndpoints: effectOmitEndpoints,
  namespace: clientNamespace,
  aliases: deprecatedClientPaths,
})
const effectTypeReferences = [
  ...namespaceTypes("Agent", "@axcode/schema/agent", Agent),
  ...namespaceTypes("Artifact", "@axcode/schema/artifact", Artifact),
  ...namespaceTypes("BlobStore", "@axcode/schema/blob-store", BlobStore),
  ...namespaceTypes("Automation", "@axcode/schema/automation", Automation),
  ...namespaceTypes("Command", "@axcode/schema/command", Command),
  ...namespaceTypes("Config", "@axcode/schema/config", Config),
  ...namespaceTypes("Credential", "@axcode/schema/credential", Credential),
  ...namespaceTypes("Event", "@axcode/schema/event", Event),
  ...namespaceTypes("EventLog", "@axcode/schema/event-log", EventLog),
  ...namespaceTypes("FileDiff", "@axcode/schema/file-diff", FileDiff),
  ...namespaceTypes("FileSystem", "@axcode/schema/filesystem", FileSystem),
  ...namespaceTypes("Form", "@axcode/schema/form", Form),
  ...namespaceTypes("Generate", "@axcode/schema/generate", Generate),
  ...namespaceTypes("Instruction", "@axcode/schema/instruction", Instruction),
  ...namespaceTypes("InstructionEntry", "@axcode/schema/instruction-entry", InstructionEntry),
  ...namespaceTypes("Integration", "@axcode/schema/integration", Integration),
  ...namespaceTypes("Job", "@axcode/schema/job", Job),
  typeReference("Location.PublicRef", "@axcode/schema/location", Location.PublicRef),
  typeReference("Location.PublicInfo", "@axcode/schema/location", Location.PublicInfo),
  ...namespaceTypes("Mcp", "@axcode/schema/mcp", Mcp),
  ...namespaceTypes("Model", "@axcode/schema/model", Model),
  ...namespaceTypes("Money", "@axcode/schema/money", Money),
  ...namespaceTypes("Permission", "@axcode/schema/permission", Permission),
  ...namespaceTypes("PermissionSaved", "@axcode/schema/permission-saved", PermissionSaved),
  ...namespaceTypes("Plugin", "@axcode/schema/plugin", Plugin),
  ...namespaceTypes("Project", "@axcode/schema/project", Project),
  ...namespaceTypes("Worktree", "@axcode/schema/worktree", Worktree),
  ...namespaceTypes("PromptInput", "@axcode/schema/prompt-input", PromptInput),
  ...namespaceTypes("Provider", "@axcode/schema/provider", Provider),
  ...namespaceTypes("Pty", "@axcode/schema/pty", Pty),
  ...namespaceTypes("Push", "@axcode/schema/push", Push),
  ...namespaceTypes("PtyTicket", "@axcode/schema/pty-ticket", PtyTicket),
  ...namespaceTypes("Question", "@axcode/schema/question", Question),
  ...namespaceTypes("Reference", "@axcode/schema/reference", Reference),
  ...namespaceTypes("Session", "@axcode/schema/session", Session),
  ...namespaceTypes("SessionMessage", "@axcode/schema/session-message", SessionMessage),
  ...namespaceTypes("SessionInbox", "@axcode/schema/session-inbox", SessionInbox),
  ...namespaceTypes("Shell", "@axcode/schema/shell", Shell),
  ...namespaceTypes("Skill", "@axcode/schema/skill", Skill),
  ...namespaceTypes("Snapshot", "@axcode/schema/snapshot", Snapshot),
  ...namespaceTypes("UsageLimits", "@axcode/schema/usage-limits", UsageLimits),
  ...namespaceTypes("Vcs", "@axcode/schema/vcs", Vcs),
  ...namespaceTypes("WebSearch", "@axcode/schema/websearch", WebSearch),
  ...namespaceTypes("Workspace", "@axcode/schema/workspace", Workspace),
  typeReference("Prompt", "@axcode/schema/prompt", Prompt),
  typeReference("PromptMention", "@axcode/schema/prompt", PromptMention),
  typeReference("FileAttachment", "@axcode/schema/prompt", FileAttachment),
  typeReference("AgentAttachment", "@axcode/schema/prompt", AgentAttachment),
  typeReference("AbsolutePath", "@axcode/schema/schema", AbsolutePath),
  typeReference("RelativePath", "@axcode/schema/schema", RelativePath),
]

await Effect.runPromise(
  Effect.all(
    [
      write(
        emitPromise(promiseContract, {
          mutableOutputs: true,
        }),
        fileURLToPath(new URL("../src/promise/generated", import.meta.url)),
      ),
      write(
        emitEffectImported(effectContract, {
          module: "../../contract",
          api: "ClientApi",
          shapeModule: "../api/api.js",
        }),
        fileURLToPath(new URL("../src/effect/generated", import.meta.url)),
      ),
      write(
        emitEffectShape(effectContract, {
          typeReferences: effectTypeReferences,
          outputTypes: {
            "event.subscribe": {
              name: "OpenCodeEvent",
              import: 'import type { OpenCodeEvent } from "@axcode/protocol/groups/event"',
            },
          },
        }),
        fileURLToPath(new URL("../src/effect/api", import.meta.url)),
      ),
    ],
    { concurrency: 3, discard: true },
  ).pipe(Effect.provide(NodeFileSystem.layer)),
)

function namespaceTypes(namespace: string, module: string, values: object) {
  return Object.entries(values).flatMap(([name, schema]) =>
    Schema.isSchema(schema) ? [typeReference(`${namespace}.${name}`, module, schema)] : [],
  )
}

function typeReference(name: string, module: string, schema: Schema.Top) {
  return {
    schema,
    name,
    import: `import type { ${name.split(".")[0]} } from ${JSON.stringify(module)}`,
  }
}
