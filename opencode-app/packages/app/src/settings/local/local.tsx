import { Badge } from "@axcode/ui/badge"
import { Button } from "@axcode/ui/button"
import { writeClipboard } from "@axcode/session-ui/copy"
import { createMemo, For, Show, type Component, type JSX } from "solid-js"
import { createStore } from "solid-js/store"
import { useProviders } from "@/providers/catalog/providers"
import { useLanguage } from "@/runtime/i18n/language"
import { usePlatform } from "@/runtime/platform/platform"
import { useData } from "@/runtime/server/current"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"
import "@/settings/settings.css"

const services = [
  {
    id: "lmstudio",
    title: "settings.local.lmstudio.title",
    origin: "http://127.0.0.1:1234",
    baseURL: "http://127.0.0.1:1234/v1",
    hint: "settings.local.lmstudio.hint",
  },
  {
    id: "ollama",
    title: "settings.local.ollama.title",
    origin: "http://127.0.0.1:11434",
    baseURL: "http://127.0.0.1:11434/v1",
    hint: "settings.local.ollama.hint",
  },
] as const

/**
 * Local models served on this machine by LM Studio and Ollama. The server's local provider plugins discover
 * them on their default ports, so this page only reads the provider catalogue and points at the local servers
 * when nothing is answering.
 */
export const SettingsLocal: Component<{ headerAction?: JSX.Element }> = (props) => {
  const language = useLanguage()
  const platform = usePlatform()
  const providers = useProviders(() => undefined)
  const data = useData()
  const [state, setState] = createStore<{ refreshing: boolean; copied: string | undefined }>({
    refreshing: false,
    copied: undefined,
  })

  const sections = createMemo(() =>
    services.map((service) => {
      const provider = providers.connected().find((item) => item.id === service.id)
      const models = provider
        ? Object.values(provider.models).toSorted((a, b) => a.name.localeCompare(b.name))
        : []
      const configured = provider?.options.baseURL
      const baseURL = typeof configured === "string" && configured.length > 0 ? configured : service.baseURL

      return { service, models, baseURL, online: models.length > 0 }
    }),
  )

  const refresh = () => {
    if (state.refreshing) return
    setState("refreshing", true)
    data.location.provider.invalidate()
    data.location.model.invalidate()
    void Promise.all([data.location.provider.sync(), data.location.model.sync()])
      .catch(() => undefined)
      .finally(() => setState("refreshing", false))
  }

  const copy = (text: string) => {
    const written = platform.writeClipboardText
      ? platform.writeClipboardText(text).then(() => true)
      : writeClipboard(text)

    void written
      .then((ok) => {
        if (ok) setState("copied", text)
      })
      .catch(() => undefined)
  }

  return (
    <>
      <div class="settings-tab-header">
        <div class="settings-tab-header-row">
          <div class="flex min-w-0 flex-col gap-1">
            <h2 class="settings-tab-title">{language.t("settings.local.title")}</h2>
            <span class="text-11-regular text-v2-text-text-muted">{language.t("settings.local.description")}</span>
          </div>
          <div class="settings-tab-header-actions">
            <Button size="normal" variant="outline" disabled={state.refreshing} onClick={refresh}>
              {language.t("settings.local.refresh")}
            </Button>
            {props.headerAction}
          </div>
        </div>
      </div>

      <div class="settings-tab-body settings-tab-body--sectioned">
        <For each={sections()}>
          {(section) => (
            <div class="settings-section">
              <h3 class="settings-section-title">{language.t(section.service.title)}</h3>
              <SettingsList>
                <SettingsRow
                  title={language.t("settings.local.status.title")}
                  description={language.t(
                    section.online ? "settings.local.status.onlineDescription" : "settings.local.status.offlineDescription",
                  )}
                >
                  <Badge variant={section.online ? "accent" : "neutral"}>
                    {language.t(section.online ? "settings.local.status.online" : "settings.local.status.offline")}
                  </Badge>
                </SettingsRow>
                <SettingsRow
                  title={language.t("settings.local.baseUrl.title")}
                  description={
                    <span class="flex items-center gap-2">
                      <code class="text-12-regular text-text-weak">{section.baseURL}</code>
                    </span>
                  }
                >
                  <Button size="small" variant="ghost-muted" onClick={() => copy(section.baseURL)}>
                    {language.t(state.copied === section.baseURL ? "common.copied" : "settings.local.copy")}
                  </Button>
                </SettingsRow>
                <Show
                  when={section.online}
                  fallback={
                    <SettingsRow
                      title={language.t("settings.local.setup.title")}
                      description={language.t(section.service.hint)}
                    >
                      <Button size="small" variant="ghost-muted" onClick={() => copy(section.service.origin)}>
                        {language.t(state.copied === section.service.origin ? "common.copied" : "settings.local.copy")}
                      </Button>
                    </SettingsRow>
                  }
                >
                  <For each={section.models}>
                    {(model) => (
                      <SettingsRow
                        title={model.name}
                        description={<code class="text-12-regular text-text-weak">{model.id}</code>}
                      >
                        <div class="flex flex-wrap items-center justify-end gap-1">
                          <Show when={model.capabilities.toolcall}>
                            <Badge variant="subtle">{language.t("settings.local.model.tools")}</Badge>
                          </Show>
                          <Show when={model.capabilities.input.image}>
                            <Badge variant="subtle">{language.t("settings.local.model.vision")}</Badge>
                          </Show>
                          <Show when={model.limit.context > 0}>
                            <Badge variant="subtle">
                              {language.t("settings.local.model.context", {
                                context: model.limit.context.toLocaleString(),
                              })}
                            </Badge>
                          </Show>
                        </div>
                      </SettingsRow>
                    )}
                  </For>
                </Show>
              </SettingsList>
            </div>
          )}
        </For>
      </div>
    </>
  )
}
