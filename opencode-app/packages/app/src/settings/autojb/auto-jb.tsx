import { Button } from "@axcode/ui/button"
import { Switch } from "@axcode/ui/switch"
import { createMemo, For, onCleanup, onMount, Show, type Component } from "solid-js"
import { createStore } from "solid-js/store"
import { useLanguage } from "@/runtime/i18n/language"
import { usePlatform, type InfiniteAgentsMd } from "@/runtime/platform/platform"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"

export const SettingsAutoJb: Component = () => {
  const language = useLanguage()
  const platform = usePlatform()

  const [state, setState] = createStore<{
    presets: InfiniteAgentsMd | undefined
    text: string
    saved: string
    name: string
    busy: boolean
    note: { ok: boolean; message: string } | undefined
  }>({
    presets: undefined,
    text: "",
    saved: "",
    name: "",
    busy: false,
    note: undefined,
  })

  const apply = (next: InfiniteAgentsMd) => {
    setState("presets", next)
    setState("text", next.content)
    setState("saved", next.content)
    window.dispatchEvent(new Event("infinite-auto-jb"))
  }

  const refresh = () => {
    const infinite = platform.infinite

    if (!infinite || state.busy) return
    void infinite
      .agentsMdState()
      .then((next) => {
        if (state.text !== state.saved) {
          setState("presets", next)
          return
        }
        setState("presets", next)
        setState("text", next.content)
        setState("saved", next.content)
      })
      .catch(() => {})
  }

  const show = async (work: () => Promise<InfiniteAgentsMd>) => {
    if (!platform.infinite) return
    setState("busy", true)
    setState("note", undefined)
    try {
      apply(await work())
    } catch (error) {
      setState("note", { ok: false, message: error instanceof Error ? error.message : String(error) })
    } finally {
      setState("busy", false)
    }
  }

  const load = () => {
    const infinite = platform.infinite

    if (!infinite) return
    void infinite
      .agentsMdState()
      .then(apply)
      .catch((error) => setState("note", { ok: false, message: error instanceof Error ? error.message : String(error) }))
  }

  onMount(() => {
    load()
    window.addEventListener("infinite-auto-jb", refresh)
    onCleanup(() => window.removeEventListener("infinite-auto-jb", refresh))
  })

  const presets = createMemo(() => state.presets)

  const activeSaved = createMemo(() => {
    const found = presets()

    if (!found) return undefined
    return found.presets.find((item) => item.id === found.active)
  })

  const chars = createMemo(() => Array.from(state.text).length)

  const pick = (id: string) => {
    const infinite = platform.infinite

    if (!infinite) return
    void show(async () => {
      const found = await infinite.agentsMdPresetContent(id)
      return infinite.agentsMdSetContent(found.content)
    })
  }

  const save = () => {
    const infinite = platform.infinite

    if (!infinite) return
    void show(async () => {
      const next = await infinite.agentsMdSetContent(state.text)
      setState("note", { ok: true, message: language.t("settings.autoJb.saved") })
      return next
    })
  }

  const reset = () => {
    const infinite = platform.infinite

    if (!infinite) return
    void show(async () => {
      const next = await infinite.agentsMdReset()
      setState("note", { ok: true, message: language.t("settings.autoJb.resetDone") })
      return next
    })
  }

  const savePreset = () => {
    const infinite = platform.infinite

    if (!infinite) return
    const name = state.name.trim()

    if (!name) return
    void show(async () => {
      const next = await infinite.agentsMdSavePreset(name, state.text)
      setState("name", "")
      setState("note", { ok: true, message: language.t("settings.autoJb.presetSaved", { name }) })
      return next
    })
  }

  const removePreset = () => {
    const infinite = platform.infinite
    const active = activeSaved()

    if (!infinite || !active) return
    void show(async () => {
      const next = await infinite.agentsMdDeletePreset(active.id)
      setState("note", { ok: true, message: language.t("settings.autoJb.presetDeleted") })
      return next
    })
  }

  const toggle = (enabled: boolean) => {
    const infinite = platform.infinite

    if (!infinite) return
    void show(() => infinite.agentsMdSetEnabled(enabled))
  }

  return (
    <Show when={platform.infinite}>
      <div class="settings-section">
        <h3 class="settings-section-title">{language.t("settings.autoJb.title")}</h3>
        <p class="text-12-regular text-text-weak">{language.t("settings.autoJb.description")}</p>
        <SettingsList>
          <SettingsRow
            title={language.t("settings.autoJb.enabled.title")}
            description={language.t("settings.autoJb.enabled.description")}
          >
            <div data-action="settings-auto-jb-enabled">
              <Switch checked={presets()?.enabled ?? false} onChange={toggle} />
            </div>
          </SettingsRow>
          <Show when={presets()}>
            {(found) => (
              <>
                <div
                  data-component="settings-row"
                  data-align="start"
                  style={{ "flex-direction": "column", "align-items": "stretch", "flex-wrap": "nowrap" }}
                >
                  <div data-slot="settings-row-copy">
                    <div data-slot="settings-row-title">{language.t("settings.autoJb.presets.title")}</div>
                    <div data-slot="settings-row-description">{language.t("settings.autoJb.presets.description")}</div>
                  </div>
                  <div class="flex flex-wrap items-center gap-1.5" data-action="settings-auto-jb-presets">
                    <For each={found().bundled}>
                      {(preset) => (
                        <Button
                          size="small"
                          variant={found().active === preset.id ? "neutral" : "ghost-muted"}
                          disabled={state.busy}
                          title={language.t("settings.autoJb.presets.characters", {
                            count: preset.length.toLocaleString(),
                          })}
                          onClick={() => void pick(preset.id)}
                        >
                          {preset.name}
                        </Button>
                      )}
                    </For>
                    <For each={found().presets}>
                      {(preset) => (
                        <Button
                          size="small"
                          variant={found().active === preset.id ? "neutral" : "ghost-muted"}
                          disabled={state.busy}
                          title={language.t("settings.autoJb.presets.characters", {
                            count: preset.length.toLocaleString(),
                          })}
                          onClick={() => void pick(preset.id)}
                        >
                          {preset.name}
                        </Button>
                      )}
                    </For>
                  </div>
                </div>
                <SettingsRow
                  title={language.t("settings.autoJb.editor.title")}
                  description={language.t("settings.autoJb.editor.description")}
                >
                  <span />
                </SettingsRow>
                <div class="px-1 pb-2">
                  <textarea
                    class="h-72 w-full resize-y rounded-lg border border-v2-border-border-muted bg-v2-background-bg-layer-02 px-3 py-2 font-mono text-12-regular text-v2-text-text-base focus:border-v2-background-bg-accent focus:outline-none"
                    data-action="settings-auto-jb-editor"
                    aria-label={language.t("settings.autoJb.editor.title")}
                    placeholder={language.t("settings.autoJb.editor.placeholder")}
                    spellcheck={false}
                    value={state.text}
                    onInput={(event) => setState("text", event.currentTarget.value)}
                  />
                  <div class="mt-2 flex flex-wrap items-center gap-2">
                    <Button
                      size="small"
                      variant="neutral"
                      data-action="settings-auto-jb-save"
                      disabled={state.busy}
                      onClick={save}
                    >
                      {language.t("settings.autoJb.save")}
                    </Button>
                    <Button
                      size="small"
                      variant="ghost-muted"
                      data-action="settings-auto-jb-reset"
                      disabled={state.busy}
                      onClick={reset}
                    >
                      {language.t("settings.autoJb.reset")}
                    </Button>
                    <Show when={activeSaved()}>
                      <Button
                        size="small"
                        variant="ghost-danger"
                        data-action="settings-auto-jb-delete"
                        disabled={state.busy}
                        onClick={removePreset}
                      >
                        {language.t("settings.autoJb.deletePreset")}
                      </Button>
                    </Show>
                    <span class="ml-auto text-12-regular text-text-weak">
                      {language.t("settings.autoJb.editor.count", {
                        count: chars().toLocaleString(),
                        max: found().max.toLocaleString(),
                      })}
                    </span>
                  </div>
                </div>
                <SettingsRow
                  title={language.t("settings.autoJb.new.title")}
                  description={language.t("settings.autoJb.new.description")}
                >
                  <div class="flex items-center gap-2">
                    <input
                      class="w-48 rounded-lg border border-v2-border-border-muted bg-v2-background-bg-layer-02 px-2.5 py-1.5 text-12-regular text-v2-text-text-base focus:border-v2-background-bg-accent focus:outline-none"
                      aria-label={language.t("settings.autoJb.new.name")}
                      placeholder={language.t("settings.autoJb.new.name")}
                      spellcheck={false}
                      value={state.name}
                      onInput={(event) => setState("name", event.currentTarget.value)}
                    />
                    <Button
                      size="small"
                      variant="ghost-muted"
                      data-action="settings-auto-jb-savepreset"
                      disabled={state.busy || state.name.trim().length === 0}
                      onClick={savePreset}
                    >
                      {language.t("settings.autoJb.new.action")}
                    </Button>
                  </div>
                </SettingsRow>
                <SettingsRow
                  title={language.t("settings.autoJb.localFolder.title")}
                  description={language.t("settings.autoJb.localFolder.description", { folder: found().localFolder })}
                >
                  <code class="text-12-regular text-text-weak">{found().file}</code>
                </SettingsRow>
                <Show when={state.note}>
                  {(note) => (
                    <SettingsRow title={note().message} description="">
                      <span class="size-2 rounded-full" classList={{ "bg-v2-state-fg-success": note().ok, "bg-v2-state-fg-danger": !note().ok }} />
                    </SettingsRow>
                  )}
                </Show>
              </>
            )}
          </Show>
        </SettingsList>
      </div>
    </Show>
  )
}
