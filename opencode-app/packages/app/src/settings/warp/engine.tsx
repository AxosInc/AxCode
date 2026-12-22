import { For, Show, createSignal, onMount } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import { usePlatform } from "@/runtime/platform/platform"
import { Card, ToggleRow } from "@/settings/controls"

// Which WARP the app drives: Cloudflare's own client, the tunnel built into Axcode, or whichever is there.
export function WarpEngineSection() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [engine, setEngine] = createSignal<"auto" | "client" | "builtin">("auto")
  const [stable, setStable] = createSignal(false)
  const [note, setNote] = createSignal<string>()

  onMount(() =>
    void infinite?.getOptions().then((options) => {
      const value = options.warpEngine
      setEngine(value === "client" || value === "builtin" ? value : "auto")
      setStable(options.warpStable === true)
    }),
  )

  const choose = async (next: "auto" | "client" | "builtin") => {
    if (!infinite) return
    try {
      const saved = await infinite.setOptions({ ...(await infinite.getOptions()), warpEngine: next })
      setEngine(saved.warpEngine === "client" || saved.warpEngine === "builtin" ? saved.warpEngine : "auto")
      setNote(
        language.t(
          next === "builtin"
            ? "settings.interface.warp.note.builtin"
            : next === "client"
              ? "settings.interface.warp.note.client"
              : "settings.interface.warp.note.auto",
        ),
      )
    } catch (error) {
      setNote(error instanceof Error ? error.message : String(error))
    }
  }

  // Opt-in: the engine keeps the previous tunnel behaviour until the switch is on and WARP restarts.
  const toggleStable = async (next: boolean) => {
    if (!infinite) return
    try {
      const saved = await infinite.setOptions({ ...(await infinite.getOptions()), warpStable: next })
      setStable(saved.warpStable === true)
      setNote(language.t("settings.interface.warp.note.stable"))
    } catch (error) {
      setNote(error instanceof Error ? error.message : String(error))
    }
  }

  const options = () => [
    {
      id: "auto" as const,
      title: language.t("settings.interface.warp.auto.title"),
      hint: language.t("settings.interface.warp.auto.description"),
    },
    {
      id: "builtin" as const,
      title: language.t("settings.interface.warp.builtin.title"),
      hint: language.t("settings.interface.warp.builtin.description"),
    },
    {
      id: "client" as const,
      title: language.t("settings.interface.warp.client.title"),
      hint: language.t("settings.interface.warp.client.description"),
    },
  ]

  return (
    <Card title={language.t("settings.interface.warp.title")} hint={language.t("settings.interface.warp.description")}>
      <div class="flex flex-col gap-3">
        <For each={options()}>
          {(option) => (
            <button
              type="button"
              class="flex items-start gap-3 rounded-xl bg-v2-background-bg-layer-02 px-4 py-3 text-left transition-colors hover:bg-v2-overlay-simple-overlay-hover"
              onClick={() => void choose(option.id)}
            >
              <span
                class="mt-0.5 size-4 shrink-0 rounded-full border"
                classList={{
                  "border-v2-background-bg-accent bg-v2-background-bg-accent": engine() === option.id,
                  "border-v2-border-border-base": engine() !== option.id,
                }}
              />
              <span class="flex min-w-0 flex-col gap-0.5">
                <span class="text-13-medium text-v2-text-text-base">{option.title}</span>
                <span class="text-12-regular leading-relaxed text-v2-text-text-faint">{option.hint}</span>
              </span>
            </button>
          )}
        </For>
        <ToggleRow
          title={language.t("settings.interface.warp.stable.title")}
          hint={language.t("settings.interface.warp.stable.description")}
          checked={stable()}
          onChange={(next) => void toggleStable(next)}
        />
        <Show when={note()}>{(value) => <span class="text-12-regular text-v2-text-text-muted">{value()}</span>}</Show>
      </div>
    </Card>
  )
}
