import { Show, createSignal } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import {
  clearBackground,
  getBackground,
  setBackgroundBlur,
  setBackgroundFile,
  setBackgroundFit,
  setBackgroundOpacity,
  setBackgroundPaused,
} from "@/shell/infinite-look"

const chip = (active: boolean) =>
  `px-4 py-2 rounded-xl text-13-regular transition-colors disabled:opacity-50 ${active ? "bg-v2-background-bg-accent text-v2-text-text-base" : "bg-v2-background-bg-layer-02 text-v2-text-text-muted hover:bg-v2-overlay-simple-overlay-hover"}`

// Your own picture behind the window; the opacity is how much of the normal interface color stays over it.
export function BackgroundSection() {
  const language = useLanguage()
  const [look, setLook] = createSignal(getBackground())
  const [note, setNote] = createSignal<string | undefined>()
  let file: HTMLInputElement | undefined
  const refresh = () => setLook(getBackground())

  return (
    <div class="flex flex-col gap-2">
      <h3 class="text-13-medium text-v2-text-text-base">{language.t("settings.interface.background.title")}</h3>
      <div class="flex items-center gap-3 flex-wrap">
        <button type="button" class={chip(false)} onClick={() => file?.click()}>
          {language.t("settings.interface.background.choose")}
        </button>
        <button
          type="button"
          class={chip(false)}
          disabled={!look().image}
          onClick={() => {
            clearBackground()
            refresh()
            setNote(undefined)
          }}
        >
          {language.t("settings.interface.background.remove")}
        </button>
        <span class="text-12-regular text-v2-text-text-faint">{language.t("settings.interface.background.formats")}</span>
      </div>
      <input
        ref={file}
        type="file"
        accept="image/*,video/mp4,video/webm,video/quicktime"
        class="hidden"
        onChange={async (event) => {
          const picked = event.currentTarget.files?.[0]
          event.currentTarget.value = ""
          if (!picked) return
          setNote((await setBackgroundFile(picked)) ?? undefined)
          refresh()
        }}
      />
      <Show when={look().image}>
        <label class="flex items-center gap-3 text-12-regular text-v2-text-text-muted">
          <span class="w-40 shrink-0">
            {language.t("settings.interface.background.opacity", { percent: look().opacity })}
          </span>
          <input
            type="range"
            min="0"
            max="100"
            value={look().opacity}
            class="flex-1"
            onInput={(event) => {
              setBackgroundOpacity(Number(event.currentTarget.value))
              refresh()
            }}
          />
        </label>
        <span class="text-12-regular text-v2-text-text-faint">
          {language.t("settings.interface.background.opacity.description")}
        </span>
        <label class="flex items-center gap-3 text-12-regular text-v2-text-text-muted">
          <span class="w-40 shrink-0">{language.t("settings.interface.background.blur", { percent: look().blur })}</span>
          <input
            type="range"
            min="0"
            max="100"
            value={look().blur}
            class="flex-1"
            onInput={(event) => {
              setBackgroundBlur(Number(event.currentTarget.value))
              refresh()
            }}
          />
        </label>
        <div class="flex items-center gap-3 flex-wrap text-12-regular text-v2-text-text-muted">
          <span class="w-40 shrink-0">{language.t("settings.interface.background.fit")}</span>
          <button
            type="button"
            class={chip(look().fit === "fill")}
            onClick={() => {
              setBackgroundFit("fill")
              refresh()
            }}
          >
            {language.t("settings.interface.background.fit.fill")}
          </button>
          <button
            type="button"
            class={chip(look().fit === "fit")}
            onClick={() => {
              setBackgroundFit("fit")
              refresh()
            }}
          >
            {language.t("settings.interface.background.fit.show")}
          </button>
          <Show when={look().image === "video"}>
            <button
              type="button"
              class={chip(false)}
              onClick={() => {
                setBackgroundPaused(!look().paused)
                refresh()
              }}
            >
              {language.t(look().paused ? "settings.interface.background.play" : "settings.interface.background.pause")}
            </button>
          </Show>
        </div>
      </Show>
      <Show when={note()}>{(text) => <span class="text-12-regular text-v2-state-fg-danger">{text()}</span>}</Show>
    </div>
  )
}
