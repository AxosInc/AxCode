import { createEffect, createMemo, createSignal, For, onMount, Show, type Component } from "solid-js"
import { Switch } from "@axcode/ui/switch"
import { useLanguage } from "@/runtime/i18n/language"
import { useSettings } from "@/settings/model"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"
import {
  DEFAULT_EFFECTS,
  DEFAULT_WEATHER,
  HUD_WIDGETS,
  LIMITS,
  PARTICLE_MODES,
  PRESET_IDS,
  SNAP,
  type HudWidget,
  type ParticleMode,
  type PresetID,
} from "@/ambience/contract"
import { addLayer, addProp, EMPTY_SCENE, exportScene, removeLayer, removeProp, type SceneDoc } from "@/ambience/scene/layers"
import { SCENE_PRESETS } from "@/ambience/scene/scene"
import { createSceneController, sceneEditing, setSceneEditing } from "@/ambience/scene/controller"
import { applied, busy, failed, IDLE, transition } from "./machine"
import "@/settings/settings.css"
import "./ambience.css"

const ScenePage: Component<{ scene: () => SceneDoc; commit: (next: SceneDoc) => void }> = (props) => {
  const language = useLanguage()

  return (
    <>
      <SettingsList>
        <SettingsRow
          title={language.t("settings.ambience.scene.edit.title")}
          description={language.t("settings.ambience.scene.edit.description")}
        >
          <div data-action="settings-ambience-scene-edit">
            <Switch checked={sceneEditing()} onChange={setSceneEditing} />
          </div>
        </SettingsRow>
      </SettingsList>

      <div class="ambience-scene-actions">
        <For each={SCENE_PRESETS}>
          {(preset) => (
            <button type="button" class="ambience-chip" onClick={() => props.commit(preset.scene)}>
              {preset.name}
            </button>
          )}
        </For>
        <button
          type="button"
          class="ambience-chip"
          onClick={() =>
            props.commit(
              addLayer(props.scene(), {
                id: `stars-${props.scene().layers.length}`,
                kind: "particles",
                z: 0,
                opacity: 0.8,
                depth: 0.3,
                blur: 0,
                locked: false,
                visible: true,
              }),
            )
          }
        >
          {language.t("settings.ambience.scene.addStars")}
        </button>
        <button
          type="button"
          class="ambience-chip"
          onClick={() =>
            props.commit(
              addLayer(props.scene(), {
                id: `wash-${props.scene().layers.length}`,
                kind: "scene",
                z: 0,
                opacity: 0.9,
                depth: 0.1,
                blur: 0,
                locked: false,
                visible: true,
              }),
            )
          }
        >
          {language.t("settings.ambience.scene.addWash")}
        </button>
        <button
          type="button"
          class="ambience-chip"
          onClick={() =>
            props.commit(
              addProp(props.scene(), {
                id: `glyph-${props.scene().props.length}`,
                kind: "sticker",
                x: 0.2,
                y: 0.2,
                size: 56,
                rotation: 0,
                z: 0,
                locked: false,
                text: "✦",
              }),
            )
          }
        >
          {language.t("settings.ambience.scene.addProp")}
        </button>
        <button type="button" class="ambience-chip" onClick={() => props.commit(EMPTY_SCENE)}>
          {language.t("settings.ambience.scene.clear")}
        </button>
      </div>

      <SettingsList>
        <For each={props.scene().layers}>
          {(entry) => (
            <SettingsRow
              title={`${language.t("settings.ambience.scene.layer")} · ${entry.kind}`}
              description={language.t("settings.ambience.scene.layerDescription", { id: entry.id })}
            >
              <div class="ambience-row-actions">
                <input
                  type="range"
                  min="0"
                  max="1"
                  step="0.05"
                  value={entry.opacity}
                  aria-label={language.t("settings.ambience.scene.opacity")}
                  onInput={(event) =>
                    props.commit({
                      ...props.scene(),
                      layers: props.scene().layers.map((candidate) =>
                        candidate.id === entry.id ? { ...candidate, opacity: Number(event.currentTarget.value) } : candidate,
                      ),
                    })
                  }
                />
                <button
                  type="button"
                  class="ambience-chip"
                  onClick={() => props.commit(removeLayer(props.scene(), entry.id))}
                >
                  {language.t("settings.ambience.scene.remove")}
                </button>
              </div>
            </SettingsRow>
          )}
        </For>
        <For each={props.scene().props}>
          {(entry) => (
            <SettingsRow
              title={`${language.t("settings.ambience.scene.prop")} · ${entry.kind}`}
              description={language.t("settings.ambience.scene.propDescription", { id: entry.id })}
            >
              <button
                type="button"
                class="ambience-chip"
                onClick={() => props.commit(removeProp(props.scene(), entry.id))}
              >
                {language.t("settings.ambience.scene.remove")}
              </button>
            </SettingsRow>
          )}
        </For>
      </SettingsList>

      <div class="ambience-scene-actions">
        <For each={SNAP}>
          {(grid) => (
            <button
              type="button"
              class="ambience-chip"
              aria-pressed={props.scene().snap === grid}
              onClick={() => props.commit({ ...props.scene(), snap: grid })}
            >
              {language.t("settings.ambience.scene.snap", { grid: String(grid) })}
            </button>
          )}
        </For>
      </div>

      <div class="ambience-scene-actions">
        <For each={HUD_WIDGETS}>
          {(widget: HudWidget) => (
            <button
              type="button"
              class="ambience-chip"
              aria-pressed={props.scene().hud.includes(widget)}
              onClick={() =>
                props.commit({
                  ...props.scene(),
                  hud: props.scene().hud.includes(widget)
                    ? props.scene().hud.filter((entry) => entry !== widget)
                    : [...props.scene().hud, widget],
                })
              }
            >
              {language.t(`settings.ambience.scene.hud.${widget}`)}
            </button>
          )}
        </For>
      </div>
    </>
  )
}

