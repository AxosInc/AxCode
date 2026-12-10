import type { ExperimentalWarpStateOutput } from "@axcode/client/promise"
import { Button } from "@axcode/ui/button"
import { For, Show, onCleanup, onMount, type Component } from "solid-js"
import { createStore } from "solid-js/store"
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
 * One row per tunnel with both exits, because the pool keys a tunnel on its IPv4 — the address a
 * provider's allowance follows — which itself follows the endpoint the tunnel connected to. A row
 * that is still starting says which attempt it is on and why the last one failed, so a tunnel that
 * will not come up is readable instead of an empty status. The event list is the other half: a
 * free-tier limit and the swap after it sit beside each other instead of in two places.
 */
export const SettingsWarp: Component = () => {
  const language = useLanguage()
  const serverSdk = useServerSDK()
  const [pool, setPool] = createStore<{ state?: State; failure?: string; busy: boolean }>({ busy: false })

  const read = async () => {
    setPool("state", await serverSdk.api.experimental.warp.state())
    setPool("failure", undefined)
  }

  const refresh = () => {
    void read().catch((cause) => setPool("failure", errorMessage(cause, "")))
  }

  const act = (input: { all?: boolean; slot?: number; key?: string }) => {
    setPool("busy", true)
    // The route answers as soon as the work is queued; the rebuild itself runs on, so the poll
    // below shows it advancing instead of the button staying locked for minutes.
    void serverSdk.api.experimental.warp
      .rotate(input)
      .then((next) => {
        setPool("state", next)
        setPool("failure", undefined)
        setTimeout(() => setPool("busy", false), 1_200)
      })
      .catch((cause) => {
        setPool("failure", errorMessage(cause, ""))
        setPool("busy", false)
      })
  }

  onMount(() => {
    refresh()

    const timer = setInterval(() => {
      if (document.visibilityState !== "visible") return
      refresh()
    }, POLL_MS)

    onCleanup(() => clearInterval(timer))
  })

  const assigned = (slot: Slot) => slot.assigned ?? language.t("settings.warp.free")

  const events = (all: readonly Event[]) => [...all].reverse().slice(0, 40)

  /**
   * What a row says under its title: what it is doing now, then its exits, then where it goes out.
   *
   * A starting slot has no exits yet, so its own progress line is the only useful text; an error
   * keeps its reason and loses the empty exit fields.
   */
  const detail = (slot: Slot) => {
    if (slot.status === "error") return slot.error || language.t("settings.warp.slots.noExit")

    if (slot.status === "starting")
      return [slot.progress, slot.error].filter(Boolean).join(" · ") || language.t("settings.warp.loading")

    const exit = `${language.t("settings.warp.slots.exit")} ${slot.v6 || "—"} / ${slot.v4 || "—"}`

    return `${exit} · ${language.t("settings.warp.slots.agent")} ${assigned(slot)} · ${slot.endpoint || "—"}`
  }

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
              when={pool.state}
              fallback={<span class="text-12-regular text-text-weak">{language.t("settings.warp.loading")}</span>}
            >
              {(current) => (
                <span class="text-12-regular text-text-weak">
                  {current().enabled
                    ? language.t("settings.warp.state.on", {
                        count: current().slots.length,
                        standing: current().standing,
                        warm: current().warm,
                      })
                    : language.t("settings.warp.state.off")}
                  <Show when={current().busy}>
                    <span>{language.t("settings.warp.state.busy")}</span>
                  </Show>
                </span>
              )}
            </Show>
            <Button
              appearance="outline"
              size="small"
              disabled={pool.busy}
              onClick={() => act({ all: true })}
              data-action="settings-warp-rotate-all"
            >
              {language.t("settings.warp.rotateAll")}
            </Button>
          </div>
        </SettingsRow>
        <Show when={pool.failure}>
          {(message) => (
            <SettingsRow title={language.t("settings.warp.error.title")} description={message()}>
              <Button appearance="outline" size="small" onClick={refresh}>
                {language.t("settings.warp.refresh")}
              </Button>
            </SettingsRow>
          )}
        </Show>
      </SettingsList>

      <Show when={pool.state?.slots.length}>
        <h4 class="settings-section-title">{language.t("settings.warp.slots.title")}</h4>
        <p class="text-12-regular text-text-weak">{language.t("settings.warp.slots.description")}</p>
        <SettingsList>
          <For each={pool.state?.slots ?? []}>
            {(slot) => (
              <SettingsRow
                title={`#${slot.id} · ${slot.status} · ${age(slot.since)}${
                  slot.attempts ? ` · ${language.t("settings.warp.slots.attempt", { count: slot.attempts })}` : ""
                }`}
                description={detail(slot)}
              >
                <Button
                  appearance="outline"
                  size="small"
                  disabled={pool.busy || !pool.state?.enabled}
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

      <Show when={pool.state?.events.length}>
        <h4 class="settings-section-title">{language.t("settings.warp.events.title")}</h4>
        <p class="text-12-regular text-text-weak">{language.t("settings.warp.events.description")}</p>
        <SettingsList>
          <For each={events(pool.state?.events ?? [])}>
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
