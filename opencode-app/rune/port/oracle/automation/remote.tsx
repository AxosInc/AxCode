import type { RemoteBotStatus, ServerRemoteStatusOutput } from "@axcode/client/promise"
import { Button } from "@axcode/ui/button"
import { Switch } from "@axcode/ui/switch"
import { TextInput } from "@axcode/ui/text-input"
import { Component, For, Show, createEffect, createSignal, onCleanup } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import { useData } from "@/runtime/server/current"
import { useServerSDK } from "@/runtime/server/client"
import { showToast } from "@/shell/notifications/toast"
import { errorMessage } from "@/shell/layout/helpers"
import { notifyServerSettingError } from "./controllers"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"

const PLATFORMS = ["telegram", "discord"] as const

type Platform = (typeof PLATFORMS)[number]

/**
 * The chat bots' settings: whether they run, and one row per platform that writes its token and allow list.
 *
 * The token is typed here and written straight into this machine's config, so nothing has to be edited by hand. The
 * server keeps it: `POST /api/remote/bot` takes it, never returns it, and applies the new bot to the running poll
 * loops, so no restart is needed.
 */
export const RemoteSettingsSection: Component = () => {
  const language = useLanguage()
  const serverSdk = useServerSDK()
  const data = useData()
  const [status, setStatus] = createSignal<ServerRemoteStatusOutput>()
  const [reload, setReload] = createSignal(0)

  const location = () => data.location.default()

  createEffect(() => {
    // `reload` is read so Refresh can run this again without a config change.
    void reload()
    void serverSdk.api["server.remote"]
      .status({ location: location() })
      .then(setStatus)
      .catch(() => setStatus(undefined))
  })

  createEffect(() => {
    const refresh = () => setReload((value) => value + 1)
    onCleanup(serverSdk.event.on("config.updated", refresh))
  })

  const setEnabled = (enabled: boolean) => {
    const current = status()

    if (!current) return

    setStatus({ ...current, enabled })

    void serverSdk.api.experimental.config.update({ remote: { enabled } }).catch((cause) => {
      setStatus(current)
      // A rejected write is a cause from outside this module, so it is decoded where it lands.
      notifyServerSettingError(language, { kind: "failed", message: errorMessage(cause, "") })
    })
  }

  const bot = (type: Platform) => status()?.bots.find((item) => item.type === type)

  const save = (type: Platform, input: { token?: string; allow: string[] }) => {
    void serverSdk.api["server.remote"]
      .setBot({ location: location(), type, ...input })
      .then((result) => {
        setStatus(result)
        showToast({
          title: language.t("settings.remote.saved"),
          description: type === "telegram" ? "Telegram" : "Discord",
        })
      })
      .catch((cause) => notifyServerSettingError(language, { kind: "failed", message: errorMessage(cause, "") }))
  }

  const remove = (type: Platform) => {
    void serverSdk.api["server.remote"]
      .setBot({ location: location(), type, remove: true })
      .then(setStatus)
      .catch((cause) => notifyServerSettingError(language, { kind: "failed", message: errorMessage(cause, "") }))
  }

  return (
    <div class="settings-section">
      <h3 class="settings-section-title">{language.t("settings.remote.title")}</h3>
      <SettingsList>
        <SettingsRow
          title={language.t("settings.remote.enabled.title")}
          description={language.t("settings.remote.enabled.description")}
        >
          <div class="flex items-center gap-2">
            <Button size="small" variant="ghost-muted" onClick={() => setReload((value) => value + 1)}>
              {language.t("settings.remote.refresh")}
            </Button>
            <div data-action="settings-remote-enabled">
              <Switch checked={status()?.enabled ?? false} onChange={setEnabled} />
            </div>
          </div>
        </SettingsRow>
        <For each={PLATFORMS}>
          {(type) => (
            <BotRow type={type} bot={bot(type)} onSave={(input) => save(type, input)} onRemove={() => remove(type)} />
          )}
        </For>
        <Show when={status()} fallback={undefined}>
          {(value) => (
            <Show when={value().bots.length === 0}>
              <SettingsRow title={language.t("settings.remote.empty.title")} description={language.t("settings.remote.empty.description")}>
                <span />
              </SettingsRow>
            </Show>
          )}
        </Show>
      </SettingsList>
    </div>
  )
}

const BotRow: Component<{
  type: Platform
  bot: RemoteBotStatus | undefined
  onSave: (input: { token?: string; allow: string[] }) => void
  onRemove: () => void
}> = (props) => {
  const language = useLanguage()
  const [token, setToken] = createSignal("")
  const [allow, setAllow] = createSignal("")

  // The allow list lives on the server, so a load or a save refills the field; the token never comes back.
  createEffect(() => {
    const current = props.bot
    setAllow((current?.allow ?? []).join(", "))
  })

  const ids = () =>
    allow()
      .split(",")
      .map((value) => value.trim())
      .filter((value) => value !== "")

  const save = () => {
    const typed = token().trim()
    // An empty field means "keep the stored token", so the request simply omits it.
    props.onSave(typed === "" ? { allow: ids() } : { token: typed, allow: ids() })
    setToken("")
  }

  return (
    <SettingsRow
      title={props.type === "telegram" ? "Telegram" : "Discord"}
      description={
        props.bot?.error ??
        (props.bot
          ? language.t(props.bot.allow.length === 0 ? "settings.remote.allow.none" : "settings.remote.allow.set")
          : language.t("settings.remote.token.description"))
      }
    >
      <div class="flex w-full max-w-[520px] flex-col gap-2">
        <div class="flex items-center gap-2">
          <TextInput
            type="password"
            appearance="small"
            value={token()}
            onInput={(event) => setToken(event.currentTarget.value)}
            placeholder={language.t("settings.remote.token.placeholder")}
            aria-label={language.t("settings.remote.token.title")}
            autocomplete="off"
            spellcheck={false}
          />
          <Button size="small" variant="ghost-muted" onClick={save}>
            {language.t("settings.remote.save")}
          </Button>
          <Show when={props.bot}>
            <Button size="small" variant="ghost-muted" onClick={props.onRemove}>
              {language.t("settings.remote.remove")}
            </Button>
          </Show>
        </div>
        <TextInput
          appearance="small"
          value={allow()}
          onInput={(event) => setAllow(event.currentTarget.value)}
          placeholder={language.t("settings.remote.allow.placeholder")}
          aria-label={language.t("settings.remote.allow.title")}
          autocomplete="off"
          spellcheck={false}
        />
        <Show when={props.bot}>
          <span class="text-11-regular text-v2-text-text-muted">
            {language.t(props.bot!.running ? "settings.remote.running" : "settings.remote.stopped")}
          </span>
        </Show>
      </div>
    </SettingsRow>
  )
}
