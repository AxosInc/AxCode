import { Button } from "@axcode/ui/button"
import { useDialog } from "@axcode/ui/context/dialog"
import { useFilteredList } from "@axcode/ui/hooks"
import { Icon } from "@axcode/ui/icon"
import { Slash } from "@axcode/ui/slash"
import { Switch } from "@axcode/ui/switch"
import {
  batch,
  type Component,
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  onCleanup,
  onMount,
  Show,
  untrack,
} from "solid-js"

import { Schema } from "effect"
import { Persistence } from "@/runtime/persistence/schema"
import { useLanguage } from "@/runtime/i18n/language"
import { usePlatform } from "@/runtime/platform/platform"
import { isFreeModel, useModels } from "@/providers/models/models"
import { useServer } from "@/runtime/server/current"
import { useServerSDK } from "@/runtime/server/client"
import { popularProviders } from "@/providers/catalog/providers"
import { Persist, persisted } from "@/runtime/persistence/storage"
import { SettingsList } from "@/settings/list"
import { SettingsRow } from "@/settings/row"
import { chip, field } from "@/settings/controls"
import { SettingsServerDataScope } from "@/settings/server-scope"
import { CONSOLE_GROUP_KEY, consoleModelGroup, ProviderModelSections } from "@/providers/models/provider-group"
import { DialogSelectModel } from "@/providers/models/select-dialog"
import { LocationProvider } from "@/workspaces/location"
import { SettingsSearchEmpty } from "@/settings/search-empty"
import { SettingsSearchField } from "@/settings/search-field"
import { settingsScroller } from "@/settings/scroller"
import {
  createModelsRevealState,
  revealingModelProvider,
  transitionModelsReveal,
  type ModelsRevealEvent,
} from "./machine"
import { createModelPaint, modelPaintKey } from "@/providers/models/paint"
import { createTitleModelController, createTitleModelSelection, parseTitleModelRef } from "./title-model"

import "@/settings/settings.css"

type ModelItem = ReturnType<ReturnType<typeof useModels>["list"]>[number]

const contextLimitPresets = [200_000, 1_000_000] as const

function ContextLimitControl() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [limit, setLimit] = createSignal<number | null>(null)
  const [custom, setCustom] = createSignal(false)
  const [draft, setDraft] = createSignal("")

  const apply = (value: number | null) => {
    setLimit(value)
    setCustom(value !== null && !contextLimitPresets.includes(value as (typeof contextLimitPresets)[number]))
    setDraft(value !== null ? String(value) : "")
  }

  onMount(() => {
    void infinite?.getOptions().then((options) => {
      apply(typeof options.contextLimit === "number" ? options.contextLimit : null)
    })
  })

  const save = async (value: number | null) => {
    if (!infinite) return
    const options = await infinite.getOptions()
    await infinite.setOptions({ ...options, contextLimit: value })
    const next = await infinite.getOptions()
    apply(typeof next.contextLimit === "number" ? next.contextLimit : null)
  }

  const commitCustom = () => {
    const value = Number(draft())
    if (!Number.isFinite(value) || value < 1024) return
    void save(Math.round(value))
  }

  return (
    <div class="flex flex-wrap items-center gap-2">
      <button
        type="button"
        data-action="settings-context-limit-200k"
        class={chip(limit() === 200_000 && !custom())}
        onClick={() => void save(200_000)}
      >
        200k
      </button>
      <button
        type="button"
        data-action="settings-context-limit-1m"
        class={chip(limit() === 1_000_000 && !custom())}
        onClick={() => void save(1_000_000)}
      >
        1M
      </button>
      <button
        type="button"
        data-action="settings-context-limit-custom"
        class={chip(custom())}
        onClick={() => setCustom(true)}
      >
        {language.t("settings.models.contextLimit.custom")}
      </button>
      <Show when={custom()}>
        <input
          type="number"
          min="1024"
          step="1024"
          data-action="settings-context-limit-input"
          class={`${field} w-32`}
          placeholder="262144"
          value={draft()}
          onInput={(event) => setDraft(event.currentTarget.value)}
          onBlur={commitCustom}
          onKeyDown={(event) => event.key === "Enter" && commitCustom()}
        />
      </Show>
      <Show when={limit() !== null}>
        <Button size="normal" variant="ghost-muted" onClick={() => void save(null)}>
          {language.t("common.reset")}
        </Button>
      </Show>
    </div>
  )
}

export const ModelProvidersSchema = Schema.Struct({
  collapsed: Persistence.record(Persistence.fallback(Schema.Boolean, () => false)),
})

