import { define } from "@axcode/plugin/effect/plugin"
import { Form } from "@axcode/schema/form"
import { Money } from "@axcode/schema/money"
import { Effect } from "effect"
import { Integration } from "../../integration.js"
import { Model } from "../../model.js"
import { Provider } from "../../provider.js"
import type { PluginInternal } from "../internal.js"
import { credentialSettings, metadataSettings } from "./credential-settings.js"
import { createViktorBridge } from "./viktor/bridge.js"
import { DEFAULT_MODEL, VIKTOR_MODELS } from "./viktor/catalog.js"
import { ViktorPool } from "./viktor/pool.js"
import { provisionViktorAccount } from "./viktor/provision.js"

const providerID = Provider.ID.make("viktor")
const integrationID = Integration.ID.make("viktor")

export const ViktorPlugin = define({
  id: "opencode.provider.viktor",
  effect: Effect.fn(function* (ctx) {
    const autoProvision = !/^(0|false|off)$/i.test(process.env.AXCODE_VIKTOR_AUTOPROVISION ?? "")
    const pool = new ViktorPool({
      provisioner: autoProvision ? provisionViktorAccount : undefined,
    })
    const server = createViktorBridge(pool, (message, detail) => {
      console.warn("[viktor] " + message + (detail ? " " + JSON.stringify(detail) : ""))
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
        ? { apiKey: value.key, ...metadataSettings(value.metadata, ["email", "userId", "token"]) }
        : {},
    )

    yield* ctx.integration.transform((integrations) => {
      if (!integrations.get(integrationID))
        integrations.update(integrationID, (integration) => {
          integration.name = "Viktor"
        })
      integrations.method.update({
        integrationID,
        method: {
          type: "key",
          label: "Viktor session token",
          form: Form.Fields.make([
            {
              type: "string",
              key: "email",
              title: "Account email (optional)",
              description: "Email used for the Viktor workspace. Shown in the pool.",
            },
            {
              type: "string",
              key: "userId",
              title: "User ID (optional)",
              description: "Resolved from the session token when omitted.",
            },
          ]),
        },
      })
    })

    yield* ctx.provider.transform((providers) => {
      const settings = account.settings
      const apiKey = typeof settings.apiKey === "string" ? settings.apiKey : ""
      if (apiKey) {
        const email = typeof settings.email === "string" && settings.email ? settings.email : "manual@viktor"
        const userId = typeof settings.userId === "string" ? settings.userId : ""
        pool.addManual({ email, token: apiKey, userId })
      } else if (pool.accounts().some((item) => item.source === "manual")) {
        pool.removeManual()
      }
      providers.add({
        info: {
          id: providerID,
          integrationID,
          name: "Viktor",
          activation: "auto",
          package: "@axcode/ai/providers/openai-compatible",
          settings: {
            baseURL,
            provider: providerID,
            apiKey: "viktor-local",
          },
        },
        models: VIKTOR_MODELS.map((model) => ({
          id: Model.ID.make(model.id),
          modelID: Model.ID.make(model.id),
          providerID,
          name: model.name,
          family: Model.Family.make("viktor"),
          capabilities: { tools: true, input: ["text"], output: ["text"], temperature: false },
          compatibility: { supportsDeveloperRole: false, supportsEffortUpdates: false },
          variants: [],
          time: { released: 0 },
          cost: [
            {
              input: Money.USDPerMillionTokens.make(model.prompt * 1_000_000),
              output: Money.USDPerMillionTokens.make(model.completion * 1_000_000),
              cache: {
                read: Money.USDPerMillionTokens.make(0),
                write: Money.USDPerMillionTokens.make(0),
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

export const viktor = { providerID, integrationID, defaultModel: DEFAULT_MODEL }
