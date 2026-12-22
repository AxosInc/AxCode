import type { CommandApi } from "@axcode/client/effect/api"
import type { Command } from "@axcode/schema/command"
import type { PromptInput } from "@axcode/schema/prompt-input"
import type { Session } from "@axcode/schema/session"
import type { SessionInbox } from "@axcode/schema/session-inbox"
import type { Effect } from "effect"
import type { Transform } from "./registration.js"

export interface CommandInvocation {
  readonly sessionID: Session.ID
  readonly prompt: PromptInput.Prompt
  readonly delivery: SessionInbox.Delivery
}

export interface CommandDefinition {
  readonly name: string
  readonly description?: string
  readonly kind?: Command.Kind
  readonly source?: Command.Source
  readonly plugin?: string
  readonly argumentHint?: string
  readonly aliases?: readonly string[]
  readonly hidden?: boolean
  readonly execute: (input: CommandInvocation) => Effect.Effect<void, unknown>
}

export interface CommandEditor {
  add(definition: CommandDefinition): void
}

export interface CommandDomain extends Pick<CommandApi<unknown>, "list"> {
  readonly transform: Transform<CommandEditor>
  readonly reload: () => Effect.Effect<void>
}
