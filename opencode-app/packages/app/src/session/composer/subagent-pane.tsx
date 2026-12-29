import { For, Show, createMemo } from "solid-js"
import { Icon } from "@axcode/ui/icon"
import { IconButton } from "@axcode/ui/icon-button"
import { SessionProgressIndicatorV2 } from "@axcode/session-ui/v2/session-progress-indicator-v2"
import { useData } from "@/runtime/server/current"
import { useLanguage } from "@/runtime/i18n/language"
import type { SessionActivityItem } from "./activity-chips"
import "./subagent-pane.css"

type SubagentItem = SessionActivityItem & { type: "subagent" }

type Row = {
  id: string
  label: string
  agent?: string
  running: boolean
  item?: SubagentItem
}

/** Dedicated right-hand pane listing the session's subagents, running first, then recent children. */
export function SubagentPane(props: {
  sessionID: string
  running: readonly SessionActivityItem[]
  onOpen: (sessionID: string) => void
  onCancel: (item: SessionActivityItem) => void
}) {
  const data = useData()
  const language = useLanguage()

  const rows = createMemo((): Row[] => {
    const running = props.running.filter((item): item is SubagentItem => item.type === "subagent")
    const runningIDs = new Set(running.map((item) => item.sessionID))

    const live = running.map((item): Row => {
      const row: Row = {
        id: item.sessionID,
        label: item.label ?? data.session.get(item.sessionID)?.title ?? item.sessionID,
        running: true,
        item,
      }

      if (item.agent) row.agent = item.agent

      return row
    })

    const recent = data.session
      .list()
      .filter((info) => info.parentID === props.sessionID && !runningIDs.has(info.id))
      .sort((a, b) => (b.time.updated ?? b.time.created) - (a.time.updated ?? a.time.created))
      .slice(0, 12)
      .map((info): Row => {
        const row: Row = {
          id: info.id,
          label: info.title || info.id,
          running: data.session.status(info.id) === "running",
        }

        if (info.agent) row.agent = info.agent

        return row
      })

    return [...live, ...recent]
  })

  return (
    <aside data-component="subagent-pane" aria-label={language.t("subagent.pane.title")}>
      <header data-slot="subagent-pane-header">
        <span data-slot="subagent-pane-title">{language.t("subagent.pane.title")}</span>
        <span data-slot="subagent-pane-count">{rows().length}</span>
      </header>
      <div data-slot="subagent-pane-list" data-scrollable>
        <Show
          when={rows().length > 0}
          fallback={<p data-slot="subagent-pane-empty">{language.t("subagent.pane.empty")}</p>}
        >
          <For each={rows()}>
            {(row) => (
              <div data-slot="subagent-pane-row" data-running={row.running ? "" : undefined}>
                <button
                  type="button"
                  data-slot="subagent-pane-open"
                  aria-label={`${language.t("subagent.pane.open")}: ${row.label}`}
                  onClick={() => props.onOpen(row.id)}
                >
                  <span data-slot="subagent-pane-glyph" aria-hidden="true">
                    <Show
                      when={row.running}
                      fallback={<span data-slot="subagent-pane-idle-dot" />}
                    >
                      <SessionProgressIndicatorV2 />
                    </Show>
                  </span>
                  <span data-slot="subagent-pane-text">
                    <span data-slot="subagent-pane-label">{row.label}</span>
                    <span data-slot="subagent-pane-meta">
                      <Show when={row.agent}>
                        {(agent) => <span data-slot="subagent-pane-agent">{agent()}</span>}
                      </Show>
                      <span>{language.t(row.running ? "subagent.pane.status.running" : "subagent.pane.status.idle")}</span>
                    </span>
                  </span>
                </button>
                <Show when={row.running && row.item}>
                  {(item) => (
                    <IconButton
                      data-slot="subagent-pane-cancel"
                      icon={<Icon name="close" />}
                      variant="ghost-muted"
                      size="small"
                      aria-label={language.t("subagent.pane.cancel")}
                      onClick={() => props.onCancel(item())}
                    />
                  )}
                </Show>
              </div>
            )}
          </For>
        </Show>
      </div>
    </aside>
  )
}
