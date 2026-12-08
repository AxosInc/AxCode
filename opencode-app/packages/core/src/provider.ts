export * as Provider from "./provider.js"

import { Context, Effect, Layer, Option, Schema, Stream, Struct } from "effect"
import { Provider } from "@axcode/schema/provider"
import { Model } from "@axcode/schema/model"
import { makeLocationNode } from "@axcode/util/effect/app-node"
import { HttpTimeout } from "@axcode/ai/effect"
import type { ProviderPackage } from "@axcode/ai/route"
import { Npm } from "@axcode/util/npm"
import type { DeepMutable } from "./schema.js"
import { importModule, resolveModule } from "@axcode/util/runtime-import"
import { Bus } from "./bus.js"
import { Integration } from "./integration.js"
import { State } from "./state.js"
import { IntegrationConnection } from "./integration/connection.js"
import { Credential } from "@axcode/schema/credential"
import { Location } from "./location.js"
import { freeze } from "immer"
import { AISDKNative } from "./aisdk-native.js"

export { AISDK_PREFIX, aisdk, isAISDK, mergeHeaders, mergeOverlay, packageName } from "./aisdk-native.js"

export const ID = Provider.ID
export type ID = typeof ID.Type

export class LoadError extends Schema.TaggedError<LoadError>()("Provider.LoadError", {
  package: Schema.String,
  cause: Schema.Defect(),
}) {}

