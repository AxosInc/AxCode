import { Component, type JSX } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import { HeartbeatSettingsSection } from "@/settings/general/heartbeat"
import { PanelSettingsSection } from "@/settings/general/panel"
import { RemoteSettingsSection } from "@/settings/general/remote"
import "@/settings/settings.css"

/**
 * Settings › Automation: the three server-wide surfaces that run without a window open — the heartbeat that wakes
 * sessions on a schedule, the chat bots that answer prompts from Telegram and Discord, and the LAN panel. They live on
 * a server tab because each one is configured on this server, not on this computer.
 */
export const SettingsAutomation: Component<{ headerAction?: JSX.Element }> = (props) => {
  const language = useLanguage()

  return (
    <>
      <div class="settings-tab-header">
        <div class="settings-tab-header-row">
          <div class="flex min-w-0 flex-col gap-1">
            <h2 class="settings-tab-title">{language.t("settings.tab.automation")}</h2>
            <span class="text-11-regular text-v2-text-text-muted">{language.t("settings.automation.description")}</span>
          </div>
          <div class="settings-tab-header-actions">{props.headerAction}</div>
        </div>
      </div>

      <div class="settings-tab-body">
        <HeartbeatSettingsSection />
        <RemoteSettingsSection />
        <PanelSettingsSection />
      </div>
    </>
  )
}
