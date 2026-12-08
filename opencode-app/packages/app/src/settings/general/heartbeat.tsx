import type { ServerHeartbeatStatusOutput } from "@axcode/client/promise"
import { Switch } from "@axcode/ui/switch"
import { Component, Show, createEffect, createSignal, onCleanup } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import { useData } from "@/runtime/server/current"
import { useServerSDK } from "@/runtime/server/client"
import { notifyServerSettingError } from "./controllers"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"

/**
 * The heartbeat's settings: whether it runs, and what it is currently watching.
 *
 * Targets are config (`heartbeat.targets`), because each one is a prompt and a set of checks rather than a switch.
 * The card reads the status so the switch has something to sit next to, and writes `heartbeat.enabled` when flipped.
 */
export const HeartbeatSettingsSection: Component = () => {
  const language = useLanguage()
  const serverSdk = useServerSDK()
  const data = useData()
  const [status, setStatus] = createSignal<ServerHeartbeatStatusOutput>()

  const location = () => data.location.default()

  const load = () => {
    void serverSdk.api["server.heartbeat"]
      .status({ location: location() })
      .then(setStatus)
      .catch(() => setStatus(undefined))
  }

  createEffect(() => {
    load()
    onCleanup(serverSdk.event.on("config.updated", load))
  })

  const setEnabled = (enabled: boolean) => {
    const current = status()

    if (!current) return

    setStatus({ ...current, data: { ...current.data, enabled } })

    void serverSdk.api.experimental.config.update({ heartbeat: { enabled } }).catch(() => {
      setStatus(current)
      notifyServerSettingError(language, { kind: "failed", message: "" })
    })
  }

  return (
    <div class="settings-section">
      <h3 class="settings-section-title">{language.t("settings.heartbeat.title")}</h3>
      <SettingsList>
        <SettingsRow
          title={language.t("settings.heartbeat.enabled.title")}
          description={language.t("settings.heartbeat.enabled.description")}
        >
          <div data-action="settings-heartbeat-enabled">
            <Switch checked={status()?.data.enabled ?? false} onChange={setEnabled} />
          </div>
        </SettingsRow>
        <SettingsRow
          title={language.t("settings.heartbeat.targets.title")}
          description={language.t("settings.heartbeat.targets.description")}
        >
          <code class="text-12-regular text-text-weak">
            <Show when={status()?.data} fallback={"—"}>
              {(value) => language.plural("settings.heartbeat.targets.count", value().targets.length)}
            </Show>
          </code>
        </SettingsRow>
        <Show when={(status()?.data.unacked ?? 0) > 0}>
          <SettingsRow
            title={language.t("settings.heartbeat.unacked.title")}
            description={language.t("settings.heartbeat.unacked.description")}
          >
            <code class="text-12-regular text-text-weak">
              <Show when={status()?.data}>{(value) => String(value().unacked)}</Show>
            </code>
          </SettingsRow>
        </Show>
      </SettingsList>
    </div>
  )
}
