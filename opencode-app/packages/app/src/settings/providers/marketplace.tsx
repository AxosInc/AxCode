import type { ServerMarketplacePreviewOutput, ServerMarketplaceSearchOutput } from "@axcode/client/promise"
import { Marketplace } from "@axcode/schema/marketplace"
import { Component, For, Show, createEffect, createMemo, createSignal, untrack, type JSX } from "solid-js"
import { Button } from "@axcode/ui/button"
import { Icon } from "@axcode/ui/icon"
import { Loader } from "@axcode/ui/loader"
import { Select } from "@axcode/ui/select"
import { TruncatedText } from "@axcode/ui/truncated-text"
import { useLanguage } from "@/runtime/i18n/language"
import { useData } from "@/runtime/server/current"
import { useServerSDK } from "@/runtime/server/client"
import { formatServerError } from "@/runtime/server/errors"
import { showToast } from "@/shell/notifications/toast"
import { SettingsList } from "@/settings/list"
import { createExtensionLoad, ExtensionLoadFailed } from "@/settings/extension-load"
import { SettingsSearchField } from "@/settings/search-field"
import {
  createMarketplaceState,
  marketplaceView,
  transitionMarketplace,
  type MarketplaceEffect,
  type MarketplaceEvent,
  type MarketplaceOperation,
} from "./marketplace-machine"

/** One toast key per operation, so the notice reads its copy from a table instead of a chain of ternaries. */
const NOTICE_KEYS = {
  install: "settings.marketplace.installed",
  update: "settings.marketplace.updated",
  remove: "settings.marketplace.removed",
} as const

/** The same table for a row's state, keyed by what the lock recorded. */
const STATUS_KEYS = {
  installed: "settings.marketplace.status.installed",
  outdated: "settings.marketplace.status.outdated",
  available: "settings.marketplace.status.available",
} as const

const describeNotes = (notes: readonly string[] | undefined) =>
  notes === undefined || notes.length === 0 ? undefined : notes.join("\n")