const packages = new Map<string, Promise<unknown>>()
const builtins = new Map<string, () => Promise<unknown>>([
  ["@axcode/ai/providers/alibaba", () => import("@axcode/ai/providers/alibaba")],
  ["@axcode/ai/providers/alibaba/chat", () => import("@axcode/ai/providers/alibaba/chat")],
  ["@axcode/ai/providers/alibaba/messages", () => import("@axcode/ai/providers/alibaba/messages")],
  ["@axcode/ai/providers/alibaba/responses", () => import("@axcode/ai/providers/alibaba/responses")],
  ["@axcode/ai/providers/alibaba/images", () => import("@axcode/ai/providers/alibaba/images")],
  ["@axcode/ai/providers/alibaba/embeddings", () => import("@axcode/ai/providers/alibaba/embeddings")],
  ["@axcode/ai/providers/amazon-bedrock", () => import("@axcode/ai/providers/amazon-bedrock")],
  ["@axcode/ai/providers/amazon-bedrock/mantle", () => import("@axcode/ai/providers/amazon-bedrock/mantle")],
  [
    "@axcode/ai/providers/amazon-bedrock/mantle/chat",
    () => import("@axcode/ai/providers/amazon-bedrock/mantle/chat"),
  ],
  [
    "@axcode/ai/providers/amazon-bedrock/mantle/messages",
    () => import("@axcode/ai/providers/amazon-bedrock/mantle/messages"),
  ],
  [
    "@axcode/ai/providers/amazon-bedrock/mantle/responses",
    () => import("@axcode/ai/providers/amazon-bedrock/mantle/responses"),
  ],
  ["@axcode/ai/providers/anthropic", () => import("@axcode/ai/providers/anthropic")],
  ["@axcode/ai/providers/anthropic-compatible", () => import("@axcode/ai/providers/anthropic-compatible")],
  ["@axcode/ai/providers/azure", () => import("@axcode/ai/providers/azure")],
  ["@axcode/ai/providers/azure/chat", () => import("@axcode/ai/providers/azure/chat")],
  ["@axcode/ai/providers/azure/responses", () => import("@axcode/ai/providers/azure/responses")],
  ["@axcode/ai/providers/azure/images", () => import("@axcode/ai/providers/azure/images")],
  ["@axcode/ai/providers/azure/embeddings", () => import("@axcode/ai/providers/azure/embeddings")],
  ["@axcode/ai/providers/azure/messages", () => import("@axcode/ai/providers/azure/messages")],
  ["@axcode/ai/providers/baseten", () => import("@axcode/ai/providers/baseten")],
  ["@axcode/ai/providers/baseten/decisions", () => import("@axcode/ai/providers/baseten/decisions")],
  ["@axcode/ai/providers/byteplus/videos", () => import("@axcode/ai/providers/byteplus/videos")],
  ["@axcode/ai/providers/cerebras", () => import("@axcode/ai/providers/cerebras")],
  ["@axcode/ai/providers/cloudflare-ai-gateway", () => import("@axcode/ai/providers/cloudflare-ai-gateway")],
  [
    "@axcode/ai/providers/cloudflare-ai-gateway/decisions",
    () => import("@axcode/ai/providers/cloudflare-ai-gateway/decisions"),
  ],
  ["@axcode/ai/providers/cloudflare-workers-ai", () => import("@axcode/ai/providers/cloudflare-workers-ai")],
  [
    "@axcode/ai/providers/cloudflare-workers-ai/decisions",
    () => import("@axcode/ai/providers/cloudflare-workers-ai/decisions"),
  ],
  [
    "@axcode/ai/providers/cloudflare-workers-ai/images",
    () => import("@axcode/ai/providers/cloudflare-workers-ai/images"),
  ],
  ["@axcode/ai/providers/cohere", () => import("@axcode/ai/providers/cohere")],
  ["@axcode/ai/providers/cohere/chat", () => import("@axcode/ai/providers/cohere/chat")],
  ["@axcode/ai/providers/cohere/embeddings", () => import("@axcode/ai/providers/cohere/embeddings")],
  ["@axcode/ai/providers/deepinfra", () => import("@axcode/ai/providers/deepinfra")],
  ["@axcode/ai/providers/deepinfra/embeddings", () => import("@axcode/ai/providers/deepinfra/embeddings")],
  ["@axcode/ai/providers/deepseek", () => import("@axcode/ai/providers/deepseek")],
  ["@axcode/ai/providers/digitalocean", () => import("@axcode/ai/providers/digitalocean")],
  ["@axcode/ai/providers/digitalocean/decisions", () => import("@axcode/ai/providers/digitalocean/decisions")],
  ["@axcode/ai/providers/digitalocean/embeddings", () => import("@axcode/ai/providers/digitalocean/embeddings")],
  ["@axcode/ai/providers/digitalocean/images", () => import("@axcode/ai/providers/digitalocean/images")],
  ["@axcode/ai/providers/digitalocean/responses", () => import("@axcode/ai/providers/digitalocean/responses")],
  ["@axcode/ai/providers/fireworks", () => import("@axcode/ai/providers/fireworks")],
  ["@axcode/ai/providers/fireworks/embeddings", () => import("@axcode/ai/providers/fireworks/embeddings")],
  ["@axcode/ai/providers/google", () => import("@axcode/ai/providers/google")],
  ["@axcode/ai/providers/google/decisions", () => import("@axcode/ai/providers/google/decisions")],
  ["@axcode/ai/providers/google/interactions", () => import("@axcode/ai/providers/google/interactions")],
  ["@axcode/ai/providers/google/embeddings", () => import("@axcode/ai/providers/google/embeddings")],
  ["@axcode/ai/providers/google/images", () => import("@axcode/ai/providers/google/images")],
  ["@axcode/ai/providers/google/videos", () => import("@axcode/ai/providers/google/videos")],
  ["@axcode/ai/providers/google-vertex", () => import("@axcode/ai/providers/google-vertex")],
  ["@axcode/ai/providers/google-vertex/chat", () => import("@axcode/ai/providers/google-vertex/chat")],
  ["@axcode/ai/providers/google-vertex/gemini", () => import("@axcode/ai/providers/google-vertex/gemini")],
  [
    "@axcode/ai/providers/google-vertex/interactions",
    () => import("@axcode/ai/providers/google-vertex/interactions"),
  ],
  ["@axcode/ai/providers/google-vertex/messages", () => import("@axcode/ai/providers/google-vertex/messages")],
  ["@axcode/ai/providers/google-vertex/mistral", () => import("@axcode/ai/providers/google-vertex/mistral")],
  ["@axcode/ai/providers/google-vertex/responses", () => import("@axcode/ai/providers/google-vertex/responses")],
  ["@axcode/ai/providers/google-vertex/embeddings", () => import("@axcode/ai/providers/google-vertex/embeddings")],
  ["@axcode/ai/providers/google-vertex/images", () => import("@axcode/ai/providers/google-vertex/images")],
  ["@axcode/ai/providers/google-vertex-messages", () => import("@axcode/ai/providers/google-vertex-messages")],
  ["@axcode/ai/providers/groq", () => import("@axcode/ai/providers/groq")],
  ["@axcode/ai/providers/meta", () => import("@axcode/ai/providers/meta")],
  ["@axcode/ai/providers/meta/chat", () => import("@axcode/ai/providers/meta/chat")],
  ["@axcode/ai/providers/meta/images", () => import("@axcode/ai/providers/meta/images")],
  ["@axcode/ai/providers/meta/messages", () => import("@axcode/ai/providers/meta/messages")],
  ["@axcode/ai/providers/meta/responses", () => import("@axcode/ai/providers/meta/responses")],
  ["@axcode/ai/providers/minimax", () => import("@axcode/ai/providers/minimax")],
  ["@axcode/ai/providers/minimax/chat", () => import("@axcode/ai/providers/minimax/chat")],
  ["@axcode/ai/providers/minimax/images", () => import("@axcode/ai/providers/minimax/images")],
  ["@axcode/ai/providers/minimax/messages", () => import("@axcode/ai/providers/minimax/messages")],
  ["@axcode/ai/providers/minimax/responses", () => import("@axcode/ai/providers/minimax/responses")],
  ["@axcode/ai/providers/minimax/videos", () => import("@axcode/ai/providers/minimax/videos")],
  ["@axcode/ai/providers/mistral", () => import("@axcode/ai/providers/mistral")],
  ["@axcode/ai/providers/moonshot", () => import("@axcode/ai/providers/moonshot")],
  ["@axcode/ai/providers/moonshot/chat", () => import("@axcode/ai/providers/moonshot/chat")],
  ["@axcode/ai/providers/moonshot/messages", () => import("@axcode/ai/providers/moonshot/messages")],
  ["@axcode/ai/providers/moonshot/responses", () => import("@axcode/ai/providers/moonshot/responses")],
  ["@axcode/ai/providers/openai", () => import("@axcode/ai/providers/openai")],
  ["@axcode/ai/providers/openai/chat", () => import("@axcode/ai/providers/openai/chat")],
  ["@axcode/ai/providers/openai/responses", () => import("@axcode/ai/providers/openai/responses")],
  ["@axcode/ai/providers/openai/images", () => import("@axcode/ai/providers/openai/images")],
  ["@axcode/ai/providers/openai/embeddings", () => import("@axcode/ai/providers/openai/embeddings")],
  ["@axcode/ai/providers/openai-compatible", () => import("@axcode/ai/providers/openai-compatible")],
  [
    "@axcode/ai/providers/openai-compatible/responses",
    () => import("@axcode/ai/providers/openai-compatible/responses"),
  ],
  ["@axcode/ai/providers/openai-compatible/images", () => import("@axcode/ai/providers/openai-compatible/images")],
  [
    "@axcode/ai/providers/openai-compatible/decisions",
    () => import("@axcode/ai/providers/openai-compatible/decisions"),
  ],
  [
    "@axcode/ai/providers/openai-compatible/embeddings",
    () => import("@axcode/ai/providers/openai-compatible/embeddings"),
  ],
  [
    "@axcode/ai/providers/openai-compatible-responses",
    () => import("@axcode/ai/providers/openai-compatible-responses"),
  ],
  ["@axcode/ai/providers/opencode/decisions", () => import("@axcode/ai/providers/opencode/decisions")],
  ["@axcode/ai/providers/openrouter", () => import("@axcode/ai/providers/openrouter")],
  ["@axcode/ai/providers/openrouter/decisions", () => import("@axcode/ai/providers/openrouter/decisions")],
  ["@axcode/ai/providers/openrouter/embeddings", () => import("@axcode/ai/providers/openrouter/embeddings")],
  ["@axcode/ai/providers/openrouter/images", () => import("@axcode/ai/providers/openrouter/images")],
  ["@axcode/ai/providers/openrouter/videos", () => import("@axcode/ai/providers/openrouter/videos")],
  ["@axcode/ai/providers/openrouter/responses", () => import("@axcode/ai/providers/openrouter/responses")],
  ["@axcode/ai/providers/togetherai", () => import("@axcode/ai/providers/togetherai")],
  ["@axcode/ai/providers/typesafe-ai/decisions", () => import("@axcode/ai/providers/typesafe-ai/decisions")],
  ["@axcode/ai/providers/venice", () => import("@axcode/ai/providers/venice")],
  ["@axcode/ai/providers/venice/responses", () => import("@axcode/ai/providers/venice/responses")],
  ["@axcode/ai/providers/volcengine/videos", () => import("@axcode/ai/providers/volcengine/videos")],
  ["@axcode/ai/providers/vercel-ai-gateway", () => import("@axcode/ai/providers/vercel-ai-gateway")],
  ["@axcode/ai/providers/vercel-ai-gateway/chat", () => import("@axcode/ai/providers/vercel-ai-gateway/chat")],
  [
    "@axcode/ai/providers/vercel-ai-gateway/messages",
    () => import("@axcode/ai/providers/vercel-ai-gateway/messages"),
  ],
  [
    "@axcode/ai/providers/vercel-ai-gateway/responses",
    () => import("@axcode/ai/providers/vercel-ai-gateway/responses"),
  ],
  [
    "@axcode/ai/providers/vercel-ai-gateway/decisions",
    () => import("@axcode/ai/providers/vercel-ai-gateway/decisions"),
  ],
  ["@axcode/ai/providers/vercel-ai-gateway/images", () => import("@axcode/ai/providers/vercel-ai-gateway/images")],
  [
    "@axcode/ai/providers/vercel-ai-gateway/embeddings",
    () => import("@axcode/ai/providers/vercel-ai-gateway/embeddings"),
  ],
  ["@axcode/ai/providers/xai", () => import("@axcode/ai/providers/xai")],
  ["@axcode/ai/providers/xai/images", () => import("@axcode/ai/providers/xai/images")],
  ["@axcode/ai/providers/xai/videos", () => import("@axcode/ai/providers/xai/videos")],
  ["@axcode/ai/providers/zai", () => import("@axcode/ai/providers/zai")],
  ["@axcode/ai/providers/zai/chat", () => import("@axcode/ai/providers/zai/chat")],
  ["@axcode/ai/providers/zai/images", () => import("@axcode/ai/providers/zai/images")],
  ["@axcode/ai/providers/zai-coding-plan", () => import("@axcode/ai/providers/zai-coding-plan")],
  ["@axcode/ai/providers/zai-coding-plan/chat", () => import("@axcode/ai/providers/zai-coding-plan/chat")],
  ["@axcode/ai/providers/zai-coding-plan/messages", () => import("@axcode/ai/providers/zai-coding-plan/messages")],
  [
    "@axcode/ai/providers/zai-coding-plan/responses",
    () => import("@axcode/ai/providers/zai-coding-plan/responses"),
  ],
])

