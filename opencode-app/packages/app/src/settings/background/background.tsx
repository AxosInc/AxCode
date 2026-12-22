import { Button } from "@axcode/ui/button"
import { Select } from "@axcode/ui/select"
import { Switch } from "@axcode/ui/switch"
import { For, Show, createEffect, createSignal, onCleanup, type Component } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"
import { BackgroundSection } from "@/settings/background/picture"
import { applyBackground } from "@/shell/infinite-look"
import {
  getAnimation,
  lightModes,
  paletteFor,
  presetNames,
  presets,
  qualities,
  rates,
  resolutions,
  setAnimation,
  withStop,
  type AnimationSettings,
  type PresetName,
} from "@/shell/background-animation"
import { createAnimation, type Animation } from "@/shell/background-renderer"
import { isPresetName } from "@/shell/background-animation"
import "@/settings/settings.css"

const presetLabels = {
  Original: "settings.background.preset.original",
  Sunset: "settings.background.preset.sunset",
  Aurora: "settings.background.preset.aurora",
  Ocean: "settings.background.preset.ocean",
  Mono: "settings.background.preset.mono",
  Ember: "settings.background.preset.ember",
} as const satisfies Record<PresetName, string>

const qualityLabels = {
  360: "settings.background.render.quality.light",
  540: "settings.background.render.quality.balanced",
  900: "settings.background.render.quality.fine",
} as const

const sliders = [
  { key: "speed", apply: (value: number) => ({ speed: value }), title: "settings.background.speed.title", description: "settings.background.speed.description", min: 0, max: 3, step: 0.05 },
  { key: "intensity", apply: (value: number) => ({ intensity: value }), title: "settings.background.streaks.title", description: "settings.background.streaks.description", min: 0, max: 2, step: 0.05 },
  { key: "soft", apply: (value: number) => ({ soft: value }), title: "settings.background.softness.title", description: "settings.background.softness.description", min: 0.4, max: 1.8, step: 0.05 },
  { key: "detail", apply: (value: number) => ({ detail: value }), title: "settings.background.detail.title", description: "settings.background.detail.description", min: 10, max: 60, step: 1 },
  { key: "contrast", apply: (value: number) => ({ contrast: value }), title: "settings.background.contrast.title", description: "settings.background.contrast.description", min: 0.6, max: 1.6, step: 0.05 },
  { key: "glow", apply: (value: number) => ({ glow: value }), title: "settings.background.glow.title", description: "settings.background.glow.description", min: 0.3, max: 1.7, step: 0.05 },
] as const satisfies readonly {
  key: keyof Pick<AnimationSettings, "speed" | "intensity" | "soft" | "detail" | "contrast" | "glow">
  apply: (value: number) => Partial<AnimationSettings>
  title: string
  description: string
  min: number
  max: number
  step: number
}[]

const brushedKeys = new Set(["intensity", "soft", "detail", "contrast", "glow"])

const modeOf = (id: string) => lightModes.find((item) => item.id === id)

const modeLabel = (id: string) => (id === "brushed-light" ? "Brushed Light" : (modeOf(id)?.name ?? id))

const modeGroup = (id: string) => (id === "brushed-light" ? "Built-in" : (modeOf(id)?.group ?? "Built-in"))

const same = (a: AnimationSettings, b: AnimationSettings) => JSON.stringify(a) === JSON.stringify(b)

/**
 * The background, on a page of its own.
 *
 * Two kinds share the page because they compete for the same layer: a picture or a video, and an
 * animated wall. The wall is edited as a draft: the preview beside the controls follows every change
 * at once, and the wall behind the app only takes it when Apply is pressed. That is what keeps a
 * slider drag from repainting the whole app on each step, and it means a mode can be looked at
 * before it replaces the one in use.
 */
