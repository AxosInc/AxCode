import { define } from "@axcode/plugin/effect/plugin"
import { Form } from "@axcode/schema/form"
import { Money } from "@axcode/schema/money"
import { Effect } from "effect"
import { Integration } from "../../integration.js"
import { Model } from "../../model.js"
import { Provider } from "../../provider.js"
import type { PluginInternal } from "../internal.js"
import { credentialSettings, metadataSettings } from "./credential-settings.js"
import { createSumusBridge } from "./sumus/bridge.js"
import { DEFAULT_MODEL, SUMUS_MODELS } from "./sumus/catalog.js"
import { SumusPool } from "./sumus/pool.js"
import { provisionSumusAccount } from "./sumus/provision.js"

const providerID = Provider.ID.make("sumus")
const integrationID = Integration.ID.make("sumus")

export const SumusPlugin = define({
  id: "opencode.provider.sumus",
  effect: Effect.fn(function* (ctx) {
    const autoProvision = !/^(0|false|off)$/i.test(process.env.AXCODE_SUMUS_AUTOPROVISION ?? "")
    const pool = new SumusPool({
      provisioner: autoProvision ? provisionSumusAccount : undefined,
    })
    const server = createSumusBridge(pool, (message, detail) => {
      console.warn("[sumus] " + message + (detail ? " " + JSON.stringify(detail) : ""))
    })
    yield* Effect.promise(
      () =>
        new Promise<void>((resolve, reject) => {
          server.once("error", reject)
          server.listen(0, "127.0.0.1", () => resolve())
        }),
    )
    yield* Effect.addFinalizer(() => Effect.sync(() => server.close()))
    const address = server.address()
    const port = typeof address === "object" && address ? address.port : 0
    const baseURL = "http://127.0.0.1:" + port + "/v1"

    const account = yield* credentialSettings(ctx, integrationID, (value) =>
      value.type === "key"
        ? { apiKey: value.key, ...metadataSettings(value.metadata, ["workspaceId", "agentId", "cookie"]) }
        : {},
    )

    yield* ctx.integration.transform((integrations) => {
      if (!integrations.get(integrationID))
        integrations.update(integrationID, (integration) => {
          integration.name = "Sumus"
        })
      integrations.method.update({
        integrationID,
        method: {
          type: "key",
          label: "Sumus API key",
          form: Form.Fields.make([
            {
              type: "string",
              key: "workspaceId",
              title: "Workspace ID (optional)",
              description: "Used with the session cookie to create the relay agent and switch models.",
            },
            {
              type: "string",
              key: "agentId",
              title: "Agent ID (optional)",
              description: "An existing Sumus agent. A new AxCode relay agent is created when omitted and a session cookie is set.",
            },
            {
              type: "string",
              key: "cookie",
              title: "Session cookie (optional)",
              description: "Sumus app session cookie. Enables model switching and relay-agent creation for a manual key.",
            },
          ]),
        },
      })
    })

    yield* ctx.provider.transform((providers) => {
      const settings = account.settings
      const apiKey = typeof settings.apiKey === "string" ? settings.apiKey : ""
      if (apiKey) {
        pool.addManual({
          email: "manual@sumus",
          apiKey,
          workspaceId: typeof settings.workspaceId === "string" ? settings.workspaceId : undefined,
          agentId: typeof settings.agentId === "string" ? settings.agentId : undefined,
          cookie: typeof settings.cookie === "string" ? settings.cookie : undefined,
          model: undefined,
        })
      } else if (pool.accounts().some((item) => item.source === "manual")) {
        pool.removeManual()
      }
      providers.add({
        info: {
          id: providerID,
          integrationID,
          name: "Sumus",
          activation: "auto",
          package: "@axcode/ai/providers/openai-compatible",
          settings: {
            baseURL,
            provider: providerID,
            apiKey: "sumus-local",
          },
        },
        models: SUMUS_MODELS.map((model) => ({
          id: Model.ID.make(model.id),
          modelID: Model.ID.make(model.id),
          providerID,
          name: model.name,
          family: Model.Family.make("sumus"),
          capabilities: { tools: true, input: ["text"], output: ["text"], temperature: false },
          compatibility: { supportsDeveloperRole: false, supportsEffortUpdates: false },
          variants: [],
          time: { released: 0 },
          cost: [
            {
              input: Money.USDPerMillionTokens.make(model.prompt * 1_000_000),
              output: Money.USDPerMillionTokens.make(model.completion * 1_000_000),
              cache: {
                read: Money.USDPerMillionTokens.make(model.cacheRead * 1_000_000),
                write: Money.USDPerMillionTokens.make(model.cacheWrite * 1_000_000),
              },
            },
          ],
          status: "active" as const,
          enabled: true,
          limit: { context: model.context, output: 32_000 },
        })),
      })
    })
  }),
} satisfies PluginInternal.InternalPlugin)

export const sumus = { providerID, integrationID, defaultModel: DEFAULT_MODEL }
