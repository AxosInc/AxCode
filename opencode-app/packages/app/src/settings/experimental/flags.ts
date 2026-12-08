import type { ConfigEntry } from "@axcode/client/promise"
import { ConfigFlag } from "@axcode/schema/config/flag"
import { createEffect, onCleanup } from "solid-js"
import { createStore } from "solid-js/store"
import { useLanguage } from "@/runtime/i18n/language"
import { useServerSDK } from "@/runtime/server/client"
import { globalConfigDocuments, notifyServerSettingError } from "@/settings/general/controllers"
import { errorMessage } from "@/shell/layout/helpers"

export type FlagKey = ConfigFlag.Key

/** Every flag is on unless a config document turns it off, matching `Flag.resolve` in core. */
const defaults = (): Record<FlagKey, boolean> =>
  Object.fromEntries(ConfigFlag.keys.map((key) => [key, true])) as Record<FlagKey, boolean>

export function readFeatureFlags(entries: readonly ConfigEntry[]) {
  const values = defaults()
  for (const entry of globalConfigDocuments(entries))
    for (const key of ConfigFlag.keys) {
      const value = entry.info.experimental?.[key]
      if (value !== undefined) values[key] = value
    }
  return values
}

/**
 * Reads and writes the server feature flags. A toggle lands in `experimental.<key>` of the highest-priority global
 * config file through `PATCH /api/experimental/config`, and rolls back if the write fails.
 */
export function createFeatureFlagController() {
  const sdk = useServerSDK()
  const language = useLanguage()
  const [values, setValues] = createStore<Record<FlagKey, boolean>>(defaults())

  const load = () => {
    void sdk.api.config
      .get()
      .then((entries) => setValues(readFeatureFlags(entries)))
      .catch(() => undefined)
  }

  createEffect(() => {
    load()
    onCleanup(sdk.event.on("config.updated", load))
  })

  const set = (key: FlagKey, enabled: boolean) => {
    setValues(key, enabled)
    void sdk.api.experimental.config.update({ experimental: { [key]: enabled } }).catch((failure: unknown) => {
      setValues(key, !enabled)
      notifyServerSettingError(language, { kind: "failed", message: errorMessage(failure, "") })
    })
  }

  return { values, set }
}
