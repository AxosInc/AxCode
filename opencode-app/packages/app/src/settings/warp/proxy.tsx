import { Show, createSignal, onMount } from "solid-js"
import { useLanguage } from "@/runtime/i18n/language"
import { usePlatform } from "@/runtime/platform/platform"
import { chip, field } from "@/settings/controls"

export function ProxySection() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [custom, setCustom] = createSignal("")
  const [url, setUrl] = createSignal("")
  const [note, setNote] = createSignal<{ ok: boolean; text: string } | undefined>()
  const [busy, setBusy] = createSignal(false)
  let file: HTMLInputElement | undefined
  onMount(() => void infinite?.getOptions().then((options) => setCustom(options.custom)))

  const append = (text: string) => setCustom((current) => `${current.trim()}\n${text}`.trim())

  // A URL that ends in a port is a proxy itself; any other URL is a list to download.
  const addUrl = async () => {
    const value = url().trim()
    if (!infinite || !value || busy()) return
    if (/:\d{1,5}\/?$/.test(value)) {
      append(value)
      setUrl("")
      return setNote({ ok: true, text: language.t("settings.warp.proxy.note.added") })
    }
    setBusy(true)
    setNote({ ok: true, text: language.t("settings.warp.proxy.note.downloading") })
    try {
      const fetched = await infinite.fetchList(value)
      if (!fetched.ok) return setNote({ ok: false, text: language.t("settings.warp.proxy.note.downloadFailed") })
      append(fetched.text)
      setUrl("")
      setNote({ ok: true, text: language.t("settings.warp.proxy.note.downloaded") })
    } finally {
      setBusy(false)
    }
  }

  // The service reads its proxy only when it starts, so a change while Proxy is active re-applies the mode.
  const save = async (value: string) => {
    if (!infinite || busy()) return
    setBusy(true)
    setNote({ ok: true, text: language.t("settings.warp.proxy.note.saving") })
    try {
      const options = await infinite.getOptions()
      const saved = await infinite.setOptions({ ...options, custom: value })
      setCustom(saved.custom)
      const count = saved.custom ? saved.custom.split("\n").length : 0
      const skipped = value.split(/[\s,;]+/).filter(Boolean).length - count
      if ((await infinite.getMode()) !== "PROXY")
        return setNote({
          ok: true,
          text: count
            ? language.plural(skipped > 0 ? "settings.warp.proxy.note.savedSkipped" : "settings.warp.proxy.note.saved", count, { skipped })
            : language.t("settings.warp.proxy.note.savedFree"),
        })
      setNote({ ok: true, text: language.t("settings.warp.proxy.note.testing") })
      const applied = await infinite.setMode("PROXY")
      window.dispatchEvent(new Event("infinite-connection"))
      setNote({
        ok: applied.ok,
        text: applied.ok ? language.t("settings.warp.proxy.note.active", { message: applied.message }) : applied.message,
      })
    } catch (error) {
      setNote({ ok: false, text: error instanceof Error ? error.message : String(error) })
    } finally {
      setBusy(false)
    }
  }

  return (
    <section class="flex flex-col gap-5">
      <div class="flex flex-col gap-2">
        <h3 class="text-13-medium text-v2-text-text-base">{language.t("settings.warp.proxy.file.title")}</h3>
        <div class="flex items-center gap-3">
          <button type="button" class={chip(false)} disabled={busy()} onClick={() => file?.click()}>
            {language.t("settings.warp.proxy.file.choose")}
          </button>
          <span class="text-12-regular text-v2-text-text-faint">{language.t("settings.warp.proxy.file.formats")}</span>
        </div>
        <input
          ref={file}
          type="file"
          accept=".txt,.csv,.list,text/plain"
          class="hidden"
          onChange={async (event) => {
            const picked = event.currentTarget.files?.[0]
            event.currentTarget.value = ""
            if (!picked) return
            const text = await picked.text()
            append(text)
            setNote({ ok: true, text: language.t("settings.warp.proxy.note.loaded", { name: picked.name }) })
          }}
        />
      </div>

      <div class="flex flex-col gap-2">
        <h3 class="text-13-medium text-v2-text-text-base">{language.t("settings.warp.proxy.url.title")}</h3>
        <div class="flex gap-2">
          <input
            type="text"
            class={field}
            placeholder={language.t("settings.warp.proxy.url.placeholder")}
            spellcheck={false}
            autocomplete="off"
            value={url()}
            onInput={(event) => setUrl(event.currentTarget.value)}
            onKeyDown={(event) => event.key === "Enter" && void addUrl()}
          />
          <button type="button" class={chip(false)} disabled={busy() || !url().trim()} onClick={() => void addUrl()}>
            {language.t("settings.warp.proxy.url.add")}
          </button>
        </div>
      </div>

      <div class="flex flex-col gap-2">
        <h3 class="text-13-medium text-v2-text-text-base">{language.t("settings.warp.proxy.list.title")}</h3>
        <textarea
          rows={7}
          class={`${field} font-mono resize-y`}
          placeholder={language.t("settings.warp.proxy.list.placeholder")}
          spellcheck={false}
          autocomplete="off"
          value={custom()}
          onInput={(event) => setCustom(event.currentTarget.value)}
        />
      </div>

      <div class="flex items-center gap-3 flex-wrap">
        <button type="button" class={chip(true)} disabled={busy()} onClick={() => void save(custom())}>
          {language.t("settings.warp.proxy.save")}
        </button>
        <button type="button" class={chip(false)} disabled={busy()} onClick={() => void save("")}>
          {language.t("settings.warp.proxy.free")}
        </button>
        <Show when={note()}>
          {(item) => (
            <span class="flex items-center gap-2 min-w-0 text-12-regular text-v2-text-text-muted" role="status">
              <span class="size-2 shrink-0 rounded-full" classList={{ "bg-v2-state-fg-success": item().ok, "bg-v2-state-fg-danger": !item().ok }} />
              <span class="truncate">{item().text}</span>
            </span>
          )}
        </Show>
      </div>
      <p class="text-12-regular text-v2-text-text-faint">{language.t("settings.warp.proxy.hint")}</p>
    </section>
  )
}