/** Native `@axcode/ai/providers/*` entrypoints bundled with Core and loadable by name from config. */
export const builtinPackages: ReadonlySet<string> = new Set(builtins.keys())

export const loadPackage = Effect.fn("Provider.loadPackage")(function* (input: string, npm?: Npm.Interface) {
  const specifier = AISDKNative.packageName(input)
  const builtin = builtins.get(specifier)
  if (builtin) return yield* importPackage(specifier, specifier, builtin)
  const resolved = yield* Effect.sync(() => {
    if (specifier.startsWith("file://") || specifier.startsWith("@axcode/ai/")) return specifier
    try {
      return import.meta.resolve(specifier)
    } catch {
      return undefined
    }
  })
  if (resolved) return yield* importPackage(specifier, resolved)
  if (!npm) {
    return yield* new LoadError({
      package: specifier,
      cause: new Error(`Provider package ${specifier} is not installed`),
    })
  }
  const parts = specifier.split("/")
  const root = specifier.startsWith("@") ? parts.slice(0, 2).join("/") : (parts[0] ?? specifier)
  const installed = yield* npm.add(root).pipe(Effect.mapError((cause) => new LoadError({ package: specifier, cause })))
  const entrypoint = yield* Effect.try({
    try: () => resolveModule(specifier, installed.directory),
    catch: (cause) => new LoadError({ package: specifier, cause }),
  })
  return yield* importPackage(specifier, entrypoint)
})

