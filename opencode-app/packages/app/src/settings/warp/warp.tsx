import type { ExperimentalWarpStateOutput } from "@axcode/client/promise"
import { Button } from "@axcode/ui/button"
import { For, Show, createSignal, onCleanup, onMount, type Component } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import { useServerSDK } from "@/runtime/server/client"
import { errorMessage } from "@/shell/layout/helpers"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"

type State = ExperimentalWarpStateOutput

type Slot = State["slots"][number]

type Event = State["events"][number]

const POLL_MS = 4_000

const clock = (at: number) => new Date(at).toLocaleTimeString()

const age = (since: number) => {
  if (!since) return "—"

  const seconds = Math.max(0, Math.round((Date.now() - since) / 1000))

  if (seconds < 60) return `${seconds}s`

  const minutes = Math.round(seconds / 60)

  if (minutes < 60) return `${minutes}m`

  return `${Math.round(minutes / 60)}h`
}

/**
 * The builtin WARP pool, on the page that owns it.
 *
 * One row per tunnel with both exits, because the pool keys a tunnel on its IPv6 while the IPv4 is a
 * shared Cloudflare egress: two rows on the same IPv4 are the shape of a rotation that changed
 * nothing. The event list is the other half, so a free-tier limit and the swap after it sit beside
 * each other instead of in two places.
 */
export const SettingsWarp: Component = () => {
  const language = useLanguage()
  const serverSdk = useServerSDK()
  const [state, setState] = createSignal<State | undefined>(undefined)
  const [failure, setFailure] = createSignal<string | undefined>(undefined)
  const [busy, setBusy] = createSignal(false)

  const read = async () => {
    const next = await serverSdk.api.experimental.warp.state()

    setState(next)
  }

  const refresh = () => {
    void read().catch((cause) => setFailure(errorMessage(cause, "")))
  }

  const act = (input: { all?: boolean; slot?: number; key?: string }) => {
    setBusy(true)
    void serverSdk.api.experimental.warp
      .rotate(input)
      .then((next) => {
        setState(next)
        setFailure(undefined)
      })
      .catch((cause) => setFailure(errorMessage(cause, "")))
      .finally(() => setBusy(false))
  }

  onMount(() => {
    refresh()

    const timer = setInterval(() => {
      if (document.visibilityState === "visible") refresh()
    }, POLL_MS)

    onCleanup(() => clearInterval(timer))
  })

  const pool = () => state()

  const assigned = (slot: Slot) => slot.assigned ?? language.t("settings.warp.free")

  const events = (all: readonly Event[]) => [...all].reverse().slice(0, 40)

  return (
    <div class="settings-section">
      <h3 class="settings-section-title">{language.t("settings.warp.title")}</h3>
      <p class="text-12-regular text-text-weak">{language.t("settings.warp.description")}</p>
      <SettingsList>
        <SettingsRow
          title={language.t("settings.warp.state.title")}
          description={language.t("settings.warp.state.description")}
        >
          <div class="flex items-center gap-2">
            <Show
              when={pool()}
              fallback={<span class="text-12-regular text-text-weak">{language.t("settings.warp.loading")}</span>}
            >
              {(current) => (
                <span class="text-12-regular text-text-weak">
                  {current().enabled
                    ? language.t("settings.warp.state.on", {
                        count: current().slots.length,
                        warm: current().warm,
                      })
                    : language.t("settings.warp.state.off")}
                </span>
              )}
            </Show>
            <Button
              appearance="outline"
              size="small"
              disabled={busy()}
              onClick={() => act({ all: true })}
              data-action="settings-warp-rotate-all"
            >
              {language.t("settings.warp.rotateAll")}
            </Button>
          </div>
        </SettingsRow>
        <Show when={failure()}>
          {(message) => (
            <SettingsRow title={language.t("settings.warp.error.title")} description={message()}>
              <Button appearance="outline" size="small" onClick={refresh}>
                {language.t("settings.warp.refresh")}
              </Button>
            </SettingsRow>
          )}
        </Show>
      </SettingsList>

      <Show when={pool()?.slots.length}>
        <h4 class="settings-section-title">{language.t("settings.warp.slots.title")}</h4>
        <p class="text-12-regular text-text-weak">{language.t("settings.warp.slots.description")}</p>
        <SettingsList>
          <For each={pool()?.slots ?? []}>
            {(slot) => (
              <SettingsRow
                title={`#${slot.id} · ${slot.status} · ${age(slot.since)}`}
                description={
                  slot.error
                    ? slot.error
                    : `${language.t("settings.warp.slots.exit")} ${slot.v6 || "—"} / ${slot.v4 || "—"} · ${language.t("settings.warp.slots.agent")} ${assigned(slot)} · ${slot.endpoint || "—"}`
                }
              >
                <Button
                  appearance="outline"
                  size="small"
                  disabled={busy() || !pool()?.enabled}
                  onClick={() => act({ slot: slot.id })}
                  data-action={`settings-warp-rotate-${slot.id}`}
                >
                  {language.t("settings.warp.rotate")}
                </Button>
              </SettingsRow>
            )}
          </For>
        </SettingsList>
      </Show>

      <Show when={pool()?.events.length}>
        <h4 class="settings-section-title">{language.t("settings.warp.events.title")}</h4>
        <p class="text-12-regular text-text-weak">{language.t("settings.warp.events.description")}</p>
        <SettingsList>
          <For each={events(pool()?.events ?? [])}>
            {(event) => (
              <SettingsRow title={`${clock(event.at)} · ${event.kind}`} description={event.detail}>
                <span />
              </SettingsRow>
            )}
          </For>
        </SettingsList>
      </Show>
    </div>
  )
}