export function UsedIpsSection() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [burned, setBurned] = createSignal(0)
  const [note, setNote] = createSignal<string>()
  onMount(() => void infinite?.getOptions().then((options) => setBurned(options.burned)))

  const forget = async () => {
    if (!infinite) return
    const done = await infinite.clearBurned()
    setBurned((await infinite.getOptions()).burned)
    setNote(done.message)
  }

  return (
    <section class="flex flex-col gap-3">
      <div class="flex items-center gap-3">
        <button type="button" class={chip(false)} onClick={() => void forget()}>
          {language.plural("settings.warp.used.forget", burned())}
        </button>
        <Show when={note()}>{(value) => <span class="text-12-regular text-v2-text-text-muted">{value()}</span>}</Show>
      </div>
      <p class="text-12-regular text-v2-text-text-muted">{language.t("settings.warp.used.hint")}</p>
    </section>
  )
}

export function SocksSection() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [text, setText] = createSignal("")
  const [note, setNote] = createSignal<string>()
  onMount(() => void infinite?.getOptions().then((options) => setText(options.socks)))

  const save = async () => {
    if (!infinite) return
    try {
      const options = await infinite.getOptions()
      const saved = await infinite.setOptions({ ...options, socks: text() })
      setText(saved.socks)
      const count = saved.socks ? saved.socks.split("\n").length : 0
      if ((await infinite.getMode()) === "SOCKS") {
        const applied = await infinite.setMode("SOCKS")
        window.dispatchEvent(new Event("infinite-connection"))
        return setNote(
          applied.ok ? language.t("settings.warp.socks.note.active", { message: applied.message }) : applied.message,
        )
      }
      setNote(count ? language.plural("settings.warp.socks.note.saved", count) : language.t("settings.warp.socks.note.cleared"))
    } catch (error) {
      setNote(error instanceof Error ? error.message : String(error))
    }
  }

  return (
    <section class="flex flex-col gap-3">
      <textarea
        rows={5}
        class={`${field} font-mono resize-y`}
        placeholder={language.t("settings.warp.socks.placeholder")}
        spellcheck={false}
        autocomplete="off"
        value={text()}
        onInput={(event) => setText(event.currentTarget.value)}
      />
      <div class="flex items-center gap-3">
        <button type="button" class={chip(true)} onClick={() => void save()}>
          {language.t("settings.warp.socks.save")}
        </button>
        <Show when={note()}>{(value) => <span class="text-12-regular text-v2-text-text-muted">{value()}</span>}</Show>
      </div>
    </section>
  )
}