export const SettingsAmbience: Component = () => {
  const language = useLanguage()
  const settings = useSettings()
  const scene = createSceneController()
  const [state, setState] = createSignal(IDLE)

  onMount(() => {
    setSceneEditing(false)
  })

  const weather = createMemo(() => settings.ambience.weather())
  const effects = createMemo(() => settings.ambience.effects())

  const read = async (file: File | undefined) => {
    setState(transition(state(), { type: "start" }))
    const text = file ? await file.text().catch(() => undefined) : undefined
    setState((current) => transition(current, { type: "loaded", text }))
  }

  // A decoded document is applied straight to the scene, and the machine goes back to idle so the page does not keep
  // a stale "imported" line around.
  createEffect(() => {
    const next = applied(state())

    if (!next) return
    scene.commit(next)
    setState((current) => transition(current, { type: "reset" }))
  })

  const download = () => {
    const blob = new Blob([exportScene(scene.scene())], { type: "application/json" })
    const url = URL.createObjectURL(blob)
    const anchor = document.createElement("a")
    anchor.href = url
    anchor.download = "axcode-scene.json"
    anchor.click()
    URL.revokeObjectURL(url)
  }

  return (
    <>
      <div class="settings-tab-header">
        <div class="settings-tab-header-row">
          <div class="flex flex-col gap-1">
            <h2 class="settings-tab-title">{language.t("settings.tab.ambience")}</h2>
            <span class="text-11-regular text-v2-text-text-muted">
              {language.t("settings.ambience.description")}
            </span>
          </div>
        </div>
      </div>

      <div class="settings-tab-body settings-tab-body--sectioned">
        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.ambience.section.general")}</h3>
          <SettingsList>
            <SettingsRow
              title={language.t("settings.ambience.enabled.title")}
              description={language.t("settings.ambience.enabled.description")}
            >
              <div data-action="settings-ambience-enabled">
                <Switch checked={settings.ambience.enabled()} onChange={(value) => settings.ambience.setEnabled(value)} />
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.ambience.calm.title")}
              description={language.t("settings.ambience.calm.description")}
            >
              <div data-action="settings-ambience-calm">
                <Switch checked={settings.ambience.calm()} onChange={(value) => settings.ambience.setCalm(value)} />
              </div>
            </SettingsRow>
          </SettingsList>
        </div>

        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.ambience.section.presets")}</h3>
          <div class="ambience-scene-actions">
            <For each={PRESET_IDS}>
              {(id: PresetID) => (
                <button
                  type="button"
                  class="ambience-chip"
                  aria-pressed={settings.ambience.preset() === id}
                  onClick={() => settings.ambience.applyPreset(id)}
                >
                  {language.t(`settings.ambience.preset.${id}`)}
                </button>
              )}
            </For>
          </div>
        </div>

        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.ambience.section.particles")}</h3>
          <div class="ambience-scene-actions">
            <For each={PARTICLE_MODES}>
              {(mode: ParticleMode) => (
                <button
                  type="button"
                  class="ambience-chip"
                  aria-pressed={weather().mode === mode}
                  onClick={() => settings.ambience.setWeather({ mode })}
                >
                  {language.t(`settings.ambience.mode.${mode}`)}
                </button>
              )}
            </For>
          </div>

          <SettingsList>
            <Dial
              title={language.t("settings.ambience.size.title")}
              action="settings-ambience-size"
              description={language.t("settings.ambience.size.description")}
              value={weather().size}
              min={0.5}
              max={6}
              step={0.1}
              onChange={(size) => settings.ambience.setWeather({ size })}
            />
            <Dial
              title={language.t("settings.ambience.density.title")}
              action="settings-ambience-density"
              description={language.t("settings.ambience.density.description")}
              value={weather().density}
              min={0}
              max={12}
              step={0.2}
              onChange={(density) => settings.ambience.setWeather({ density })}
            />
            <Dial
              title={language.t("settings.ambience.speed.title")}
              action="settings-ambience-speed"
              description={language.t("settings.ambience.speed.description")}
              value={weather().speed}
              min={4}
              max={640}
              step={2}
              onChange={(speed) => settings.ambience.setWeather({ speed })}
            />
            <Dial
              title={language.t("settings.ambience.wind.title")}
              action="settings-ambience-wind"
              description={language.t("settings.ambience.wind.description")}
              value={weather().wind}
              min={-320}
              max={320}
              step={4}
              onChange={(wind) => settings.ambience.setWeather({ wind })}
            />
            <Dial
              title={language.t("settings.ambience.band.title")}
              action="settings-ambience-band"
              description={language.t("settings.ambience.band.description")}
              value={weather().band}
              min={LIMITS.band[0]}
              max={LIMITS.band[1]}
              step={5}
              onChange={(band) => settings.ambience.setWeather({ band })}
            />
            <Dial
              title={language.t("settings.ambience.buildup.title")}
              action="settings-ambience-buildup"
              description={language.t("settings.ambience.buildup.description")}
              value={weather().buildup}
              min={LIMITS.buildup[0]}
              max={LIMITS.buildup[1]}
              step={1}
              onChange={(buildup) => settings.ambience.setWeather({ buildup })}
            />
            <Dial
              title={language.t("settings.ambience.gust.title")}
              action="settings-ambience-gust"
              description={language.t("settings.ambience.gust.description")}
              value={weather().gust}
              min={0}
              max={200}
              step={4}
              onChange={(gust) => settings.ambience.setWeather({ gust })}
            />
            <Dial
              title={language.t("settings.ambience.cursor.title")}
              action="settings-ambience-cursor"
              description={language.t("settings.ambience.cursor.description")}
              value={weather().cursor}
              min={0}
              max={240}
              step={4}
              onChange={(cursor) => settings.ambience.setWeather({ cursor })}
            />
            <SettingsRow
              title={language.t("settings.ambience.cursorMode.title")}
              description={language.t("settings.ambience.cursorMode.description")}
            >
              <div class="ambience-scene-actions" data-action="settings-ambience-cursor-mode">
                <For each={["repel", "attract"] as const}>
                  {(mode) => (
                    <button
                      type="button"
                      class="ambience-chip"
                      aria-pressed={weather().cursorMode === mode}
                      onClick={() => settings.ambience.setWeather({ cursorMode: mode })}
                    >
                      {language.t(`settings.ambience.cursorMode.${mode}`)}
                    </button>
                  )}
                </For>
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.ambience.collapse.title")}
              description={language.t("settings.ambience.collapse.description")}
            >
              <div data-action="settings-ambience-collapse">
                <Switch
                  checked={weather().collapseOnFocus}
                  onChange={(collapseOnFocus) => settings.ambience.setWeather({ collapseOnFocus })}
                />
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.ambience.lightning.title")}
              description={language.t("settings.ambience.lightning.description")}
            >
              <div data-action="settings-ambience-lightning">
                <Switch
                  checked={weather().lightning}
                  onChange={(lightning) => settings.ambience.setWeather({ lightning })}
                />
              </div>
            </SettingsRow>
          </SettingsList>
        </div>

        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.ambience.section.effects")}</h3>
          <SettingsList>
            <SettingsRow
              title={language.t("settings.ambience.ripples.title")}
              description={language.t("settings.ambience.ripples.description")}
            >
              <div data-action="settings-ambience-ripples">
                <Switch checked={effects().ripples} onChange={(ripples) => settings.ambience.setEffects({ ripples })} />
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.ambience.glow.title")}
              description={language.t("settings.ambience.glow.description")}
            >
              <div data-action="settings-ambience-glow">
                <Switch checked={effects().glow} onChange={(glow) => settings.ambience.setEffects({ glow })} />
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.ambience.bursts.title")}
              description={language.t("settings.ambience.bursts.description")}
            >
              <div data-action="settings-ambience-bursts">
                <Switch checked={effects().bursts} onChange={(bursts) => settings.ambience.setEffects({ bursts })} />
              </div>
            </SettingsRow>
            <Dial
              title={language.t("settings.ambience.glass.title")}
              action="settings-ambience-glass"
              description={language.t("settings.ambience.glass.description")}
              value={effects().glass}
              min={0}
              max={1}
              step={0.05}
              onChange={(glass) => settings.ambience.setEffects({ glass })}
            />
            <Dial
              title={language.t("settings.ambience.blur.title")}
              action="settings-ambience-blur"
              description={language.t("settings.ambience.blur.description")}
              value={effects().blur}
              min={0}
              max={40}
              step={1}
              onChange={(blur) => settings.ambience.setEffects({ blur })}
            />
            <Dial
              title={language.t("settings.ambience.accent.title")}
              action="settings-ambience-accent"
              description={language.t("settings.ambience.accent.description")}
              value={effects().accent}
              min={0}
              max={1}
              step={0.05}
              onChange={(accent) => settings.ambience.setEffects({ accent })}
            />
            <SettingsRow
              title={language.t("settings.ambience.effectsReset.title")}
              description={language.t("settings.ambience.effectsReset.description")}
            >
              <button
                type="button"
                class="ambience-chip"
                data-action="settings-ambience-effects-reset"
                onClick={() => settings.ambience.setEffects(DEFAULT_EFFECTS)}
              >
                {language.t("settings.ambience.effectsReset.action")}
              </button>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.ambience.weatherReset.title")}
              description={language.t("settings.ambience.weatherReset.description")}
            >
              <button
                type="button"
                class="ambience-chip"
                data-action="settings-ambience-weather-reset"
                onClick={() => settings.ambience.setWeather(DEFAULT_WEATHER)}
              >
                {language.t("settings.ambience.weatherReset.action")}
              </button>
            </SettingsRow>
          </SettingsList>
        </div>

        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.ambience.section.scene")}</h3>
          <ScenePage scene={scene.scene} commit={scene.commit} />
          <div class="ambience-scene-actions">
            <button type="button" class="ambience-chip" onClick={download}>
              {language.t("settings.ambience.scene.export")}
            </button>
            <label class="ambience-chip">
              {language.t("settings.ambience.scene.import")}
              <input
                type="file"
                accept="application/json"
                class="ambience-file"
                onChange={(event) => {
                  void read(event.currentTarget.files?.[0])
                  event.currentTarget.value = ""
                }}
              />
            </label>
            <button type="button" class="ambience-chip" onClick={scene.reset}>
              {language.t("settings.ambience.scene.reset")}
            </button>
          </div>
          <Show when={busy(state())}>
            <p class="ambience-hint">{language.t("settings.ambience.scene.importing")}</p>
          </Show>
          <Show when={failed(state())}>
            <p class="ambience-hint ambience-hint-error">{language.t("settings.ambience.scene.importFailed")}</p>
          </Show>
        </div>
      </div>
    </>
  )
}

interface DialProps {
  title: string
  description: string
  action: string
  value: number
  min: number
  max: number
  step: number
  onChange: (value: number) => void
}

const Dial: Component<DialProps> = (props) => (
  <SettingsRow title={props.title} description={props.description}>
    <div class="ambience-dial">
      <input
        type="range"
        min={props.min}
        max={props.max}
        step={props.step}
        value={props.value}
        data-action={props.action}
        aria-label={props.title}
        onInput={(event) => props.onChange(Number(event.currentTarget.value))}
      />
      <span class="ambience-dial-value">{Math.round(props.value * 100) / 100}</span>
    </div>
  </SettingsRow>
)