const settingsKeys = Struct.keys(Provider.Settings.schema.fields)
const providerOnlyKeys = settingsKeys.filter((key) => !(key in Model.Settings.schema.fields))

/** The provider options: every settings key OpenCode doesn't read itself. */
export function nativeSettings(settings: Settings) {
  return Struct.omit(settings, settingsKeys)
}

/** Settings a model inherits from its provider. */
export function modelSettings(settings: Settings | undefined) {
  return settings && Struct.omit(settings, providerOnlyKeys)
}

const decodeTimeout = Schema.decodeUnknownOption(HttpTimeout)

/** Applied to `headerTimeout` when provider settings leave it unset or invalid. */
export const DEFAULT_TIMEOUT_MS = 300_000

/**
 * Replaces `DEFAULT_TIMEOUT_MS` for model families that can send no response headers for minutes: Gemini while it
 * thinks before a large tool call, and DeepSeek while a request waits in its queue.
 */
export const LONG_HEADER_TIMEOUT_MS = 600_000
const longHeaderFamilies = ["gemini", "deepseek"]

/**
 * Applied to `chunkTimeout` when provider settings leave it unset or invalid. Some providers, such as DeepSeek, have
 * specifically asked clients to allow at least 15 minutes, because their models can stream nothing for minutes while
 * they reason.
 */