// Optional URL that changes the IP when opened; Proxy mode calls it before each rotation.
export function ChangeIpSection() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [rotateUrl, setRotateUrl] = createSignal("")
  const [note, setNote] = createSignal<string>()
  onMount(() => void infinite?.getOptions().then((options) => setRotateUrl(options.rotateUrl)))

  const save = async () => {
    if (!infinite) return
    try {
      const options = await infinite.getOptions()
      const saved = await infinite.setOptions({ ...options, rotateUrl: rotateUrl().trim() })
      setRotateUrl(saved.rotateUrl)
      setNote(
        saved.rotateUrl
          ? language.t("settings.warp.changeIp.note.saved")
          : language.t("settings.warp.changeIp.note.cleared"),
      )
    } catch (error) {
      setNote(error instanceof Error ? error.message : String(error))
    }
  }

  return (
    <Show when={infinite}>
      <div class="flex flex-col gap-3">
        <h3 class="text-13-medium text-v2-text-text-base">{language.t("settings.warp.changeIp.title")}</h3>
        <p class="text-13-regular text-v2-text-text-muted">{language.t("settings.warp.changeIp.description")}</p>
        <input
          type="text"
          class={field}
          placeholder="https://provider.example/rotate?key=…"
          spellcheck={false}
          autocomplete="off"
          value={rotateUrl()}
          onInput={(event) => setRotateUrl(event.currentTarget.value)}
        />
        <div class="flex items-center gap-3">
          <button type="button" class={chip(true)} onClick={() => void save()}>
            {language.t("settings.warp.changeIp.save")}
          </button>
          <Show when={note()}>
            <span class="text-12-regular text-v2-text-text-faint">{note()}</span>
          </Show>
        </div>
      </div>
    </Show>
  )
}

export function VpnLocationsSection() {
  const language = useLanguage()
  const infinite = usePlatform().infinite
  const [locations, setLocations] = createSignal("")
  const [note, setNote] = createSignal<string>()
  onMount(() => void infinite?.getOptions().then((options) => setLocations(options.vpnLocations)))

  const save = async () => {
    if (!infinite) return
    try {
      const options = await infinite.getOptions()
      const saved = await infinite.setOptions({ ...options, vpnLocations: locations() })
      setLocations(saved.vpnLocations)
      setNote(language.t("settings.warp.vpn.note.saved"))
    } catch (error) {
      setNote(error instanceof Error ? error.message : String(error))
    }
  }

  return (
    <Show when={infinite}>
      <div class="flex flex-col gap-3">
        <input
          type="text"
          class={field}
          placeholder="Mullvad: se, de, nl   Windscribe: US-East, UK"
          spellcheck={false}
          autocomplete="off"
          value={locations()}
          onInput={(event) => setLocations(event.currentTarget.value)}
        />
        <div class="flex items-center gap-3">
          <button type="button" class={chip(true)} onClick={() => void save()}>
            {language.t("settings.warp.vpn.save")}
          </button>
          <Show when={note()}>
            <span class="text-12-regular text-v2-text-text-faint">{note()}</span>
          </Show>
        </div>
      </div>
    </Show>
  )
}
