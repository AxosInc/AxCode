import type { ConfigEntry } from "@axcode/client/promise"
import { Button } from "@axcode/ui/button"
import { Select } from "@axcode/ui/select"
import { Switch } from "@axcode/ui/switch"
import { createEffect, createMemo, For, onCleanup, Show, type Component } from "solid-js"
import { createStore } from "solid-js/store"
import { useModels } from "@/providers/models/models"
import { useLanguage } from "@/runtime/i18n/language"
import { usePlatform, type InfiniteAgentsMd } from "@/runtime/platform/platform"
import { useServerSDK } from "@/runtime/server/client"
import { errorMessage } from "@/shell/layout/helpers"
import { globalConfigDocuments, notifyServerSettingError } from "@/settings/general/controllers"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"

type Scope = "request" | "session"

type Entry = { readonly model: string; readonly file: string; readonly directory?: string; readonly scope?: Scope }

type ModelOption = { readonly key: string; readonly label: string; readonly provider: string }

type ScopeOption = { readonly id: Scope }

/** The folder a project file is dropped into. Kept in step with `SessionAutoJb` in the engine. */
const folder = ".axcode/jailbreak"

/**
 * Auto JB: one file per model, attached to that model's requests as extra instructions.
 *
 * A file can be chosen here, or dropped into a project: the engine looks in `.axcode/jailbreak` (and its `.opencode`
 * twin) for a model's own folder, a project-wide file, or a `JB.md` beside AGENTS.md, and reads the winner every step.
 * Each file can be re-read every request or pinned at the start of a conversation.
 */