export const DEFAULT_CHUNK_TIMEOUT_MS = 900_000

/** One timeout setting without a default; invalid values are dropped. */
export function timeout(value: unknown) {
  return Option.getOrUndefined(decodeTimeout(value))
}

/**
 * Request timeouts from provider settings, resolved for every route. `timeout` has no default. The model's catalog
 * `family` (`gemini-pro`, `deepseek-flash`, ...) picks the `headerTimeout` default.
 */
export function timeouts(settings: Readonly<Record<string, unknown>>, family?: string) {
  return {
    timeout: timeout(settings.timeout),
    headerTimeout:
      timeout(settings.headerTimeout) ??
      (longHeaderFamilies.some((prefix) => family?.startsWith(prefix)) ? LONG_HEADER_TIMEOUT_MS : DEFAULT_TIMEOUT_MS),
    chunkTimeout: timeout(settings.chunkTimeout) ?? DEFAULT_CHUNK_TIMEOUT_MS,
  }
}

const decodeEncoding = Schema.decodeUnknownOption(Provider.Encoding)

/** Request body encoding from provider or model settings; invalid values are dropped. */
export function encoding(settings: Readonly<Record<string, unknown>>) {
  return Option.getOrUndefined(decodeEncoding(settings.encoding))
}

const decodeTls = Schema.decodeUnknownOption(Provider.Tls)

/** Client certificate from provider settings. An empty `cert` or `key`, such as a missing `{file:}`, leaves it unset. */
export function tls(settings: Readonly<Record<string, unknown>>) {
  const value = Option.getOrUndefined(decodeTls(settings.tls))
  return value?.cert && value.key ? value : undefined
}

export const Request = Provider.Request
export type Request = Provider.Request

export const Compaction = Provider.Compaction
export type Compaction = Provider.Compaction

export const Cache = Provider.Cache
export type Cache = Provider.Cache

export const Transport = Provider.Transport
export type Transport = Provider.Transport

export const Settings = Provider.Settings
export type Settings = Provider.Settings

export const Info = Provider.Info
export type Info = Provider.Info

export type MutableInfo = DeepMutable<Info>

export { Event } from "@axcode/schema/provider"

/** Provider metadata owns its drafts; model definitions remain immutable inputs. */
export type Definition = {
  readonly provider: Info
  readonly models: ReadonlyMap<Model.ID, Model.Info>
  readonly sourceConnection?: IntegrationConnection.Info
}

