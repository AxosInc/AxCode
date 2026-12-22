import type { ServerPanelStatusOutput } from "@axcode/client/promise"
import { Button } from "@axcode/ui/button"
import { Switch } from "@axcode/ui/switch"
import { Component, Show, createEffect, createSignal, onCleanup } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import { useData } from "@/runtime/server/current"
import { useServerSDK } from "@/runtime/server/client"
import { usePlatform } from "@/runtime/platform/platform"
import { notifyServerSettingError } from "./controllers"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"

/**
 * The LAN panel's settings: whether it runs, where it listens, and its PIN.
 *
 * The panel page lives on its own port and is guarded by the PIN, so the app changes its settings over the normal
 * server API instead. A host, port or `enabled` change only applies on the next server start; the PIN applies at once.
 */
export const PanelSettingsSection: Component = () => {
  const language = useLanguage()
  const serverSdk = useServerSDK()
  const data = useData()
  const platform = usePlatform()
  const [status, setStatus] = createSignal<ServerPanelStatusOutput>()
  // Shown once, right after a rotation: the server never returns an existing PIN.
  const [pin, setPin] = createSignal<string>()

  const location = () => data.location.default()

  const load = () => {
    void serverSdk.api["server.panel"]
      .status({ location: location() })
      .then(setStatus)
      .catch(() => setStatus(undefined))
  }

  createEffect(() => {
    load()
    onCleanup(serverSdk.event.on("config.updated", load))
  })

  const update = (patch: { enabled?: boolean; readOnly?: boolean }) => {
    const current = status()

    if (!current) return

    setStatus({ ...current, ...patch })

    void serverSdk.api["server.panel"]
      .update({ location: location(), ...patch })
      .then(setStatus)
      .catch(() => {
        setStatus(current)
        notifyServerSettingError(language, { kind: "failed", message: "" })
      })
  }

  const rotate = () => {
    void serverSdk.api["server.panel"]
      .rotatePin({ location: location() })
      .then((result) => {
        setPin(result.pin)
        load()
      })
      .catch(() => notifyServerSettingError(language, { kind: "failed", message: "" }))
  }

  return (
    <div class="settings-section">
      <h3 class="settings-section-title">{language.t("settings.panel.title")}</h3>
      <SettingsList>
        <SettingsRow title={language.t("settings.panel.enabled.title")} description={language.t("settings.panel.enabled.description")}>
          <div data-action="settings-panel-enabled">
            <Switch checked={status()?.enabled ?? false} onChange={(enabled) => update({ enabled })} />
          </div>
        </SettingsRow>
        <SettingsRow
          title={language.t("settings.panel.readOnly.title")}
          description={language.t("settings.panel.readOnly.description")}
        >
          <div data-action="settings-panel-read-only">
            <Switch checked={status()?.readOnly ?? false} onChange={(readOnly) => update({ readOnly })} />
          </div>
        </SettingsRow>
        <SettingsRow title={language.t("settings.panel.address.title")} description={language.t("settings.panel.address.description")}>
          <div class="flex items-center gap-2">
            <code class="text-12-regular text-text-weak">
              <Show when={status()} fallback={"127.0.0.1:4097"}>
                {(value) => `${value().host}:${value().port}`}
              </Show>
            </code>
            <Show when={status()?.url}>
              {(url) => (
                <Button size="small" variant="ghost-muted" onClick={() => platform.openExternal(url())}>
                  {language.t("settings.panel.open")}
                </Button>
              )}
            </Show>
          </div>
        </SettingsRow>
        <SettingsRow title={language.t("settings.panel.pin.title")} description={language.t("settings.panel.pin.description")}>
          <div class="flex items-center gap-2">
            <code class="text-12-regular text-text-weak">{pin() ?? language.t(status()?.pinSet ? "settings.panel.pin.set" : "settings.panel.pin.unset")}</code>
            <Button size="small" variant="ghost-muted" data-action="settings-panel-pin-rotate" onClick={rotate}>
              {language.t("settings.panel.pin.rotate")}
            </Button>
          </div>
        </SettingsRow>
        <Show when={status()?.error}>
          {(error) => (
            <SettingsRow title={language.t("settings.panel.error.title")} description={error()}>
              <span />
            </SettingsRow>
          )}
        </Show>
      </SettingsList>
    </div>
  )
}