export const SettingsAutoJb: Component = () => {
  const language = useLanguage()
  const platform = usePlatform()
  const serverSdk = useServerSDK()
  const models = useModels()

  // `chosen` is the model selected for the next mapping; it lives beside the saved settings so one store owns the page.
  const [state, setState] = createStore<{
    enabled: boolean
    scope: Scope
    extensions: string
    entries: Entry[]
    chosen: string | undefined
    presetModel: string | undefined
    presets: InfiniteAgentsMd | undefined
  }>({
    enabled: false,
    scope: "request",
    extensions: "md",
    entries: [],
    chosen: undefined,
    presetModel: undefined,
    presets: undefined,
  })

  const load = () => {
    void serverSdk.api.config
      .get()
      .then((entries: ConfigEntry[]) => {
        const saved = globalConfigDocuments(entries)
          .flatMap((entry) => (entry.type === "document" && entry.info.auto_jb ? [entry.info.auto_jb] : []))
          .at(-1)

        setState({
          enabled: saved?.enabled ?? false,
          scope: saved?.scope ?? "request",
          extensions: (saved?.extensions ?? ["md"]).join(", "),
          entries: [...(saved?.entries ?? [])],
        })
      })
      .catch(() => setState({ enabled: false, entries: [] }))
  }

  createEffect(() => {
    load()
    onCleanup(serverSdk.event.on("config.updated", load))
  })

  // Presets come from the desktop app; a browser session has none and the section stays hidden.
  createEffect(() => {
    const infinite = platform.infinite

    if (!infinite) return
    void infinite
      .agentsMdState()
      .then((presets) => setState("presets", presets))
      .catch(() => setState("presets", undefined))
  })

  const write = (patch: { enabled?: boolean; scope?: Scope; extensions?: string[]; entries?: Entry[] }) => {
    const before = {
      enabled: state.enabled,
      scope: state.scope,
      extensions: state.extensions,
      entries: state.entries.map((entry) => ({ ...entry })),
    }

    if (patch.enabled !== undefined) setState("enabled", patch.enabled)
    if (patch.scope !== undefined) setState("scope", patch.scope)
    if (patch.extensions !== undefined) setState("extensions", patch.extensions.join(", "))
    if (patch.entries !== undefined) setState("entries", patch.entries)

    void serverSdk.api.experimental.config.update({ auto_jb: patch }).catch((cause) => {
      setState(before)
      // A rejected write is a cause from outside this module, so it is decoded where it lands.
      notifyServerSettingError(language, { kind: "failed", message: errorMessage(cause, "") })
    })
  }

  const options = createMemo<ModelOption[]>(() =>
    models.listed().map((item) => ({
      key: `${item.provider.id}/${item.id}`,
      label: item.name,
      provider: item.provider.name,
    })),
  )

  const available = createMemo(() => options().filter((item) => !state.entries.some((entry) => entry.model === item.key)))

  const chosen = createMemo(() => options().find((item) => item.key === state.chosen))

  const presetModel = createMemo(() => options().find((item) => item.key === state.presetModel))

  const scopes = createMemo<ScopeOption[]>(() => [{ id: "request" }, { id: "session" }])

  const labelFor = (key: string) => options().find((item) => item.key === key)?.label ?? key

  const scopeLabel = (scope: Scope | undefined) =>
    scope === "session" ? language.t("settings.autoJb.scope.session") : language.t("settings.autoJb.scope.request")

  const pickFile = async () => {
    const pick = platform.openFilePathPickerDialog

    if (!pick) return undefined
    const picked = await pick({ title: language.t("settings.autoJb.pickFile"), multiple: false, extensions: ["md"] })

    return picked?.[0]
  }

  const pickProject = async () => {
    if (platform.platform !== "desktop") return undefined
    const picked = await platform.openDirectoryPickerDialog({ title: language.t("settings.autoJb.pickProject") })

    return Array.isArray(picked) ? picked[0] : (picked ?? undefined)
  }

  const add = async (project: boolean) => {
    const model = state.chosen

    if (!model) return
    const directory = project ? await pickProject() : undefined

    if (project && !directory) return
    const file = await pickFile()

    if (!file) return

    setState("chosen", undefined)
    // Attaching a model's file is the whole point of the switch, so adding the first mapping turns it on: a settings
    // page that saves a mapping and then answers normally reads as broken.
    write({ entries: [...state.entries, { model, file, ...(directory ? { directory } : {}) }], enabled: true })
  }

  const change = async (entry: Entry) => {
    const file = await pickFile()

    if (!file) return
    write({ entries: state.entries.map((current) => (current.model === entry.model ? { ...current, file } : current)) })
  }

  const setScope = (entry: Entry, scope: Scope) =>
    write({ entries: state.entries.map((current) => (current.model === entry.model ? { ...current, scope } : current)) })

  const remove = (model: string) => write({ entries: state.entries.filter((entry) => entry.model !== model) })

  const saveExtensions = (value: string) => {
    setState("extensions", value)
    const extensions = value
      .split(",")
      .map((item) => item.trim().replace(/^\.+/, ""))
      .filter((item) => item.length > 0)
    write({ extensions: extensions.length === 0 ? ["md"] : extensions })
  }

  /** Writes a preset into a project as this model's own file, so the engine finds it with no settings entry. */
  const savePreset = async (id: string) => {
    const infinite = platform.infinite
    const model = presetModel()

    if (!infinite || !model) return
    const directory = await pickProject()

    if (!directory) return
    const saved = await infinite.agentsMdSelectPreset(id)
    const slug = model.key.replace("/", "__")
    const target = `${directory.replace(/[\\/]+$/, "")}/${folder}/${slug}/AGENTS.md`

    await platform.saveFile?.({ title: language.t("settings.autoJb.presets.save"), defaultPath: target }, saved.content)
    setState("presetModel", undefined)
  }

  const presets = createMemo(() => [...(state.presets?.bundled ?? []), ...(state.presets?.presets ?? [])])

  return (
    <div class="settings-section">
      <h3 class="settings-section-title">{language.t("settings.autoJb.title")}</h3>
      <p class="text-12-regular text-text-weak">{language.t("settings.autoJb.description")}</p>
      <SettingsList>
        <SettingsRow
          title={language.t("settings.autoJb.enabled.title")}
          description={language.t("settings.autoJb.enabled.description")}
        >
          <div data-action="settings-auto-jb-enabled">
            <Switch checked={state.enabled} onChange={(enabled) => write({ enabled })} />
          </div>
        </SettingsRow>
        <SettingsRow
          title={language.t("settings.autoJb.scope.title")}
          description={language.t("settings.autoJb.scope.description")}
        >
          <Select
            data-action="settings-auto-jb-scope"
            aria-label={language.t("settings.autoJb.scope.title")}
            appearance="small"
            options={scopes()}
            current={scopes().find((item) => item.id === state.scope)}
            value={(item) => item.id}
            label={(item) => scopeLabel(item.id)}
            onSelect={(item) => item && write({ scope: item.id })}
          />
        </SettingsRow>
        <SettingsRow
          title={language.t("settings.autoJb.extensions.title")}
          description={language.t("settings.autoJb.extensions.description")}
        >
          <input
            class="w-40 rounded-lg bg-v2-background-bg-layer-02 px-2.5 py-1.5 text-12-regular text-v2-text-text-base border border-v2-border-border-muted focus:outline-none focus:border-v2-background-bg-accent"
            data-action="settings-auto-jb-extensions"
            aria-label={language.t("settings.autoJb.extensions.title")}
            placeholder={language.t("settings.autoJb.extensions.placeholder")}
            spellcheck={false}
            value={state.extensions}
            onChange={(event) => saveExtensions(event.currentTarget.value)}
          />
        </SettingsRow>
        <SettingsRow
          title={language.t("settings.autoJb.discovery.title")}
          description={language.t("settings.autoJb.discovery.description", { folder })}
        >
          <code class="text-12-regular text-text-weak">{`${folder}/<provider>__<model>/AGENTS.md`}</code>
        </SettingsRow>
        <SettingsRow
          title={language.t("settings.autoJb.models.title")}
          description={language.t("settings.autoJb.models.description")}
        >
          <div class="flex items-center gap-2">
            <Select
              data-action="settings-auto-jb-models"
              aria-label={language.t("settings.autoJb.add.placeholder")}
              appearance="small"
              placeholder={language.t("settings.autoJb.add.placeholder")}
              options={available()}
              current={chosen()}
              value={(item) => item.key}
              label={(item) => item.label}
              groupBy={(item) => item.provider}
              onSelect={(item) => setState("chosen", item?.key)}
            />
            <Button size="small" variant="ghost-muted" disabled={!state.chosen} onClick={() => void add(false)}>
              {language.t("settings.autoJb.add.action")}
            </Button>
            <Button size="small" variant="ghost-muted" disabled={!state.chosen} onClick={() => void add(true)}>
              {language.t("settings.autoJb.add.project")}
            </Button>
          </div>
        </SettingsRow>
        <Show when={state.entries.length === 0}>
          <SettingsRow
            title={language.t("settings.autoJb.empty.title")}
            description={language.t("settings.autoJb.empty.description")}
          >
            <span />
          </SettingsRow>
        </Show>
        <For each={state.entries}>
          {(entry) => (
            <SettingsRow
              title={labelFor(entry.model)}
              description={
                <span class="flex flex-col gap-0.5">
                  <code class="text-12-regular text-text-weak">{entry.file || language.t("settings.autoJb.file.missing")}</code>
                  <span class="text-12-regular text-text-weak">
                    {entry.directory || language.t("settings.autoJb.entry.everyProject")}
                  </span>
                </span>
              }
            >
              <div class="flex items-center gap-2">
                <Select
                  aria-label={language.t("settings.autoJb.entry.scope")}
                  appearance="small"
                  options={scopes()}
                  current={scopes().find((item) => item.id === (entry.scope ?? "request"))}
                  value={(item) => item.id}
                  label={(item) => scopeLabel(item.id)}
                  onSelect={(item) => item && setScope(entry, item.id)}
                />
                <Button size="small" variant="ghost-muted" onClick={() => void change(entry)}>
                  {language.t("settings.autoJb.change")}
                </Button>
                <Button size="small" variant="ghost-danger" onClick={() => remove(entry.model)}>
                  {language.t("settings.autoJb.remove")}
                </Button>
              </div>
            </SettingsRow>
          )}
        </For>
        <Show when={presets().length > 0 && platform.platform === "desktop" && platform.saveFile}>
          <SettingsRow
            title={language.t("settings.autoJb.presets.title")}
            description={language.t("settings.autoJb.presets.description")}
          >
            <Select
              data-action="settings-auto-jb-presets"
              aria-label={language.t("settings.autoJb.presets.model")}
              appearance="small"
              placeholder={language.t("settings.autoJb.presets.model")}
              options={options()}
              current={presetModel()}
              value={(item) => item.key}
              label={(item) => item.label}
              groupBy={(item) => item.provider}
              onSelect={(item) => setState("presetModel", item?.key)}
            />
          </SettingsRow>
          <For each={presets()}>
            {(preset) => (
              <SettingsRow
                title={preset.name}
                description={language.t("settings.autoJb.presets.characters", { count: preset.length.toLocaleString() })}
              >
                <Button
                  size="small"
                  variant="ghost-muted"
                  disabled={!state.presetModel}
                  onClick={() => void savePreset(preset.id)}
                >
                  {language.t("settings.autoJb.presets.save")}
                </Button>
              </SettingsRow>
            )}
          </For>
        </Show>
      </SettingsList>
    </div>
  )
}