/** Extensions › Marketplace: search the configured catalogs and install, update or remove one entry at a time. */
export const SettingsMarketplace: Component<{ directory?: string; headerAction?: JSX.Element }> = (props) => {
  const language = useLanguage()
  const serverSdk = useServerSDK()
  const data = useData()
  const [query, setQuery] = createSignal("")
  // Bumped by Refresh, so the load below asks the server to read the catalogs again instead of its cache.
  const [revision, setRevision] = createSignal(0)
  const [state, setState] = createSignal(createMarketplaceState())
  // Where this request installs. A project page starts on the project, the server-wide Extensions page on whatever
  // `marketplace.scope` says. The server applies it per request, so the choice never rewrites the config.
  const [scope, setScope] = createSignal<Marketplace.Scope>(props.directory ? "project" : "global")
  let scopeChosen = false

  const location = () => (props.directory ? { directory: props.directory } : data.location.default())

  const status = createExtensionLoad({
    key: () => serverSdk.scope,
    task: (_, signal) => serverSdk.api["server.marketplace"].status({ location: location() }, { signal }),
  })

  // The whole catalog is read once and filtered here: it is a list of names and descriptions, and typing must not cost
  // a request per keystroke.
  const search = createExtensionLoad({
    key: () => `${serverSdk.scope}:${revision()}`,
    task: (_, signal) =>
      serverSdk.api["server.marketplace"].search(
        { location: location(), query: "", force: revision() > 0 },
        { signal },
      ),
  })

  const items = createMemo(() => {
    const current = search.view()

    if (current.status !== "ready") return undefined

    const term = query().trim().toLowerCase()

    return current.value.data.items.filter((item) =>
      term === ""
        ? true
        : [item.name, item.description ?? "", item.category ?? "", ...item.tags].join(" ").toLowerCase().includes(term),
    )
  })

  /** The community catalog lists thousands of entries; the list shows the first page of them and the count above. */
  const LIMIT = 200
  const shown = createMemo(() => items()?.slice(0, LIMIT))
  const hidden = createMemo(() => Math.max(0, (items()?.length ?? 0) - LIMIT))

  const scopeOptions = createMemo((): { value: Marketplace.Scope; label: string }[] => [
    { value: "global", label: language.t("settings.marketplace.scope.global") },
    { value: "project", label: language.t("settings.marketplace.scope.project") },
  ])

  const scopeLabel = (value: Marketplace.Scope) =>
    language.t(value === "project" ? "settings.marketplace.scope.project" : "settings.marketplace.scope.global")

  const refreshState = () => {
    const current = status.view()

    return current.status === "ready" ? current.value.data : undefined
  }

  const request = (input: MarketplaceOperation): Promise<string | undefined> =>
    ({
      install: () =>
        serverSdk.api["server.marketplace"]
          .install({ location: location(), name: input.name, scope: scope() })
          .then((result) => describeNotes(result.data.notes)),
      remove: () =>
        serverSdk.api["server.marketplace"]
          .remove({ location: location(), name: input.name })
          .then((result) => describeNotes(result.data.notes)),
      update: () =>
        serverSdk.api["server.marketplace"]
          .update({ location: location(), name: input.name })
          .then((result) =>
            describeNotes(result.data.changes.find((change) => change.name === input.name)?.notes),
          ),
    })[input.type]()

  // An install writes files the other tabs read: refresh skills, commands and agents so they show up without a reload.
  const refreshInstalled = () => {
    data.location.skill.invalidate()
    data.location.command.invalidate()
    data.location.agent.invalidate()
    void Promise.all([
      data.location.skill.sync().catch(() => undefined),
      data.location.command.sync().catch(() => undefined),
      data.location.agent.sync().catch(() => undefined),
    ])
  }

  const run = (effect: MarketplaceEffect) => {
    if (effect.type === "refresh") {
      search.invalidate()
      status.invalidate()

      return
    }

    const operation = effect.operation

    void request(operation).then(
      (message) => {
        refreshInstalled()
        dispatch({
          type: "operation.succeeded",
          name: operation.name,
          ...(message === undefined ? {} : { message }),
        })
      },
      (error) =>
        dispatch({
          type: "operation.failed",
          name: operation.name,
          message: formatServerError(error, language.t),
        }),
    )
  }

  const dispatch = (event: MarketplaceEvent) => {
    const previous = untrack(state)
    const result = transitionMarketplace(previous, event)

    if (result.state !== previous) setState(() => result.state)

    result.effects.forEach(run)
  }

  createEffect(() => {
    const notice = state().notice

    if (notice === undefined) return

    if (notice.kind === "error") {
      showToast({ title: language.t("common.requestFailed"), description: notice.message })

      return
    }

    showToast({
      title: language.t(NOTICE_KEYS[notice.operation], { name: notice.name }),
      ...(notice.message === undefined ? {} : { description: notice.message }),
    })
  })

  const refresh = () => {
    setRevision((value) => value + 1)
    status.invalidate()
  }

  // Until the user picks, follow the server's configured scope — the project page starts on the project instead.
  createEffect(() => {
    const current = refreshState()

    if (!current || scopeChosen) return

    setScope(props.directory ? "project" : current.scope)
  })

  // Kinds are only known once the server has read a plugin's files, so a row shows what the lock recorded.
  const kinds = (item: ServerMarketplaceSearchOutput["data"]["items"][number]) => item.kinds.join(" \u00b7 ")

  return (
    <div class="settings-section">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="settings-extension-heading text-13-medium">
          {language.t("settings.marketplace.available")}
        </span>
        <div class="flex flex-wrap items-center gap-3">
          <Show when={refreshState()}>
            {(status) => (
              <div class="flex items-center gap-2">
                <span class="text-13-regular text-v2-text-text-muted">
                  {language.t("settings.marketplace.scope.label")}
                </span>
                <Select
                  data-action="settings-marketplace-scope"
                  options={scopeOptions()}
                  current={scopeOptions().find((option) => option.value === scope())}
                  value={(option) => option.value}
                  label={(option) => option.label}
                  placement="bottom-end"
                  gutter={6}
                  onSelect={(option) => {
                    if (!option) return
                    scopeChosen = true
                    setScope(option.value)
                  }}
                />
              </div>
            )}
          </Show>
          <Show when={refreshState()?.directory}>
            {(directory) => (
              <Show when={scope() === refreshState()?.scope}>
                <span class="text-13-regular text-v2-text-text-muted">
                  {language.t("settings.marketplace.writesTo", { directory: directory() })}
                </span>
              </Show>
            )}
          </Show>
          <Button size="small" variant="ghost-muted" class="shrink-0" onClick={refresh}>
            {language.t("settings.marketplace.refresh")}
          </Button>
        </div>
      </div>

      <p class="project-settings-extension-empty-description">{language.t("settings.marketplace.scope.hint")}</p>

      <SettingsSearchField
        value={query()}
        active={true}
        placeholder={language.t("settings.marketplace.searchPlaceholder")}
        onInput={setQuery}
      />

      <Show when={refreshState()?.sources.length === 0}>
        <p class="project-settings-extension-empty-description">
          {language.t("settings.marketplace.noSources")}
        </p>
      </Show>

      <Show when={shown()}>
        {(list) => (
          <Show
            when={list().length > 0}
            fallback={
              <p class="project-settings-extension-empty-description">{language.t("settings.marketplace.empty")}</p>
            }
          >
            <SettingsList variant="catalog">
              <For each={list()}>
                {(item) => {
                  const row = () => marketplaceView(state(), item.name)

                  const statusLabel = () => language.t(STATUS_KEYS[item.status])

                  const replaceable = () => item.pinned !== true || item.status === "available"

                  return (
                    <div class="settings-extension-row">
                      <div class="settings-extension-lead">
                        <Icon name="post-skill" class="text-v2-icon-icon-muted shrink-0" />
                        <div class="flex min-w-0 flex-col">
                          <TruncatedText text={item.name} class="settings-extension-name" />
                          <span class="text-11-regular text-v2-text-text-muted">
                            {[
                              item.version,
                              kinds(item),
                              statusLabel(),
                              item.pinned ? language.t("settings.marketplace.pinned") : undefined,
                              item.installedScope
                                ? language.t("settings.marketplace.installedIn", { scope: scopeLabel(item.installedScope) })
                                : undefined,
                            ]
                              .filter(Boolean)
                              .join(" \u00b7 ")}
                          </span>
                          <Show when={item.description}>
                            {(description) => (
                              <span class="text-11-regular text-v2-text-text-muted">{description()}</span>
                            )}
                          </Show>
                        </div>
                      </div>
                      <div class="settings-extension-trailing">
                        <Show
                          when={item.status === "installed"}
                          fallback={
                            <Button
                              size="small"
                              variant="ghost-muted"
                              disabled={row().disabled || !replaceable()}
                              aria-busy={row().busy === "install"}
                              onClick={() =>
                                dispatch({ type: "operation.requested", operation: { type: "install", name: item.name } })
                              }
                            >
                              {row().busy === "install" ? (
                                <Loader />
                              ) : (
                                language.t(item.status === "outdated" ? "settings.marketplace.update" : "settings.marketplace.install")
                              )}
                            </Button>
                          }
                        >
                          <Button
                            size="small"
                            variant="ghost-muted"
                            disabled={row().disabled}
                            aria-busy={row().busy === "remove"}
                            onClick={() =>
                              dispatch({ type: "operation.requested", operation: { type: "remove", name: item.name } })
                            }
                          >
                            {row().busy === "remove" ? (
                              <Loader />
                            ) : (
                              language.t("settings.marketplace.remove")
                            )}
                          </Button>
                        </Show>
                      </div>
                    </div>
                  )
                }}
              </For>
            </SettingsList>
          </Show>
        )}
      </Show>

      <Show when={search.view().status === "loading"}>
        <p class="project-settings-extension-empty-description">{language.t("common.loading")}</p>
      </Show>
      <Show when={hidden() > 0}>
        <p class="project-settings-extension-empty-description">
          {language.t("settings.marketplace.moreResults", { count: String(hidden()) })}
        </p>
      </Show>
      <Show when={search.view().status === "error"}>
        <ExtensionLoadFailed
          message={language.t("settings.marketplace.loadFailed")}
          retry={language.t("common.retry")}
          onRetry={search.retry}
        />
      </Show>
    </div>
  )
}

export type { ServerMarketplacePreviewOutput }
