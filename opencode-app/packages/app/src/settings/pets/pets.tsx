import { createMemo, createSignal, For, onCleanup, onMount, Show, type Component } from "solid-js"
import { Switch } from "@axcode/ui/switch"
import { useLanguage } from "@/runtime/i18n/language"
import { useSettings } from "@/settings/model"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"
import { DEFAULT_PETS, PET_LIMIT, PET_SPEED_LIMIT, toggleChosen } from "@/ambience/contract"
import { cellColor, PETS, pet, skin } from "@/ambience/pets/roster"
import { previewing, STILL, transition } from "./machine"
import "@/settings/settings.css"
import "@/settings/ambience/ambience.css"
import "./pets.css"

export const SettingsPets: Component = () => {
  const language = useLanguage()
  const settings = useSettings()
  const [preview, setPreview] = createSignal(STILL)

  const tuning = createMemo(() => settings.pets.tuning())
  const skins = createMemo(() => settings.pets.skins())
  const active = createMemo(() => new Set<string>(tuning().chosen))
  const full = createMemo(() => tuning().chosen.length >= PET_LIMIT.max)

  onMount(() => {
    const timer = setInterval(() => setPreview((current) => transition(current, { type: "tick", dt: 0.1 })), 100)
    onCleanup(() => clearInterval(timer))
  })

  return (
    <>
      <div class="settings-tab-header">
        <div class="settings-tab-header-row">
          <div class="flex flex-col gap-1">
            <h2 class="settings-tab-title">{language.t("settings.tab.pets")}</h2>
            <span class="text-11-regular text-v2-text-text-muted">{language.t("settings.pets.description")}</span>
          </div>
        </div>
      </div>

      <div class="settings-tab-body settings-tab-body--sectioned">
        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.pets.section.general")}</h3>
          <SettingsList>
            <SettingsRow
              title={language.t("settings.pets.enabled.title")}
              description={language.t("settings.pets.enabled.description")}
            >
              <div data-action="settings-pets-enabled">
                <Switch checked={tuning().enabled} onChange={(enabled) => settings.pets.set({ enabled })} />
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.pets.count.title")}
              description={language.t("settings.pets.count.description")}
            >
              <span class="ambience-dial-value">
                {tuning().chosen.length} / {PET_LIMIT.max}
              </span>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.pets.speed.title")}
              description={language.t("settings.pets.speed.description")}
            >
              <div class="ambience-dial">
                <input
                  type="range"
                  min={PET_SPEED_LIMIT[0]}
                  max={PET_SPEED_LIMIT[1]}
                  step={0.25}
                  value={tuning().speed}
                  data-action="settings-pets-speed"
                  aria-label={language.t("settings.pets.speed.title")}
                  onInput={(event) => settings.pets.set({ speed: Number(event.currentTarget.value) })}
                />
                <span class="ambience-dial-value">{tuning().speed}×</span>
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.pets.roaming.title")}
              description={language.t("settings.pets.roaming.description")}
            >
              <div data-action="settings-pets-roaming">
                <Switch checked={tuning().roaming} onChange={(roaming) => settings.pets.set({ roaming })} />
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.pets.reactions.title")}
              description={language.t("settings.pets.reactions.description")}
            >
              <div data-action="settings-pets-reactions">
                <Switch checked={tuning().reactions} onChange={(reactions) => settings.pets.set({ reactions })} />
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.pets.muted.title")}
              description={language.t("settings.pets.muted.description")}
            >
              <div data-action="settings-pets-muted">
                <Switch checked={tuning().muted} onChange={(muted) => settings.pets.set({ muted })} />
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.pets.reset.title")}
              description={language.t("settings.pets.reset.description")}
            >
              <button
                type="button"
                class="ambience-chip"
                data-action="settings-pets-reset"
                onClick={() => settings.pets.set(DEFAULT_PETS)}
              >
                {language.t("settings.pets.reset.action")}
              </button>
            </SettingsRow>
          </SettingsList>
        </div>

        <div class="settings-section">
          <h3 class="settings-section-title">{language.t("settings.pets.section.roster")}</h3>
          <Show when={full()}>
            <p class="pets-limit">{language.t("settings.pets.full")}</p>
          </Show>
          <div class="pets-roster">
            <For each={PETS}>
              {(entry) => {
                const choice = () => skin(entry.id, skins()[entry.id])
                const playing = () => previewing(preview()) === entry.id
                const on = () => active().has(entry.id)
                const locked = () => full() && !on()
                const toggle = () => settings.pets.set({ chosen: [...toggleChosen(tuning(), entry.id)] })

                return (
                  <button
                    type="button"
                    class="pets-card"
                    data-active={on() ? "true" : undefined}
                    data-preview={playing() ? "true" : undefined}
                    aria-pressed={on()}
                    aria-disabled={locked() ? "true" : undefined}
                    aria-label={language.t(on() ? "settings.pets.unpick" : "settings.pets.pick", { name: entry.name })}
                    onPointerEnter={() => setPreview((current) => transition(current, { type: "preview", id: entry.id }))}
                    onFocus={() => setPreview((current) => transition(current, { type: "preview", id: entry.id }))}
                    onClick={() => {
                      if (locked()) return
                      toggle()
                    }}
                  >
                    <PetGlyph id={entry.id} />
                    <span>{entry.name}</span>
                    <span class="pets-skins">
                      <For each={pet(entry.id).skins}>
                        {(candidate) => (
                          <span
                            role="button"
                            tabindex="0"
                            class="pets-skin"
                            aria-pressed={choice().id === candidate.id}
                            aria-label={candidate.name}
                            style={{ background: candidate.body, "border-color": candidate.accent }}
                            onClick={(event) => {
                              event.stopPropagation()
                              settings.pets.setSkin(entry.id, candidate.id)
                            }}
                            onKeyDown={(event) => {
                              if (event.key !== "Enter" && event.key !== " ") return
                              event.preventDefault()
                              event.stopPropagation()
                              settings.pets.setSkin(entry.id, candidate.id)
                            }}
                          />
                        )}
                      </For>
                    </span>
                  </button>
                )
              }}
            </For>
          </div>
        </div>
      </div>
    </>
  )
}

/** One companion, drawn from the same grid and skin the overlay uses, so the page never shows a different pet. */
function PetGlyph(props: { id: (typeof PETS)[number]["id"] }) {
  const settings = useSettings()
  const sprite = pet(props.id)
  const colors = () => skin(props.id, settings.pets.skins()[props.id])
  const columns = sprite.grid[0]?.length ?? 1

  return (
    <svg
      viewBox={`0 0 ${columns} ${sprite.grid.length}`}
      width={sprite.width * 2}
      height={(sprite.width * 2 * sprite.grid.length) / columns}
      aria-hidden="true"
    >
      <For each={sprite.grid}>
        {(row, y) => (
          <For each={row.split("")}>
            {(cell, x) => (
              <Show when={cell !== "."}>
                <rect x={x()} y={y()} width={1} height={1} fill={cellColor(cell, colors())} />
              </Show>
            )}
          </For>
        )}
      </For>
    </svg>
  )
}
