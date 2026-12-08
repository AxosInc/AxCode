import { createMemo, createSignal } from "solid-js"
import { ConfigFlag } from "@axcode/schema/config/flag"
import { useConfig, useNewDesigns } from "../config"
import { DIALOG_LIST_INSET } from "../ui/dialog"
import { DialogSelect } from "../ui/dialog-select"
import { useTheme } from "../context/theme"
import { useToast } from "../ui/toast"

type Experiment = {
  id: string
  title: string
  description: string
  /** Whether the experiment is on when the config does not set it. */
  default?: boolean
}

// In-flight features anyone can opt into. Each entry is temporary: an
// experiment either graduates (delete the entry, make the behavior
// unconditional) or dies (delete the entry and the branch it gated).
export const experiments: Experiment[] = [
  {
    id: "new-designs",
    title: "New designs",
    description: "Preview the new TUI designs",
    default: true,
  },
  {
    id: "client-mcp",
    title: "TUI tools",
    description: "Let the agent open terminals in this TUI (requires server support)",
    default: true,
  },
  {
    id: "session-find",
    title: "Find in session",
    description: "Search the open session's messages with /find or <leader>f",
    default: true,
  },
]

// Display names for the server-side feature flags, which the schema registry describes but does not name.
const flagTitles: Record<ConfigFlag.Key, string> = {
  todo: "Todo tool",
  media_blob: "Deduplicated media storage",
  artifacts: "Artifacts",
  console_watches: "Console watches",
  model_speeds: "Model speeds",
  full_codemode: "Full Code Mode",
  codemode_agents: "Code Mode agents",
  mcp_resilience: "MCP resilience",
  mcp_skills: "MCP skills",
  machines: "Machines",
  home_memory: "Home memory",
  project_overlay: "Project overlay config",
  opencode_api: "Code Mode API access",
  compaction_jobs: "Compaction jobs",
  sqlite_fts: "Session search index",
  google_ai_plan: "Google AI plan sign-in",
  browser_stream_tunnel: "Browser stream tunnel",
  heartbeat: "Local heartbeat",
  guardrails: "Secret and destructive-command guardrails",
  marketplace: "Claude Code marketplace imports",
  panel: "LAN panel",
  remote: "Telegram and Discord bots",
}

// Every server feature flag, on by default. Toggling one writes `experimental.<key>` into config.
export const flagExperiments: Experiment[] = ConfigFlag.keys.map((key) => ({
  id: key,
  title: flagTitles[key],
  description: ConfigFlag.registry[key],
  default: true,
}))

export const allExperiments: Experiment[] = [...experiments, ...flagExperiments]

export function DialogExperiments() {
  const config = useConfig()
  const newDesigns = useNewDesigns()
  const theme = useTheme()
  const toast = useToast()
  const [selected, setSelected] = createSignal<Experiment>()
  const [saving, setSaving] = createSignal(false)

  const enabled = (experiment: Experiment) =>
    (config.data.experimental?.[experiment.id] ?? experiment.default ?? false) === true

  const options = createMemo(() =>
    allExperiments.map((experiment) => ({
      title: experiment.title,
      searchText: experiment.description,
      footer: enabled(experiment) ? "on" : "off",
      value: experiment,
    })),
  )

  // All experiments are booleans, so either direction toggles.
  async function change(experiment = selected()) {
    if (saving()) return
    if (!experiment) return
    const next = !enabled(experiment)
    setSaving(true)
    await config
      .update((draft) => {
        if (!draft.experimental || typeof draft.experimental !== "object") draft.experimental = {}
        draft.experimental[experiment.id] = next
      })
      .catch(toast.error)
      .finally(() => setSaving(false))
  }

  return (
    <DialogSelect
      title="Experiments"
      options={options()}
      renderFilter={allExperiments.length > 0}
      onMove={(option) => setSelected(option.value)}
      onSelect={(option) => void change(option.value)}
      emptyView={
        <box paddingLeft={DIALOG_LIST_INSET} paddingRight={DIALOG_LIST_INSET}>
          <text fg={theme.text.muted}>No experiments available</text>
        </box>
      }
      footerHints={allExperiments.length > 0 && !newDesigns() ? [{ title: "change", label: "←/→" }] : []}
      bindings={
        allExperiments.length > 0
          ? [
              {
                bind: "left",
                title: "Previous value",
                group: "Experiments",
                run: () => void change(),
              },
              {
                bind: "right",
                title: "Next value",
                group: "Experiments",
                run: () => void change(),
              },
            ]
          : []
      }
    />
  )
}