export const SettingsModels: Component<{
  active?: boolean
  directory?: string
  provider?: string
  onConsumeTarget?: () => void
  headerAction?: JSX.Element
}> = (props) => {
  const dialog = useDialog()
  const language = useLanguage()
  const models = useModels()
  const server = useServer()
  const serverSdk = useServerSDK()
  const titleModel = createTitleModelController()
  const titleModelSelection = createTitleModelSelection(models, titleModel)

  const parsedTitleModel = createMemo(() => parseTitleModelRef(titleModel.current()))

  const selectedTitleModel = createMemo(() => {
    const ref = parsedTitleModel()

    return ref ? models.find({ providerID: ref.providerID, modelID: ref.modelID }) : undefined
  })

  const titleModelLabel = createMemo(() => {
    const raw = titleModel.current()

    if (!raw) return language.t("settings.models.titleModel.automatic")
    const item = selectedTitleModel()

    return item ? item.name : raw
  })

  const openTitleModelPicker = () => {
    void dialog.show(() => (
      <SettingsServerDataScope server={server.conn} directory={props.directory}>
        <LocationProvider directory={props.directory ?? ""}>
          <DialogSelectModel model={titleModelSelection} />
        </LocationProvider>
      </SettingsServerDataScope>
    ))
  }

  const [store, setStore] = persisted(
    Persist.serverGlobal(serverSdk.scope, "settings-v2.models.providers"),
    ModelProvidersSchema,
    { collapsed: {} },
  )

  const sections = new Map<string, HTMLElement>()

  const list = useFilteredList<ModelItem>({
    items: (_filter) => models.listed(),
    key: (x) => `${x.provider.id}:${x.id}`,
    filterKeys: ["provider.name", "name", "id"],
    sortBy: (a, b) => a.name.localeCompare(b.name),
    groupBy: (x) => x.provider.id,
    sortGroupsBy: (a, b) => {
      const aIndex = popularProviders.indexOf(a.category)
      const bIndex = popularProviders.indexOf(b.category)
      const aPopular = aIndex >= 0
      const bPopular = bIndex >= 0

      if (aPopular && !bPopular) return -1

      if (!aPopular && bPopular) return 1

      if (aPopular && bPopular) return aIndex - bIndex

      const aName = a.items[0].provider.name
      const bName = b.items[0].provider.name

      return aName.localeCompare(bName)
    },
  })

  const managed = createMemo(() => consoleModelGroup(models.listed()))
  const searching = () => list.filter().length > 0
  const expanded = (key: string) => searching() || !store.collapsed[key]

  const setProviderVisibility = (providerID: string, visible: boolean, free: boolean) =>
    batch(() => {
      models
        .list()
        .filter((item) => item.provider.id === providerID && isFreeModel(item) === free)
        .forEach((item) => models.setVisibility({ providerID, modelID: item.id }, visible))
    })

  function ModelRows(props: { items: ModelItem[] }) {
    return (
      <SettingsList variant="catalog">
        <For each={props.items}>
          {(item) => {
            const key = { providerID: item.provider.id, modelID: item.id }

            return (
              <SettingsRow title={item.name} description="">
                <div data-model-paint-key={modelPaintKey(key)}>
                  <Switch
                    checked={models.visible(key)}
                    onChange={(checked) => models.setVisibility(key, checked)}
                    hideLabel
                  >
                    {item.name}
                  </Switch>
                </div>
              </SettingsRow>
            )
          }}
        </For>
      </SettingsList>
    )
  }

  const paint = createModelPaint({
    visible: models.visible,
    setVisibility: models.setVisibility,
  })

  const [reveal, setReveal] = createSignal(createModelsRevealState())
  let revealTimer: ReturnType<typeof setTimeout> | undefined
  let revealFrame: number | undefined

  const dispatch = (event: ModelsRevealEvent): void =>
    untrack(() => {
      const result = transitionModelsReveal(reveal(), event)
      setReveal(result.state)
      result.effects.forEach((effect) => {
        if (effect.type === "filter.clear") return list.clear()

        if (effect.type === "section.expand") {
          if (effect.expandConsole) setStore("collapsed", CONSOLE_GROUP_KEY, false)
          setStore("collapsed", effect.provider, false)

          return
        }

        if (effect.type === "timeout.start") {
          revealTimer = setTimeout(
            () => dispatch({ type: "reveal.timed-out", attempt: effect.attempt }),
            effect.timeoutMs,
          )

          return
        }

        if (effect.type === "timeout.cancel") {
          clearTimeout(revealTimer)
          revealTimer = undefined

          return
        }

        if (effect.type === "frame.cancel") {
          if (revealFrame !== undefined) cancelAnimationFrame(revealFrame)
          revealFrame = undefined

          return
        }

        if (effect.type === "target.consume") return props.onConsumeTarget?.()

        revealFrame = requestAnimationFrame(() => {
          revealFrame = undefined
          scrollToSection(sections.get(effect.provider))
          dispatch({ type: "frame.completed", attempt: effect.attempt })
        })
      })
    })

  createEffect(() =>
    dispatch({
      type: "target.synced",
      active: !!props.active,
      provider: props.provider,
      hasFilter: untrack(() => !!list.filter()),
    }),
  )

  createEffect(() => {
    const provider = revealingModelProvider(reveal())

    if (!provider) return

    dispatch({
      type: "catalog.synced",
      hasFilter: !!list.filter(),
      inCatalog: list.grouped.latest.some((group) => group.category === provider),
      inConsoleGroup: !!managed()?.providers.some((item) => item.id === provider),
      sectionReady: !!sections.get(provider)?.isConnected,
    })
  })

  onCleanup(() => dispatch({ type: "disposed" }))

  return (
    <>
      <div class="settings-tab-header settings-tab-header--stacked">
        <div class="settings-tab-header-row">
          <div class="flex min-w-0 flex-col gap-1">
            <h2 class="settings-tab-title">{language.t("settings.models.title")}</h2>
            <span class="text-11-regular text-v2-text-text-muted">{language.t("settings.models.description")}</span>
          </div>
          <div class="settings-tab-header-actions">{props.headerAction}</div>
        </div>
        <SettingsSearchField
          value={list.filter()}
          active={props.active ?? true}
          onInput={(value) => {
            dispatch({ type: "filter.typed" })
            list.onInput(value)
          }}
          placeholder={language.t("dialog.model.search.placeholder")}
        />
      </div>

      <div
        ref={paint.ref}
        class="settings-tab-body settings-models"
        data-model-paint={paint.painting() ? "painting" : ""}
      >
        <section class="settings-section settings-models-preferences">
          <SettingsList>
            <SettingsRow
              title={language.t("settings.models.titleModel.title")}
              description={language.t("settings.models.titleModel.description")}
            >
              <div class="settings-models-title-control">
                <Show when={titleModel.current()}>
                  <Button size="normal" variant="ghost-muted" onClick={() => titleModel.select("")}>
                    {language.t("common.reset")}
                  </Button>
                </Show>
                <Button
                  data-action="settings-title-model"
                  size="normal"
                  variant="ghost-muted"
                  aria-label={language.t("settings.models.titleModel.title")}
                  onClick={openTitleModelPicker}
                >
                  <span class="flex min-w-0 items-center whitespace-nowrap leading-4">
                    <Show when={selectedTitleModel()}>
                      {(item) => (
                        <>
                          <bdi class="min-w-0 shrink-[2] truncate text-v2-text-text-faint">{item().provider.name}</bdi>
                          <Slash />
                          <span class="sr-only">{" / "}</span>
                        </>
                      )}
                    </Show>
                    <bdi class="min-w-0 truncate">{titleModelLabel()}</bdi>
                  </span>
                  <Show when={selectedTitleModel() && parsedTitleModel()?.variant}>
                    {(variant) => <span class="text-v2-text-text-faint capitalize">{variant()}</span>}
                  </Show>
                  <Icon name="chevron-down" />
                </Button>
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.models.contextLimit.title")}
              description={language.t("settings.models.contextLimit.description")}
            >
              <ContextLimitControl />
            </SettingsRow>
          </SettingsList>
        </section>
        <Show
          when={!list.grouped.loading}
          fallback={
            <div class="settings-models-status">
              {language.t("common.loading")}
              {language.t("common.loading.ellipsis")}
            </div>
          }
        >
          <Show
            when={list.flat().length > 0}
            fallback={
              <Show
                when={list.filter()}
                fallback={<div class="settings-models-status">{language.t("dialog.model.empty")}</div>}
              >
                <div class="settings-tab-search-empty">
                  <SettingsSearchEmpty query={list.filter()} />
                </div>
              </Show>
            }
          >
            <ProviderModelSections
              groups={list.grouped.latest}
              managed={managed()}
              expanded={expanded}
              disabled={searching()}
              onExpandedChange={(key, value) => setStore("collapsed", key, !value)}
              onSetVisibility={setProviderVisibility}
              ref={(providerID, element) => {
                sections.set(providerID, element)
                queueMicrotask(() => {
                  if (element.isConnected) dispatch({ type: "section.ready", provider: providerID })
                })
              }}
              rows={(items) => <ModelRows items={items} />}
            />
          </Show>
        </Show>
      </div>
    </>
  )
}

function scrollToSection(section: HTMLElement | undefined) {
  if (!section?.isConnected) return
  const panel = section.closest<HTMLElement>(".settings-panel")
  const header = panel?.querySelector<HTMLElement>(".settings-tab-header")

  if (panel && header) {
    settingsScroller(panel).scrollBy({
      top: section.getBoundingClientRect().top - header.getBoundingClientRect().bottom - 24,
    })
  } else {
    section.scrollIntoView({ block: "start" })
  }

  section
    .querySelector<HTMLElement>(".provider-model-group-trigger, .settings-models-group-trigger")
    ?.focus({ preventScroll: true })
}