export interface Editor {
  readonly list: () => readonly Definition[]
  readonly get: (providerID: ID) => Definition | undefined
  readonly add: (definition: {
    readonly info: Info
    readonly models: readonly Model.Info[]
    readonly sourceConnection?: IntegrationConnection.Info
  }) => void
  readonly update: (providerID: ID, update: (provider: MutableInfo) => void) => void
  readonly remove: (providerID: ID) => void
  readonly models: {
    readonly set: (providerID: ID, models: readonly Model.Info[]) => void
    readonly update: (providerID: ID, modelID: Model.ID, update: (model: DeepMutable<Model.Info>) => void) => void
    readonly remove: (providerID: ID, modelID: Model.ID) => void
  }
}

export interface Snapshot {
  readonly records: ReadonlyMap<ID, Definition>
  readonly available: readonly Definition[]
  readonly providers: readonly Info[]
}

export interface Interface extends State.Transformable<Editor> {
  readonly get: (providerID: ID) => Effect.Effect<Info | undefined>
  readonly all: () => Effect.Effect<readonly Info[]>
  readonly available: () => Effect.Effect<readonly Info[]>
  /** Internal definition/access snapshot; raw model inventories never cross the HTTP API. */
  readonly snapshot: () => Effect.Effect<Snapshot>
}

export class Service extends Context.Service<Service, Interface>()("@opencode/Provider") {}

// Every location references the same index for a shared immutable definition array.
const definitions = new WeakMap<readonly Model.Info[], Map<ID, ReadonlyMap<Model.ID, Model.Info>>>()
function index(providerID: ID, models: readonly Model.Info[]) {
  const indexes = definitions.get(models) ?? new Map<ID, ReadonlyMap<Model.ID, Model.Info>>()
  const cached = indexes.get(providerID)
  if (cached) return cached
  // Model shares these definitions without copying, so a foreign definition takes this provider's identity here.
  const result = freeze(
    new Map(models.map((model) => [model.id, model.providerID === providerID ? model : { ...model, providerID }])),
    true,
  )
  indexes.set(providerID, result)
  definitions.set(models, indexes)
  return result
}

