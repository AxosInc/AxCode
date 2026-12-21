import { Button } from "@axcode/ui/button"
import { Select } from "@axcode/ui/select"
import { For, Show, createSignal, type Component } from "solid-js"
import { createStore } from "solid-js/store"
import { useLanguage } from "@/runtime/i18n/language"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"
import {
  applyLookPreset,
  exportLook,
  getAccentColor,
  getComposerBorder,
  getComposerColor,
  getComposerOpacity,
  getComposerOutlineWidth,
  getComposerRadius,
  getDialogOpacity,
  getRainbow,
  getRecoveryColor,
  getRecoveryOpacity,
  getTextColor,
  importLook,
  LOOK_PRESETS,
  resetLook,
  setAccentColor,
  setComposerBorder,
  setComposerColor,
  setComposerOpacity,
  setComposerOutlineWidth,
  setComposerRadius,
  setDialogOpacity,
  setRainbow,
  setRecoveryColor,
  setRecoveryOpacity,
  setTextColor,
  type LookPreset,
  type RainbowTarget,
} from "@/shell/infinite-look"
import {
  applySettingsSize,
  readSettingsSize,
  settingsSizeDefault,
  settingsSizeMin,
  writeSettingsSize,
} from "@/shell/settings-size"
import "@/settings/settings.css"

const vivid = [
  "#ef4444",
  "#f97316",
  "#f59e0b",
  "#22c55e",
  "#14b8a6",
  "#0ea5e9",
  "#3b82f6",
  "#8b5cf6",
  "#a855f7",
  "#ec4899",
] as const

const neutrals = [
  "#ffffff",
  "#f4f4f5",
  "#d4d4d8",
  "#a1a1aa",
  "#71717a",
  "#3f3f46",
  "#27272a",
  "#000000",
  "#fef3c7",
  "#d1fae5",
] as const

const darks = [
  "#000000",
  "#1e1e1e",
  "#27272a",
  "#1e293b",
  "#172554",
  "#14532d",
  "#134e4a",
  "#3b0764",
  "#4a1230",
  "#431407",
] as const

const rainbowOptions: RainbowTarget[] = ["text", "background"]

const presetLabels = {
  default: "settings.interface.preset.default",
  midnight: "settings.interface.preset.midnight",
  paper: "settings.interface.preset.paper",
  terminal: "settings.interface.preset.terminal",
  warm: "settings.interface.preset.warm",
} as const satisfies Record<LookPreset, string>

const Swatches: Component<{
  colors: readonly string[]
  value: string
  onPick: (value: string) => void
}> = (props) => {
  const language = useLanguage()

  return (
    <div class="flex flex-wrap items-center gap-1.5">
      <For each={props.colors}>
        {(hex) => (
          <button
            type="button"
            aria-label={language.t("settings.interface.color.pick", { color: hex })}
            aria-pressed={props.value.toLowerCase() === hex}
            class="size-6 rounded-full border border-v2-border-border-base"
            classList={{
              "ring-2 ring-offset-1 ring-v2-text-text-base ring-offset-v2-background-bg-base":
                props.value.toLowerCase() === hex,
            }}
            style={{ background: hex }}
            onClick={() => props.onPick(hex)}
          />
        )}
      </For>
    </div>
  )
}

const ColorInput: Component<{ value: string; fallback: string; onPick: (value: string) => void; label: string }> = (
  props,
) => (
  <input
    type="color"
    title={props.label}
    aria-label={props.label}
    class="h-8 w-12 cursor-pointer rounded-lg border border-v2-border-border-muted bg-transparent p-0"
    value={props.value || props.fallback}
    onInput={(event) => props.onPick(event.currentTarget.value)}
  />
)

const Percent: Component<{
  value: number
  onInput: (value: number) => void
  label: string
  action?: string
}> = (props) => (
  <div class="flex items-center gap-3">
    <input
      type="range"
      min="0"
      max="100"
      value={props.value}
      aria-label={props.label}
      data-action={props.action}
      class="w-40"
      onInput={(event) => props.onInput(Number(event.currentTarget.value))}
    />
    <span class="w-10 text-right text-12-regular text-text-weak">{props.value}%</span>
  </div>
)

const Pixels: Component<{
  value: number
  min: number
  max: number
  onInput: (value: number) => void
  label: string
  action?: string
}> = (props) => (
  <div class="flex items-center gap-3">
    <input
      type="range"
      min={props.min}
      max={props.max}
      step="1"
      value={props.value}
      aria-label={props.label}
      data-action={props.action}
      class="w-40"
      onInput={(event) => props.onInput(Number(event.currentTarget.value))}
    />
    <span class="w-10 text-right text-12-regular text-text-weak">{props.value}px</span>
  </div>
)

