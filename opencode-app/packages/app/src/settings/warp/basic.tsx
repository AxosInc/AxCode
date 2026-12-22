import { For, Show, createSignal, onMount } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import { usePlatform } from "@/runtime/platform/platform"
import { Card, chip, field } from "@/settings/controls"
import { readHistory } from "@/shell/infinite-history"
import {
  clearBackground,
  setComposerBorder,
  setComposerColor,
  setRecoveryColor,
  setTextColor,
} from "@/shell/infinite-look"
import { setAutoRotate } from "@/shell/infinite-state"

// Two-letter country code for the proxy pick; empty means any. Saved on blur, no extra button.
function CountryField() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [country, setCountry] = createSignal("")
  const [note, setNote] = createSignal<string>()
  onMount(() => void infinite?.getOptions().then((options) => setCountry(options.country)))

  const save = async (value: string) => {
    const code = value.trim().toUpperCase()
    if (code && !/^[A-Z]{2}$/.test(code)) return setNote(language.t("settings.warp.basic.country.invalid"))
    const options = await infinite?.getOptions()
    if (!options) return
    await infinite?.setOptions({ ...options, country: code })
    setCountry(code)
    setNote(
      code
        ? language.t("settings.warp.basic.country.set", { code })
        : language.t("settings.warp.basic.country.any"),
    )
  }

  return (
    <div class="flex items-center gap-3 flex-wrap">
      <input
        type="text"
        maxLength={2}
        class={`${field} w-24`}
        placeholder={language.t("settings.warp.basic.country.placeholder")}
        value={country()}
        spellcheck={false}
        autocomplete="off"
        onInput={(event) => setCountry(event.currentTarget.value.toUpperCase())}
        onBlur={(event) => void save(event.currentTarget.value)}
        onKeyDown={(event) => event.key === "Enter" && void save(event.currentTarget.value)}
      />
      <Show when={note()}>{(text) => <span class="text-12-regular text-v2-text-text-muted">{text()}</span>}</Show>
    </div>
  )
}

// Fast mode: skips the IP probe before "continue" (see infinite.ts hunt). Saved at once, like the country.
function FastField() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [fast, setFast] = createSignal(false)
  onMount(() => void infinite?.getOptions().then((options) => setFast(options.fast)))

  const save = async (next: boolean) => {
    const options = await infinite?.getOptions()
    if (!options) return
    await infinite?.setOptions({ ...options, fast: next })
    setFast(next)
  }

  return (
    <label class="flex items-center gap-2 text-12-regular text-v2-text-text-muted">
      <input type="checkbox" checked={fast()} onChange={(event) => void save(event.currentTarget.checked)} />
      {language.t("settings.warp.basic.fast")}
    </label>
  )
}

// How many IPs one Auto-rotate tries before it gives up (see infinite.ts hunt). Saved when the field is left.
function AttemptsField() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [attempts, setAttempts] = createSignal(15)
  const [forever, setForever] = createSignal(false)
  const [note, setNote] = createSignal<string>()
  onMount(() =>
    void infinite?.getOptions().then((options) => {
      setAttempts(options.attempts)
      setForever(options.rotateForever === true)
    }),
  )

  const save = async (value: string) => {
    const options = await infinite?.getOptions()
    if (!options) return
    // The main process clamps it to 15-50; the field shows what was really kept.
    const kept = await infinite?.setOptions({ ...options, attempts: Number(value) })
    if (kept) setAttempts(kept.attempts)
  }

  const toggleForever = async (next: boolean) => {
    const options = await infinite?.getOptions()
    if (!options) return
    const kept = await infinite?.setOptions({ ...options, rotateForever: next })
    setForever(kept?.rotateForever === true)
    setNote(next ? language.t("settings.warp.basic.forever.note") : undefined)
  }

  const stopForever = async () => {
    if (!infinite) return
    const options = await infinite.getOptions()
    const kept = await infinite.setOptions({ ...options, rotateForever: false })
    setForever(kept.rotateForever === true)
    const stopped = await infinite.stop()
    setNote(stopped.message || language.t("settings.warp.basic.forever.stopped"))
  }

  return (
    <div class="flex flex-col gap-3">
      <label class="flex items-center gap-2 text-12-regular text-v2-text-text-muted">
        <input
          type="number"
          min="15"
          max="50"
          disabled={forever()}
          class={field.replace("w-full", "w-20")}
          value={attempts()}
          onChange={(event) => void save(event.currentTarget.value)}
        />
        {language.t("settings.warp.basic.attempts.perRotation")}
      </label>
      <div class="flex flex-wrap items-center gap-3">
        <label class="flex items-center gap-2 text-12-regular text-v2-text-text-muted">
          <input
            type="checkbox"
            checked={forever()}
            onChange={(event) => void toggleForever(event.currentTarget.checked)}
          />
          {language.t("settings.warp.basic.forever.label")}
        </label>
        <button type="button" class={chip(false)} onClick={() => void stopForever()}>
          {language.t("settings.warp.basic.stop")}
        </button>
      </div>
      <Show when={note()}>{(text) => <span class="text-12-regular text-v2-text-text-muted">{text()}</span>}</Show>
    </div>
  )
}