export const SettingsBackground: Component = () => {
  const language = useLanguage()
  // Two separate copies: a store would merge into the object both properties shared, so a draft
  // change would land on the applied wall too and Apply would never be offered.
  const [applied, setApplied] = createSignal<AnimationSettings>(getAnimation())
  const [draft, setDraft] = createSignal<AnimationSettings>({ ...getAnimation() })
  const [preview, setPreview] = createSignal<Animation>()
  // A signal, not a plain variable: the canvas is created with the animation kind, and the preview
  // must start whenever it appears, not only when the page first rendered.
  const [canvas, setCanvas] = createSignal<HTMLCanvasElement>()

  const update = (patch: Partial<AnimationSettings>) => {
    setDraft({ ...draft(), ...patch })
    preview()?.wake()
  }

  const kind = () => (draft().mode === "none" ? "picture" : "animation")

  const chooseKind = (next: "picture" | "animation") => {
    if (next === "picture") {
      update({ mode: "none" })

      return
    }

    const mode = applied().mode === "none" ? "brushed-light" : applied().mode
    update({ mode, colors: applied().preset === "Default" ? paletteFor(mode) : applied().colors })
  }

  const chooseMode = (id: string | null) => {
    if (!id) return
    const preset = draft().preset
    update({ mode: id, colors: preset === "Default" ? paletteFor(id) : draft().colors })
  }

  const choosePreset = (name: string | null) => {
    if (!name) return

    if (name === "Default") {
      update({ preset: "Default", colors: paletteFor(draft().mode) })

      return
    }

    if (!isPresetName(name)) {
      update({ preset: "Custom" })

      return
    }

    update({ preset: name, colors: presets[name] })
  }

  const apply = () => {
    setAnimation(draft())
    setApplied(getAnimation())
    applyBackground()
  }

  const revert = () => setDraft(getAnimation())

  createEffect(() => {
    // The canvas only exists while the animation kind is chosen, so the preview is created with it.
    const element = canvas()

    if (kind() !== "animation" || !element) return

    const animation = createAnimation({
      canvas: element,
      read: draft,
      preview: true,
      onCycle: (preset, colors) => update({ preset, colors }),
    })

    setPreview(animation)
    onCleanup(() => {
      setPreview(undefined)
      animation.destroy()
    })
  })

  const presetOptions = () => ["Default", ...presetNames, "Custom"]

  const presetLabel = (name: string) => {
    if (name === "Default") return language.t("settings.background.colors.default")

    if (isPresetName(name)) return language.t(presetLabels[name])

    return language.t("settings.background.colors.custom")
  }

  return (
    <>
      <div class="settings-tab-header">
        <div class="settings-tab-header-row">
          <div class="flex flex-col gap-1">
            <h2 class="settings-tab-title">{language.t("settings.background.title")}</h2>
            <span class="text-11-regular text-v2-text-text-muted">{language.t("settings.background.description")}</span>
          </div>
          <div class="flex items-center gap-2">
            <span class="text-12-regular text-v2-text-text-muted">
              {same(draft(), applied())
                ? language.t("settings.background.applied")
                : language.t("settings.background.draft")}
            </span>
            <Button appearance="outline" size="small" disabled={same(draft(), applied())} onClick={revert}>
              {language.t("settings.background.revert")}
            </Button>
            <Button appearance="solid" size="small" disabled={same(draft(), applied())} onClick={apply} data-action="settings-background-apply">
              {language.t("settings.background.apply")}
            </Button>
          </div>
        </div>
      </div>

      <div class="settings-tab-body">
        <div class="settings-section">
          <SettingsList>
            <SettingsRow
              title={language.t("settings.background.kind.title")}
              description={language.t("settings.background.kind.description")}
            >
              <div class="flex gap-2">
                <Button
                  appearance={kind() === "picture" ? "solid" : "outline"}
                  size="small"
                  onClick={() => chooseKind("picture")}
                  data-action="settings-background-kind-picture"
                >
                  {language.t("settings.background.kind.picture")}
                </Button>
                <Button
                  appearance={kind() === "animation" ? "solid" : "outline"}
                  size="small"
                  onClick={() => chooseKind("animation")}
                  data-action="settings-background-kind-animation"
                >
                  {language.t("settings.background.kind.animation")}
                </Button>
              </div>
            </SettingsRow>
          </SettingsList>
        </div>

        <Show when={kind() === "picture"}>
          <div class="settings-section">
            <BackgroundSection />
          </div>
        </Show>

        <Show when={kind() === "animation"}>
          <div class="settings-section">
            <canvas
              ref={setCanvas}
              class="aspect-[16/9] w-full rounded-2xl border border-v2-border-border-muted bg-v2-background-bg-layer-02"
              aria-label={language.t("settings.background.preview")}
            />
            <p class="mt-2 text-12-regular text-text-weak">{language.t("settings.background.preview.hint")}</p>
          </div>

          <div class="settings-section">
            <h3 class="settings-section-title">{language.t("settings.background.mode.title")}</h3>
            <p class="text-12-regular text-text-weak">{language.t("settings.background.mode.description")}</p>
            <SettingsList>
              <SettingsRow
                title={language.t("settings.background.mode.pick.title")}
                description={language.t("settings.background.mode.pick.description")}
              >
                <Select
                  data-action="settings-background-mode"
                  options={["brushed-light", ...lightModes.map((item) => item.id)]}
                  current={draft().mode}
                  placement="bottom-end"
                  gutter={6}
                  label={modeLabel}
                  groupBy={modeGroup}
                  onSelect={chooseMode}
                />
              </SettingsRow>
            </SettingsList>
          </div>

          <div class="settings-section">
            <h3 class="settings-section-title">{language.t("settings.background.colors.title")}</h3>
            <p class="text-12-regular text-text-weak">{language.t("settings.background.colors.description")}</p>
            <SettingsList>
              <SettingsRow
                title={language.t("settings.background.colors.preset.title")}
                description={language.t("settings.background.colors.preset.description")}
              >
                <Select
                  data-action="settings-background-preset"
                  options={presetOptions()}
                  current={draft().preset}
                  placement="bottom-end"
                  gutter={6}
                  label={presetLabel}
                  onSelect={choosePreset}
                />
              </SettingsRow>
              <SettingsRow
                title={language.t("settings.background.colors.stops.title")}
                description={language.t("settings.background.colors.stops.description")}
              >
                <div class="flex gap-2">
                  <For each={draft().colors}>
                    {(stop, index) => (
                      <input
                        type="color"
                        value={stop}
                        aria-label={language.t("settings.background.colors.stop", { count: index() + 1 })}
                        class="h-8 w-10 cursor-pointer rounded-md border border-v2-border-border-muted bg-transparent p-0"
                        onInput={(event) => update({ colors: withStop(draft().colors, index(), event.currentTarget.value), preset: "Custom" })}
                      />
                    )}
                  </For>
                </div>
              </SettingsRow>
              <SettingsRow
                title={language.t("settings.background.colors.cycle.title")}
                description={language.t("settings.background.colors.cycle.description")}
              >
                <Switch checked={draft().cycle} onChange={(checked) => update({ cycle: checked })} />
              </SettingsRow>
            </SettingsList>
          </div>

          <div class="settings-section">
            <h3 class="settings-section-title">{language.t("settings.background.flow.title")}</h3>
            <p class="text-12-regular text-text-weak">{language.t("settings.background.flow.description")}</p>
            <SettingsList>
              <For each={sliders}>
                {(slider) => (
                  <Show when={draft().mode === "brushed-light" || !brushedKeys.has(slider.key)}>
                    <SettingsRow title={language.t(slider.title)} description={language.t(slider.description)}>
                      <div class="flex items-center gap-3">
                        <input
                          type="range"
                          min={slider.min}
                          max={slider.max}
                          step={slider.step}
                          value={draft()[slider.key]}
                          class="w-40"
                          onInput={(event) => update(slider.apply(Number(event.currentTarget.value)))}
                        />
                        <span class="w-10 text-right text-12-regular text-text-weak">
                          {draft()[slider.key].toFixed(slider.step < 1 ? 2 : 0)}
                        </span>
                      </div>
                    </SettingsRow>
                  </Show>
                )}
              </For>
              <Show when={draft().mode === "brushed-light"}>
                <SettingsRow title={language.t("settings.background.seed.title")} description={language.t("settings.background.seed.description")}>
                  <div class="flex items-center gap-2">
                    <input
                      type="number"
                      min="0"
                      max="999"
                      value={draft().seed}
                      class="w-20 rounded-lg border border-v2-border-border-muted bg-v2-background-bg-layer-02 px-2 py-1 text-12-regular text-v2-text-text-base"
                      onChange={(event) => update({ seed: Math.max(0, Math.min(999, Number(event.currentTarget.value) || 0)) })}
                    />
                    <Button
                      appearance="outline"
                      size="small"
                      onClick={() => update({ seed: Math.floor(Math.random() * 1000) })}
                      data-action="settings-background-shuffle"
                    >
                      {language.t("settings.background.seed.shuffle")}
                    </Button>
                  </div>
                </SettingsRow>
              </Show>
              <SettingsRow title={language.t("settings.background.pause.title")} description={language.t("settings.background.pause.description")}>
                <Switch checked={draft().paused} onChange={(checked) => update({ paused: checked })} />
              </SettingsRow>
            </SettingsList>
          </div>

          <div class="settings-section">
            <h3 class="settings-section-title">{language.t("settings.background.render.title")}</h3>
            <p class="text-12-regular text-text-weak">{language.t("settings.background.render.description")}</p>
            <SettingsList>
              <SettingsRow title={language.t("settings.background.render.resolution.title")} description={language.t("settings.background.render.resolution.description")}>
                <Select
                  data-action="settings-background-resolution"
                  options={resolutions}
                  current={draft().resolution}
                  placement="bottom-end"
                  gutter={6}
                  value={(item) => item}
                  label={(item) => (item === "native" ? language.t("settings.background.render.native") : item.replace("x", " × "))}
                  onSelect={(item) => item && update({ resolution: item })}
                />
              </SettingsRow>
              <Show when={draft().mode === "brushed-light"}>
                <SettingsRow title={language.t("settings.background.render.quality.title")} description={language.t("settings.background.render.quality.description")}>
                  <Select
                    data-action="settings-background-quality"
                    options={qualities}
                    current={draft().quality}
                    placement="bottom-end"
                    gutter={6}
                    value={(item) => String(item)}
                    label={(item) => language.t(qualityLabels[item])}
                    onSelect={(item) => item && update({ quality: item })}
                  />
                </SettingsRow>
              </Show>
              <SettingsRow title={language.t("settings.background.render.fps.title")} description={language.t("settings.background.render.fps.description")}>
                <Select
                  data-action="settings-background-fps"
                  options={rates}
                  current={draft().fps}
                  placement="bottom-end"
                  gutter={6}
                  value={(item) => String(item)}
                  label={(item) => (item === 0 ? language.t("settings.background.render.uncapped") : `${item}`)}
                  onSelect={(item) => item !== null && update({ fps: item })}
                />
              </SettingsRow>
            </SettingsList>
          </div>
        </Show>

        <Show when={kind() === "picture"}>
          <p class="text-12-regular text-text-weak">{language.t("settings.background.picture.hint")}</p>
        </Show>
      </div>
    </>
  )
}