const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const bus = yield* Bus.Service
    const integrations = yield* Integration.Service
    const location = yield* Location.Service
    const state = State.create<
      Map<
        ID,
        {
          provider: MutableInfo
          models: ReadonlyMap<Model.ID, Model.Info>
          sourceConnection?: IntegrationConnection.Info
        }
      >,
      Editor
    >({
      name: "provider",
      initial: () => new Map(),
      editor: (records) => {
        const maps = new WeakSet<ReadonlyMap<Model.ID, Model.Info>>()
        const models = new WeakSet<Model.Info>()
        const entry = (id: ID) => {
          const current = records.get(id)
          if (current) return current
          const added = { provider: Info.empty(id) as MutableInfo, models: new Map<Model.ID, Model.Info>() }
          records.set(id, added)
          maps.add(added.models)
          return added
        }
        const writable = (id: ID) => {
          const record = entry(id)
          if (maps.has(record.models)) return record.models as Map<Model.ID, Model.Info>
          const owned = new Map(record.models)
          record.models = owned
          maps.add(owned)
          return owned
        }
        return {
          list: () => Array.from(records.values()),
          get: (id) => records.get(id),
          add: (definition) => {
            records.set(definition.info.id, {
              provider: structuredClone(definition.info) as MutableInfo,
              models: index(definition.info.id, definition.models),
              sourceConnection: definition.sourceConnection,
            })
          },
          update: (id, update) => {
            const record = entry(id)
            update(record.provider)
            record.provider.id = id
            AISDKNative.rewrite(record.provider, {
              builtins: builtinPackages,
              specifier: record.provider.package,
              providerID: id,
              canonical: record.provider.canonical,
            })
          },
          remove: (id) => {
            records.delete(id)
          },
          models: {
            set: (id, values) => {
              entry(id).models = index(id, values)
            },
            update: (providerID, modelID, update) => {
              const record = entry(providerID)
              const target = writable(providerID)
              const current = target.get(modelID)
              const model = // An earlier add/set can publish and freeze an owned model within this fold.
                (
                  current && models.has(current) && !Object.isFrozen(current)
                    ? current
                    : current
                      ? structuredClone(current)
                      : Model.Info.default(providerID, modelID)
                ) as DeepMutable<Model.Info>
              update(model)
              model.id = modelID
              model.providerID = providerID
              AISDKNative.rewrite(model, {
                builtins: builtinPackages,
                specifier: model.package ?? record.provider.package,
                providerID,
                canonical: model.canonical ?? record.provider.canonical,
                modelID: model.modelID ?? modelID,
              })
              models.add(model)
              target.set(modelID, model)
            },
            remove: (providerID, modelID) => {
              if (!records.has(providerID)) return
              writable(providerID).delete(modelID)
            },
          },
        }
      },
      notify: () => notify,
    })
    // Registrations may outlive a borrowed service layer; their later disposal must
    // not query dependencies that have already closed.
    yield* Effect.addFinalizer(() => State.shutdown(state.reload()))
    let cached: { records: Snapshot["records"]; value: Snapshot } | undefined
    const snapshot = Effect.fn("Provider.snapshot")(function* () {
      while (true) {
        const revision = integrations.revision()
        const records = state.get()
        // Connection presence decides availability; resolving OAuth tokens belongs to execution.
        const connections = yield* integrations.list()
        // Either fold can disable a plugin that also contributed to the other domain.
        if (revision !== integrations.revision() || records !== state.get()) continue
        const byID = new Map(connections.map((integration) => [integration.id, integration]))
        const available = Array.from(records.values()).filter((record) => {
          if (record.provider.activation === "disabled") return false
          const integration = byID.get(record.provider.integrationID ?? Integration.ID.make(record.provider.id))
          // Never combine the previous account's discovered endpoints/models with a new connection.
          if (
            record.sourceConnection &&
            IntegrationConnection.key(record.sourceConnection) !==
              IntegrationConnection.key(integration?.connections[0])
          )
            return false
          if (record.provider.activation === "enabled") return true
          if (integration?.connections.length) return true
          return record.provider.integrationID === undefined && !integration
        })
        // A credential change that leaves the same definitions available is not a catalog change.
        if (
          cached?.records === records &&
          cached.value.available.length === available.length &&
          cached.value.available.every((record, index) => record === available[index])
        )
          return cached.value
        const value = freeze({ records, available, providers: available.map((record) => record.provider) }, true)
        cached = { records, value }
        return value
      }
    })
    let published: Snapshot | undefined
    const notify: Effect.Effect<void> = Effect.gen(function* () {
      const value = yield* snapshot()
      if (value === published) return
      published = value
      yield* bus.publish(
        Provider.Event.Updated,
        {},
        {
          location: { directory: location.directory, workspaceID: location.workspaceID },
        },
      )
    })
    yield* bus.subscribe([Integration.Event.Updated, Credential.Event.Switched]).pipe(
      Stream.runForEach(() => notify),
      Effect.forkScoped({ startImmediately: true }),
    )
    return Service.of({
      transform: state.transform,
      reload: state.reload,
      get: Effect.fn("Provider.get")((id) => Effect.sync(() => freeze(state.get().get(id)?.provider, true))),
      all: Effect.fn("Provider.all")(() =>
        Effect.sync(() => Array.from(state.get().values(), (record) => freeze(record.provider, true))),
      ),
      available: Effect.fn("Provider.available")(() => snapshot().pipe(Effect.map((value) => value.providers))),
      snapshot,
    })
  }),
)

export const node = makeLocationNode({ service: Service, layer, deps: [Bus.node, Integration.node, Location.node] })

const importPackage = Effect.fn("Provider.importPackage")(function* (
  specifier: string,
  entrypoint: string,
  load = () => importModule(entrypoint),
) {
  const module = yield* Effect.tryPromise({
    try: () => {
      const existing = packages.get(entrypoint)
      if (existing) return existing
      const loaded = load()
      packages.set(entrypoint, loaded)
      return loaded
    },
    catch: (cause) => new LoadError({ package: specifier, cause }),
  })
  if (typeof module !== "object" || module === null || typeof (module as { model?: unknown }).model !== "function") {
    return yield* new LoadError({
      package: specifier,
      cause: new Error(`Provider package ${specifier} does not export model(modelID, settings)`),
    })
  }
  return module as ProviderPackage.Definition
})