function GoalRecoveryField() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [autoResumeGoal, setAutoResumeGoal] = createSignal(false)
  const [note, setNote] = createSignal<string>()
  onMount(() =>
    void infinite?.getOptions().then((options) => setAutoResumeGoal(options.autoResumeGoal === true)),
  )

  const save = async (next: boolean) => {
    const options = await infinite?.getOptions()
    if (!options) return
    const kept = await infinite?.setOptions({ ...options, autoResumeGoal: next })
    setAutoResumeGoal(kept?.autoResumeGoal === true)
    setNote(
      next ? language.t("settings.warp.basic.goal.note.on") : language.t("settings.warp.basic.goal.note.off"),
    )
  }

  return (
    <div class="flex flex-col gap-2">
      <label class="flex items-center gap-2 text-12-regular text-v2-text-text-muted">
        <input
          type="checkbox"
          checked={autoResumeGoal()}
          onChange={(event) => void save(event.currentTarget.checked)}
        />
        {language.t("settings.warp.basic.goal.label")}
      </label>
      <Show when={note()}>{(text) => <span class="text-12-regular text-v2-text-text-muted">{text()}</span>}</Show>
    </div>
  )
}

// Basic: the connection itself is picked in the bottom bar. Here are the settings that change how it behaves.
// Restore defaults: free proxy list, Auto-rotate on, no background, theme text color; the theme itself is kept.
export function BasicSection() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [note, setNote] = createSignal<{ ok: boolean; text: string }>()
  const [busy, setBusy] = createSignal(false)

  const restore = async () => {
    if (!infinite || busy()) return
    setBusy(true)
    try {
      const options = await infinite.getOptions()
      await infinite.setOptions({ ...options, auto: true, country: "", custom: "", fast: false, rotateForever: false, autoResumeGoal: false })
      setAutoRotate(true)
      clearBackground()
      setTextColor("")
      setComposerColor("")
      setComposerBorder("")
      setRecoveryColor("")
      setNote({ ok: true, text: language.t("settings.warp.basic.reset.done") })
    } catch (error) {
      setNote({ ok: false, text: error instanceof Error ? error.message : String(error) })
    } finally {
      setBusy(false)
    }
  }

  return (
    <div class="flex flex-col gap-5">
      <Card
        title={language.t("settings.warp.basic.exitCountry.title")}
        hint={language.t("settings.warp.basic.exitCountry.description")}
      >
        <CountryField />
      </Card>

      <Card
        title={language.t("settings.warp.basic.speed.title")}
        hint={language.t("settings.warp.basic.speed.description")}
      >
        <FastField />
      </Card>

      <Card
        title={language.t("settings.warp.basic.attempts.title")}
        hint={language.t("settings.warp.basic.attempts.description")}
      >
        <AttemptsField />
      </Card>

      <Card
        title={language.t("settings.warp.basic.goal.title")}
        hint={language.t("settings.warp.basic.goal.description")}
      >
        <GoalRecoveryField />
      </Card>

      <Card
        title={language.t("settings.warp.basic.recent.title")}
        hint={language.t("settings.warp.basic.recent.description")}
      >
        <div class="flex flex-col gap-1">
          <For
            each={readHistory()}
            fallback={
              <span class="text-12-regular text-v2-text-text-faint">
                {language.t("settings.warp.basic.recent.empty")}
              </span>
            }
          >
            {(entry) => (
              <span class="text-12-regular text-v2-text-text-muted">
                {new Date(entry.at).toLocaleTimeString()} · {entry.mode} ·{" "}
                {entry.ok ? language.t("settings.warp.basic.recent.ok") : language.t("settings.warp.basic.recent.failed")}
                {entry.ip ? ` · ${language.t("settings.warp.basic.recent.ip", { ip: entry.ip })}` : ""}
              </span>
            )}
          </For>
        </div>
      </Card>

      <Card
        title={language.t("settings.warp.basic.reset.title")}
        hint={language.t("settings.warp.basic.reset.description")}
      >
        <div class="flex items-center gap-3 flex-wrap">
          <button type="button" class={chip(false)} disabled={busy()} onClick={() => void restore()}>
            {language.t("settings.warp.basic.reset.action")}
          </button>
          <Show when={note()}>
            {(item) => (
              <span class="flex items-center gap-2 min-w-0 text-12-regular text-v2-text-text-muted" role="status">
                <span class="size-2 shrink-0 rounded-full" classList={{ "bg-v2-state-fg-success": item().ok, "bg-v2-state-fg-danger": !item().ok }} />
                <span>{item().text}</span>
              </span>
            )}
          </Show>
        </div>
      </Card>
    </div>
  )
}
