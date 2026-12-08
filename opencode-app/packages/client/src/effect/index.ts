// TODO: Keep additional network capabilities inside Schema and Protocol as the client grows; /effect must never import
// Core or Server. Preserve these datatype exports so internal model reorganizations do not require caller migrations.
import type { Effect } from "effect"
import type { OpenCode } from "./client.js"

export * from "./generated/index"
export { OpenCode } from "./client.js"
export type {
  AgentApi,
  AppApi,
  CommandApi,
  ConfigApi,
  EventApi,
  IntegrationApi,
  ModelApi,
  PluginApi,
  ProviderApi,
  ReferenceApi,
  RpcApi,
  RpcClient,
  WebSearchApi,
  SessionApi,
  SkillApi,
} from "./api.js"
export { Agent } from "@axcode/schema/agent"
export { Command } from "@axcode/schema/command"
export { Config } from "@axcode/schema/config"
export { Credential } from "@axcode/schema/credential"
export { Event } from "@axcode/schema/event"
export { EventLog } from "@axcode/schema/event-log"
export { FileSystem } from "@axcode/schema/filesystem"
export { Form } from "@axcode/schema/form"
export { Integration } from "@axcode/schema/integration"
export { Location } from "@axcode/schema/location"
export { Model } from "@axcode/schema/model"
export { Permission } from "@axcode/schema/permission"
export { PermissionSaved } from "@axcode/schema/permission-saved"
export { Project } from "@axcode/schema/project"
export { Worktree } from "@axcode/schema/worktree"
export { Vcs } from "@axcode/schema/vcs"
export { Provider } from "@axcode/schema/provider"
export { Pty } from "@axcode/schema/pty"
export { Question } from "@axcode/schema/question"
export { Reference } from "@axcode/schema/reference"
export { WebSearch } from "@axcode/schema/websearch"
export { AbsolutePath, RelativePath } from "@axcode/schema/schema"
export { Session } from "@axcode/schema/session"
export { SessionInbox } from "@axcode/schema/session-inbox"
export { SessionMessage } from "@axcode/schema/session-message"
export { Skill } from "@axcode/schema/skill"
export { Prompt } from "@axcode/schema/prompt"
export { PromptInput } from "@axcode/schema/prompt-input"
export type { OpenCodeEvent } from "@axcode/protocol/groups/event"
export type OpenCodeClient = Effect.Success<ReturnType<typeof OpenCode.make>>