export const SettingsInterface: Component = () => {
  const language = useLanguage()

  const [look, setLook] = createStore({
    opacity: getDialogOpacity(),
    text: getTextColor(),
    accent: getAccentColor(),
    rainbow: getRainbow(),
    composer: getComposerColor(),
    composerOutline: getComposerBorder(),
    composerOutlineWidth: getComposerOutlineWidth(),
    composerRadius: getComposerRadius(),
    composerOpacity: getComposerOpacity(),
    notice: getRecoveryColor(),
    noticeOpacity: getRecoveryOpacity(),
  })

  const syncLook = () =>
    setLook({
      opacity: getDialogOpacity(),
      text: getTextColor(),
      accent: getAccentColor(),
      rainbow: getRainbow(),
      composer: getComposerColor(),
      composerOutline: getComposerBorder(),
      composerOutlineWidth: getComposerOutlineWidth(),
      composerRadius: getComposerRadius(),
      composerOpacity: getComposerOpacity(),
      notice: getRecoveryColor(),
      noticeOpacity: getRecoveryOpacity(),
    })

  const [size, setSize] = createSignal(readSettingsSize())
  const [note, setNote] = createSignal<string>()
  let file: HTMLInputElement | undefined

  const resize = (next: { width: number; height: number }, save = true) => {
    const width = Math.max(settingsSizeMin.width, Math.round(next.width))
    const height = Math.max(settingsSizeMin.height, Math.round(next.height))
    setSize({ width, height })
    applySettingsSize({ width, height })
    if (!save) return
    if (!writeSettingsSize({ width, height })) setNote(language.t("settings.interface.size.unremembered"))
  }

  const sizeField =
    "w-24 rounded-lg border border-v2-border-border-muted bg-v2-background-bg-layer-02 px-3 py-2 text-13-regular text-v2-text-text-base outline-none focus:border-v2-border-border-focus"

  return (
    <>
      <div class="settings-tab-header">
        <div class="settings-tab-header-row">
          <div class="flex flex-col gap-1">
            <h2 class="settings-tab-title">{language.t("settings.interface.title")}</h2>
            <span class="text-11-regular text-v2-text-text-muted">{language.t("settings.interface.description")}</span>
          </div>
        </div>
      </div>

      <div class="settings-tab-body">
        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.interface.window.title")}</h3>
          <SettingsList>
            <SettingsRow
              title={language.t("settings.interface.opacity.title")}
              description={language.t("settings.interface.opacity.description")}
            >
              <Percent
                value={look.opacity}
                action="settings-interface-opacity"
                label={language.t("settings.interface.opacity.title")}
                onInput={(value) => {
                  setDialogOpacity(value)
                  setLook("opacity", getDialogOpacity())
                }}
              />
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.interface.size.title")}
              description={language.t("settings.interface.size.description")}
            >
              <div class="flex flex-wrap items-end gap-3">
                <label class="flex flex-col gap-1 text-12-regular text-v2-text-text-faint">
                  {language.t("settings.interface.size.width")}
                  <input
                    type="number"
                    class={sizeField}
                    min={settingsSizeMin.width}
                    value={size().width}
                    onInput={(event) => resize({ ...size(), width: Number(event.currentTarget.value) })}
                  />
                </label>
                <label class="flex flex-col gap-1 text-12-regular text-v2-text-text-faint">
                  {language.t("settings.interface.size.height")}
                  <input
                    type="number"
                    class={sizeField}
                    min={settingsSizeMin.height}
                    value={size().height}
                    onInput={(event) => resize({ ...size(), height: Number(event.currentTarget.value) })}
                  />
                </label>
                <Button
                  appearance="outline"
                  size="small"
                  data-action="settings-interface-size"
                  onClick={() => resize(settingsSizeDefault)}
                >
                  {language.t("settings.interface.size.reset")}
                </Button>
              </div>
            </SettingsRow>
          </SettingsList>
          <Show when={note()}>{(value) => <p class="text-12-regular text-text-weak">{value()}</p>}</Show>
        </div>

        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.interface.presets.title")}</h3>
          <p class="text-12-regular text-text-weak">{language.t("settings.interface.presets.description")}</p>
          <div class="flex flex-wrap items-center gap-2">
            <For each={LOOK_PRESETS}>
              {(preset) => (
                <Button
                  appearance="outline"
                  size="small"
                  data-action={`settings-interface-preset-${preset}`}
                  onClick={() => {
                    applyLookPreset(preset)
                    syncLook()
                  }}
                >
                  {language.t(presetLabels[preset])}
                </Button>
              )}
            </For>
          </div>
        </div>

        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.interface.colors.title")}</h3>
          <SettingsList>
            <SettingsRow
              title={language.t("settings.interface.colors.text.title")}
              description={language.t("settings.interface.colors.text.description")}
            >
              <div class="flex flex-col items-end gap-2">
                <Swatches
                  colors={neutrals}
                  value={look.text}
                  onPick={(value) => {
                    setTextColor(value)
                    setLook("text", getTextColor())
                  }}
                />
                <div class="flex items-center gap-2">
                  <ColorInput
                    value={look.text}
                    fallback="#ffffff"
                    label={language.t("settings.interface.colors.text.title")}
                    onPick={(value) => {
                      setTextColor(value)
                      setLook("text", getTextColor())
                    }}
                  />
                  <Button
                    appearance="outline"
                    size="small"
                    data-action="settings-interface-text"
                    disabled={!look.text}
                    onClick={() => {
                      setTextColor("")
                      setLook("text", getTextColor())
                    }}
                  >
                    {language.t("settings.interface.colors.theme")}
                  </Button>
                </div>
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.interface.colors.accent.title")}
              description={language.t("settings.interface.colors.accent.description")}
            >
              <div class="flex flex-col items-end gap-2">
                <Swatches
                  colors={vivid}
                  value={look.accent}
                  onPick={(value) => {
                    setAccentColor(value)
                    setLook("accent", getAccentColor())
                  }}
                />
                <div class="flex items-center gap-2">
                  <ColorInput
                    value={look.accent}
                    fallback="#60a5fa"
                    label={language.t("settings.interface.colors.accent.title")}
                    onPick={(value) => {
                      setAccentColor(value)
                      setLook("accent", getAccentColor())
                    }}
                  />
                  <Button
                    appearance="outline"
                    size="small"
                    data-action="settings-interface-accent"
                    disabled={!look.accent}
                    onClick={() => {
                      setAccentColor("")
                      setLook("accent", getAccentColor())
                    }}
                  >
                    {language.t("settings.interface.colors.theme")}
                  </Button>
                </div>
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.interface.rainbow.title")}
              description={language.t("settings.interface.rainbow.description")}
            >
              <Select
                data-action="settings-interface-rainbow"
                options={rainbowOptions}
                current={look.rainbow}
                placement="bottom-end"
                gutter={6}
                value={(item) => item}
                label={(item) =>
                  language.t(
                    item === "text" ? "settings.interface.rainbow.text" : "settings.interface.rainbow.background",
                  )
                }
                onSelect={(item) => {
                  if (!item) return
                  setRainbow(item)
                  setLook("rainbow", getRainbow())
                }}
              />
            </SettingsRow>
          </SettingsList>
        </div>

        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.interface.boxes.title")}</h3>
          <SettingsList>
            <SettingsRow
              title={language.t("settings.interface.composer.title")}
              description={language.t("settings.interface.composer.description")}
            >
              <div class="flex flex-col items-end gap-2">
                <Swatches
                  colors={darks}
                  value={look.composer}
                  onPick={(value) => {
                    setComposerColor(value)
                    setLook("composer", getComposerColor())
                  }}
                />
                <div class="flex items-center gap-2">
                  <ColorInput
                    value={look.composer}
                    fallback="#1e1e1e"
                    label={language.t("settings.interface.composer.title")}
                    onPick={(value) => {
                      setComposerColor(value)
                      setLook("composer", getComposerColor())
                    }}
                  />
                  <Button
                    appearance="outline"
                    size="small"
                    data-action="settings-interface-composer"
                    disabled={!look.composer}
                    onClick={() => {
                      setComposerColor("")
                      setLook("composer", getComposerColor())
                    }}
                  >
                    {language.t("settings.interface.colors.theme")}
                  </Button>
                </div>
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.interface.composer.outline.title")}
              description={language.t("settings.interface.composer.outline.description")}
            >
              <div class="flex flex-col items-end gap-2">
                <Swatches
                  colors={vivid}
                  value={look.composerOutline}
                  onPick={(value) => {
                    setComposerBorder(value)
                    setLook("composerOutline", getComposerBorder())
                  }}
                />
                <div class="flex items-center gap-2">
                  <ColorInput
                    value={look.composerOutline}
                    fallback="#7c5cff"
                    label={language.t("settings.interface.composer.outline.title")}
                    onPick={(value) => {
                      setComposerBorder(value)
                      setLook("composerOutline", getComposerBorder())
                    }}
                  />
                  <Button
                    appearance="outline"
                    size="small"
                    data-action="settings-interface-composer-outline"
                    disabled={!look.composerOutline}
                    onClick={() => {
                      setComposerBorder("")
                      setLook("composerOutline", getComposerBorder())
                    }}
                  >
                    {language.t("settings.interface.none")}
                  </Button>
                </div>
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.interface.composer.outlineWidth.title")}
              description={language.t("settings.interface.composer.outlineWidth.description")}
            >
              <Pixels
                value={look.composerOutlineWidth}
                min={1}
                max={4}
                action="settings-interface-composer-outline-width"
                label={language.t("settings.interface.composer.outlineWidth.title")}
                onInput={(value) => {
                  setComposerOutlineWidth(value)
                  setLook("composerOutlineWidth", getComposerOutlineWidth())
                }}
              />
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.interface.composer.radius.title")}
              description={language.t("settings.interface.composer.radius.description")}
            >
              <Pixels
                value={look.composerRadius}
                min={0}
                max={32}
                action="settings-interface-composer-radius"
                label={language.t("settings.interface.composer.radius.title")}
                onInput={(value) => {
                  setComposerRadius(value)
                  setLook("composerRadius", getComposerRadius())
                }}
              />
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.interface.composer.opacity.title")}
              description={language.t("settings.interface.composer.opacity.description")}
            >
              <Percent
                value={look.composerOpacity}
                action="settings-interface-composer-opacity"
                label={language.t("settings.interface.composer.opacity.title")}
                onInput={(value) => {
                  setComposerOpacity(value)
                  setLook("composerOpacity", getComposerOpacity())
                }}
              />
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.interface.recovery.title")}
              description={language.t("settings.interface.recovery.description")}
            >
              <div class="flex flex-col items-end gap-2">
                <Swatches
                  colors={darks}
                  value={look.notice}
                  onPick={(value) => {
                    setRecoveryColor(value)
                    setLook("notice", getRecoveryColor())
                  }}
                />
                <div class="flex items-center gap-2">
                  <ColorInput
                    value={look.notice}
                    fallback="#4a1230"
                    label={language.t("settings.interface.recovery.title")}
                    onPick={(value) => {
                      setRecoveryColor(value)
                      setLook("notice", getRecoveryColor())
                    }}
                  />
                  <Button
                    appearance="outline"
                    size="small"
                    data-action="settings-interface-recovery"
                    disabled={!look.notice}
                    onClick={() => {
                      setRecoveryColor("")
                      setLook("notice", getRecoveryColor())
                    }}
                  >
                    {language.t("settings.interface.colors.theme")}
                  </Button>
                </div>
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.interface.recovery.opacity.title")}
              description={language.t("settings.interface.recovery.opacity.description")}
            >
              <Percent
                value={look.noticeOpacity}
                action="settings-interface-recovery-opacity"
                label={language.t("settings.interface.recovery.opacity.title")}
                onInput={(value) => {
                  setRecoveryOpacity(value)
                  setLook("noticeOpacity", getRecoveryOpacity())
                }}
              />
            </SettingsRow>
          </SettingsList>
        </div>

        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.interface.look.title")}</h3>
          <p class="text-12-regular text-text-weak">{language.t("settings.interface.look.description")}</p>
          <div class="flex flex-wrap items-center gap-2">
            <Button appearance="outline" size="small" data-action="settings-interface-look" onClick={() => exportLook()}>
              {language.t("settings.interface.look.export")}
            </Button>
            <Button appearance="outline" size="small" onClick={() => file?.click()}>
              {language.t("settings.interface.look.import")}
            </Button>
            <Button
              appearance="outline"
              size="small"
              onClick={() => {
                resetLook()
                syncLook()
              }}
            >
              {language.t("settings.interface.look.reset")}
            </Button>
          </div>
          <input
            ref={file}
            type="file"
            accept=".json,application/json"
            class="hidden"
            onChange={async (event) => {
              const picked = event.currentTarget.files?.[0]
              event.currentTarget.value = ""
              if (!picked) return
              const error = await importLook(picked)

              setNote(error)

              if (!error) syncLook()
            }}
          />
        </div>
      </div>
    </>
  )
}
