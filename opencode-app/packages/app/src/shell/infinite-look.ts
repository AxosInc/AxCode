import { animationOn, applyAnimation, destroy as destroyAnimation, setAnimation } from "./background-animation"

const KEY_IMAGE = "infinite-bg"
const KEY_OPACITY = "infinite-bg-opacity"
const KEY_DIALOG_OPACITY = "infinite-dialog-opacity"
const MAX_SIDE = 1920
const KEY_FIT = "infinite-bg-fit"
const KEY_BLUR = "infinite-bg-blur"
const KEY_PAUSED = "infinite-bg-paused"
const KEY_ACCENT = "infinite-accent-color"
const ACCENTS = [
  "--v2-text-text-accent",
  "--v2-text-text-accent-hover",
  "--v2-icon-icon-accent",
  "--v2-icon-icon-accent-hover",
]
const VIDEO = "video"
const SURFACES = ["base", "deep", "layer-01", "layer-02", "layer-03", "layer-04"].map(
  (name) => `--v2-background-bg-${name}`,
)
const FILLS = [
  ...["button-neutral", "accent", "code-path"].map((name) => `--v2-background-bg-${name}`),
  "--background-base",
  "--background-weak",
  "--background-strong",
  "--background-stronger",
  "--input-base",
  ...["base", "base-hover", "base-active", "weak", "weaker", "strong", "hover", "float-base"].map(
    (name) => `--surface-${name}`,
  ),
  ...[
    "base",
    "base-hover",
    "base-active",
    "strong",
    "strong-hover",
    "stronger",
    "stronger-hover",
    "stronger-non-alpha",
  ].map((name) => `--surface-raised-${name}`),
  ...["base", "base-hover", "strong", "strong-hover"].map((name) => `--surface-inset-${name}`),
]
const PAINTED = [...SURFACES, ...FILLS]

const TEXTS: [string, number][] = [
  ["--v2-text-text-base", 100],
  ["--text-base", 100],
  ["--text-strong", 100],
  ["--text-stronger", 100],
  ["--v2-text-text-muted", 72],
  ["--text-weak", 72],
  ["--v2-text-text-faint", 52],
  ["--text-weaker", 52],
  ["--v2-icon-icon-base", 100],
  ["--v2-icon-icon-muted", 72],
  ["--v2-icon-icon-faint", 52],
]
const KEY_TEXT = "infinite-text-color"
const KEY_RAINBOW = "infinite-rainbow"
const KEY_COMPOSER_COLOR = "infinite-composer-color"
const KEY_COMPOSER_OPACITY = "infinite-composer-opacity"
const KEY_COMPOSER_BORDER = "infinite-composer-border"
const KEY_COMPOSER_RADIUS = "infinite-composer-radius"
const KEY_COMPOSER_OUTLINE_WIDTH = "infinite-composer-outline-width"
const KEY_RECOVERY_COLOR = "infinite-recovery-color"
const KEY_RECOVERY_OPACITY = "infinite-recovery-opacity"
const COMPOSER_RADIUS_DEFAULT = 10
const COMPOSER_RADIUS_MAX = 32
const COMPOSER_OUTLINE_WIDTH_DEFAULT = 2
const COMPOSER_OUTLINE_WIDTH_MAX = 4
export type RainbowTarget = "text" | "background"

const read = (key: string) => {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

export const getBackground = () => ({
  image: read(KEY_IMAGE) ?? "",
  opacity: clampOpacity(Number(read(KEY_OPACITY) ?? 78)),
  fit: read(KEY_FIT) === "fit" ? ("fit" as const) : ("fill" as const),
  blur: Math.min(100, Math.max(0, Math.round(Number(read(KEY_BLUR) ?? 0)) || 0)),
  paused: read(KEY_PAUSED) === "true",
  animation: animationOn(),
})

const clampOpacity = (value: number) => (Number.isFinite(value) ? Math.min(100, Math.max(0, Math.round(value))) : 78)

let observer: MutationObserver | undefined
let flowing = false
let lastDrift = -1
let surfaceAlpha = 100
const RAINBOW_SURFACES = { dark: [15, 11, 18, 22, 26, 30], light: [96, 93, 91, 88, 85, 82] }

export const getTextColor = () => {
  const value = read(KEY_TEXT) ?? ""
  return /^#[0-9a-f]{6}$/i.test(value) ? value : ""
}

export const getComposerColor = () => {
  const value = read(KEY_COMPOSER_COLOR) ?? ""
  return /^#[0-9a-f]{6}$/i.test(value) ? value : ""
}

export const getComposerOpacity = () => {
  const value = Number(read(KEY_COMPOSER_OPACITY) ?? 100)
  return Number.isFinite(value) ? Math.min(100, Math.max(0, Math.round(value))) : 100
}

export const getComposerRadius = () => {
  const value = Number(read(KEY_COMPOSER_RADIUS) ?? COMPOSER_RADIUS_DEFAULT)
  return Number.isFinite(value) ? Math.min(COMPOSER_RADIUS_MAX, Math.max(0, Math.round(value))) : COMPOSER_RADIUS_DEFAULT
}

export function setComposerRadius(value: number) {
  const next = Number.isFinite(value)
    ? Math.min(COMPOSER_RADIUS_MAX, Math.max(0, Math.round(value)))
    : COMPOSER_RADIUS_DEFAULT
  try {
    if (next === COMPOSER_RADIUS_DEFAULT) localStorage.removeItem(KEY_COMPOSER_RADIUS)
    else localStorage.setItem(KEY_COMPOSER_RADIUS, String(next))
  } catch {}
  paintComposer()
}

export const getComposerOutlineWidth = () => {
  const value = Number(read(KEY_COMPOSER_OUTLINE_WIDTH) ?? COMPOSER_OUTLINE_WIDTH_DEFAULT)
  return Number.isFinite(value)
    ? Math.min(COMPOSER_OUTLINE_WIDTH_MAX, Math.max(1, Math.round(value)))
    : COMPOSER_OUTLINE_WIDTH_DEFAULT
}

export function setComposerOutlineWidth(value: number) {
  const next = Number.isFinite(value)
    ? Math.min(COMPOSER_OUTLINE_WIDTH_MAX, Math.max(1, Math.round(value)))
    : COMPOSER_OUTLINE_WIDTH_DEFAULT
  try {
    if (next === COMPOSER_OUTLINE_WIDTH_DEFAULT) localStorage.removeItem(KEY_COMPOSER_OUTLINE_WIDTH)
    else localStorage.setItem(KEY_COMPOSER_OUTLINE_WIDTH, String(next))
  } catch {}
  paintComposer()
}

function paintComposer() {
  const root = document.documentElement
  paintComposerRadius()
  const color = getComposerColor()
  const opacity = getComposerOpacity()
  if (!color && opacity === 100) {
    root.style.removeProperty("--infinite-composer-bg")
    paintComposerBorder(opacity)
    return
  }
  paintComposerBorder(opacity)
  const base = color || "var(--v2-background-bg-base)"
  root.style.setProperty(
    "--infinite-composer-bg",
    opacity === 100 ? base : `color-mix(in srgb, ${base} ${opacity}%, transparent)`,
  )
}

function paintComposerRadius() {
  const root = document.documentElement
  const radius = getComposerRadius()
  if (radius === COMPOSER_RADIUS_DEFAULT) root.style.removeProperty("--infinite-composer-radius")
  else root.style.setProperty("--infinite-composer-radius", `${radius}px`)
}

export const getComposerBorder = () => {
  const value = read(KEY_COMPOSER_BORDER) ?? ""
  return /^#[0-9a-f]{6}$/i.test(value) ? value : ""
}

function paintComposerBorder(opacity: number) {
  const root = document.documentElement
  const color = getComposerBorder()
  if (!color) {
    root.style.removeProperty("--infinite-composer-outline")
    return
  }
  root.style.setProperty(
    "--infinite-composer-outline",
    `${getComposerOutlineWidth()}px solid color-mix(in srgb, ${color} ${Math.max(opacity, 40)}%, transparent)`,
  )
}

export function setComposerBorder(color: string) {
  try {
    if (/^#[0-9a-f]{6}$/i.test(color)) localStorage.setItem(KEY_COMPOSER_BORDER, color)
    else localStorage.removeItem(KEY_COMPOSER_BORDER)
  } catch {}
  paintComposer()
}

export function setComposerColor(color: string) {
  try {
    if (/^#[0-9a-f]{6}$/i.test(color)) localStorage.setItem(KEY_COMPOSER_COLOR, color)
    else localStorage.removeItem(KEY_COMPOSER_COLOR)
  } catch {}
  paintComposer()
}

export function setComposerOpacity(value: number) {
  const next = Number.isFinite(value) ? Math.min(100, Math.max(0, Math.round(value))) : 100
  try {
    localStorage.setItem(KEY_COMPOSER_OPACITY, String(next))
  } catch {}
  paintComposer()
}

export const getRecoveryColor = () => {
  const value = read(KEY_RECOVERY_COLOR) ?? ""
  return /^#[0-9a-f]{6}$/i.test(value) ? value : ""
}

export const getRecoveryOpacity = () => {
  const value = Number(read(KEY_RECOVERY_OPACITY) ?? 100)
  return Number.isFinite(value) ? Math.min(100, Math.max(0, Math.round(value))) : 100
}

function paintRecovery() {
  const root = document.documentElement
  const color = getRecoveryColor()
  const opacity = getRecoveryOpacity()
  if (!color && opacity === 100) {
    root.style.removeProperty("--infinite-recovery-bg")
    root.style.removeProperty("--infinite-recovery-border")
    return
  }
  const base = color || "var(--v2-state-bg-danger)"
  const border = color || "var(--v2-state-border-danger)"
  const mix = (value: string) => (opacity === 100 ? value : `color-mix(in srgb, ${value} ${opacity}%, transparent)`)
  root.style.setProperty("--infinite-recovery-bg", mix(base))
  root.style.setProperty("--infinite-recovery-border", mix(border))
}

export function setRecoveryColor(color: string) {
  try {
    if (/^#[0-9a-f]{6}$/i.test(color)) localStorage.setItem(KEY_RECOVERY_COLOR, color)
    else localStorage.removeItem(KEY_RECOVERY_COLOR)
  } catch {}
  paintRecovery()
}

export function setRecoveryOpacity(value: number) {
  const next = Number.isFinite(value) ? Math.min(100, Math.max(0, Math.round(value))) : 100
  try {
    localStorage.setItem(KEY_RECOVERY_OPACITY, String(next))
  } catch {}
  paintRecovery()
}

function paintText(color: string | undefined) {
  const root = document.documentElement
  for (const [name, share] of TEXTS) {
    if (!color) root.style.removeProperty(name)
    else root.style.setProperty(name, share === 100 ? color : `color-mix(in srgb, ${color} ${share}%, transparent)`)
  }
}

export function setTextColor(color: string) {
  try {
    if (/^#[0-9a-f]{6}$/i.test(color)) localStorage.setItem(KEY_TEXT, color)
    else localStorage.removeItem(KEY_TEXT)
  } catch {}
  paintText(getTextColor() || undefined)
}

export function applyBackground() {
  paintComposer()
  paintRecovery()
  paintAccent()
  const root = document.documentElement
  const look = getBackground()
  for (const name of PAINTED) root.style.removeProperty(name)
  const picture = look.image || look.animation
  const frame = [document.body, document.getElementById("root")]
  for (const element of frame) element?.style.setProperty("background-color", picture ? "transparent" : "")
  surfaceAlpha = 100
  const solid = getComputedStyle(root)
  paintSettings(PAINTED.map((name) => [name, solid.getPropertyValue(name).trim()]))
  applyAnimation()
  paintWallpaper(look)
  if (!picture) return
  const alpha = Math.round((1 - Math.sqrt(1 - look.opacity / 100)) * 100)
  surfaceAlpha = alpha
  for (const name of PAINTED) {
    const value = solid.getPropertyValue(name).trim()
    if (value) root.style.setProperty(name, `color-mix(in srgb, ${value} ${alpha}%, transparent)`)
  }
}

function paintSettings(fills: string[][]) {
  const alpha = getDialogOpacity()
  const style =
    document.getElementById("infinite-settings-look") ??
    document.head.appendChild(Object.assign(document.createElement("style"), { id: "infinite-settings-look" }))
  style.textContent = `.settings-screen {${fills
    .filter(([, value]) => value)
    .map(([name, value]) => `${name}: color-mix(in srgb, ${value} ${alpha}%, transparent);`)
    .join("")}}`
}

function paintWallpaper(look: ReturnType<typeof getBackground>) {
  const existing = document.getElementById("infinite-wallpaper")
  if (!look.image || look.animation) {
    existing?.remove()
    return
  }
  const tag = look.image === VIDEO ? "VIDEO" : "DIV"
  if (existing && existing.tagName !== tag) existing.remove()
  const layer = document.getElementById("infinite-wallpaper") ?? createLayer(tag)
  Object.assign(layer.style, {
    position: "fixed",
    inset: look.blur ? `-${look.blur / 2}px` : "0",
    zIndex: "-1",
    pointerEvents: "none",
    filter: look.blur ? `blur(${look.blur / 5}px)` : "",
    backgroundImage: tag === "DIV" ? `url("${look.image}")` : "",
    backgroundSize: look.fit === "fit" ? "contain" : "cover",
    backgroundPosition: "center",
    backgroundRepeat: "no-repeat",
    objectFit: look.fit === "fit" ? "contain" : "cover",
    width: look.blur ? `calc(100% + ${look.blur}px)` : "100%",
    height: look.blur ? `calc(100% + ${look.blur}px)` : "100%",
  })
  if (!(layer instanceof HTMLVideoElement)) return
  if (layer.src) {
    if (look.paused) layer.pause()
    else void layer.play().catch(() => {})
    return
  }
  Object.assign(layer, { muted: true, loop: true, autoplay: !look.paused, playsInline: true })
  void loadVideo().then((blob) => {
    if (blob && layer.isConnected && !layer.src) layer.src = URL.createObjectURL(blob)
  })
}

export async function setBackgroundFile(file: File): Promise<string | undefined> {
  if (file.type.startsWith("video/")) {
    const saved = await saveVideo(file).then(
      () => true,
      () => false,
    )
    if (!saved) return "Could not keep that video in the app's storage."
    document.getElementById("infinite-wallpaper")?.remove()
    try {
      localStorage.setItem(KEY_IMAGE, VIDEO)
    } catch {}
    applyBackground()
    return
  }
  if (!file.type.startsWith("image/")) return "That file is not an image or a video."
  if (file.type === "image/gif") {
    try {
      localStorage.setItem(KEY_IMAGE, await readDataUrl(file))
    } catch {
      return "Could not use that GIF (GIFs are kept as they are, so they must be under about 3 MB)."
    }
    applyBackground()
    return
  }
  try {
    const bitmap = await createImageBitmap(file)
    const scale = Math.min(1, MAX_SIDE / Math.max(bitmap.width, bitmap.height))
    const canvas = document.createElement("canvas")
    canvas.width = Math.max(1, Math.round(bitmap.width * scale))
    canvas.height = Math.max(1, Math.round(bitmap.height * scale))
    canvas.getContext("2d")!.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
    bitmap.close()
    localStorage.setItem(KEY_IMAGE, canvas.toDataURL("image/jpeg", 0.85))
  } catch {
    return "Could not use that image (too big for the app's storage, or not a readable picture)."
  }
  applyBackground()
}

const readDataUrl = (file: File) =>
  new Promise<string>((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result))
    reader.onerror = () => reject(reader.error)
    reader.readAsDataURL(file)
  })

export function clearBackground() {
  try {
    localStorage.removeItem(KEY_IMAGE)
  } catch {}
  void saveVideo(undefined).catch(() => {})
  if (animationOn()) setAnimation({ mode: "none" })
  destroyAnimation()
  applyBackground()
}

export function setBackgroundPaused(paused: boolean) {
  try {
    localStorage.setItem(KEY_PAUSED, String(paused))
  } catch {}
  applyBackground()
}

export const getAccentColor = () => {
  const value = read(KEY_ACCENT) ?? ""
  return /^#[0-9a-f]{6}$/i.test(value) ? value : ""
}

export function setAccentColor(color: string) {
  try {
    if (/^#[0-9a-f]{6}$/i.test(color)) localStorage.setItem(KEY_ACCENT, color)
    else localStorage.removeItem(KEY_ACCENT)
  } catch {}
  paintAccent()
}

function paintAccent() {
  const root = document.documentElement
  const color = getAccentColor()
  for (const name of ACCENTS) {
    if (color) root.style.setProperty(name, color)
    else root.style.removeProperty(name)
  }
}

const LOOK_FILE: [string, string][] = [
  ["dialogOpacity", KEY_DIALOG_OPACITY],
  ["bgOpacity", KEY_OPACITY],
  ["bgBlur", KEY_BLUR],
  ["bgFit", KEY_FIT],
  ["bgPaused", KEY_PAUSED],
  ["textColor", KEY_TEXT],
  ["accentColor", KEY_ACCENT],
  ["composerColor", KEY_COMPOSER_COLOR],
  ["composerOpacity", KEY_COMPOSER_OPACITY],
  ["composerBorder", KEY_COMPOSER_BORDER],
  ["composerRadius", KEY_COMPOSER_RADIUS],
  ["composerOutlineWidth", KEY_COMPOSER_OUTLINE_WIDTH],
  ["recoveryColor", KEY_RECOVERY_COLOR],
  ["recoveryOpacity", KEY_RECOVERY_OPACITY],
  ["rainbowTarget", KEY_RAINBOW],
]

export function exportLook() {
  const look = Object.fromEntries(
    LOOK_FILE.flatMap(([name, key]) => {
      const value = read(key)
      if (value === null) return []
      const number = Number(value)
      return [
        [
          name,
          value === "true" || value === "false"
            ? value === "true"
            : value !== "" && Number.isFinite(number)
              ? number
              : value,
        ],
      ]
    }),
  )
  const link = Object.assign(document.createElement("a"), {
    href: URL.createObjectURL(new Blob([JSON.stringify(look, null, 2)], { type: "application/json" })),
    download: "opencode-look.json",
  })
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 1000)
}

export async function importLook(file: File): Promise<string | undefined> {
  const look = await file
    .text()
    .then((text) => JSON.parse(text) as unknown)
    .catch(() => undefined)
  if (!look || typeof look !== "object" || Array.isArray(look)) return "That file is not a saved look."
  const values = look as Record<string, unknown>
  try {
    for (const [name, key] of LOOK_FILE) {
      const value = values[name]
      if (typeof value === "string" || typeof value === "number" || typeof value === "boolean")
        localStorage.setItem(key, String(value))
    }
  } catch {
    return "Could not apply that look."
  }
  restoreLook()
}

export const LOOK_PRESETS = ["default", "midnight", "paper", "terminal", "warm"] as const

export type LookPreset = (typeof LOOK_PRESETS)[number]

interface LookPalette {
  readonly accent: string
  readonly text: string
  readonly composer: string
  readonly composerBorder: string
  readonly composerOpacity: number
  readonly composerRadius: number
  readonly composerOutlineWidth: number
  readonly recovery: string
  readonly recoveryOpacity: number
  readonly dialogOpacity: number
}

const DEFAULT_PALETTE: LookPalette = {
  accent: "",
  text: "",
  composer: "",
  composerBorder: "",
  composerOpacity: 100,
  composerRadius: COMPOSER_RADIUS_DEFAULT,
  composerOutlineWidth: COMPOSER_OUTLINE_WIDTH_DEFAULT,
  recovery: "",
  recoveryOpacity: 100,
  dialogOpacity: 95,
}

const LOOK_PALETTES: Record<LookPreset, { dark: LookPalette; light: LookPalette }> = {
  default: { dark: DEFAULT_PALETTE, light: DEFAULT_PALETTE },
  midnight: {
    dark: {
      accent: "#60a5fa",
      text: "#dbeafe",
      composer: "#0b1220",
      composerBorder: "#3b82f6",
      composerOpacity: 88,
      composerRadius: 16,
      composerOutlineWidth: 2,
      recovery: "#0f172a",
      recoveryOpacity: 90,
      dialogOpacity: 94,
    },
    light: {
      accent: "#2563eb",
      text: "#1e3a8a",
      composer: "#eff6ff",
      composerBorder: "#93c5fd",
      composerOpacity: 92,
      composerRadius: 16,
      composerOutlineWidth: 2,
      recovery: "#eff6ff",
      recoveryOpacity: 92,
      dialogOpacity: 94,
    },
  },
  paper: {
    dark: {
      accent: "#fbbf24",
      text: "#fef3c7",
      composer: "#292524",
      composerBorder: "#78716c",
      composerOpacity: 94,
      composerRadius: 8,
      composerOutlineWidth: 1,
      recovery: "#1c1917",
      recoveryOpacity: 94,
      dialogOpacity: 96,
    },
    light: {
      accent: "#b45309",
      text: "#1c1917",
      composer: "#faf7f2",
      composerBorder: "#d6d3d1",
      composerOpacity: 96,
      composerRadius: 8,
      composerOutlineWidth: 1,
      recovery: "#fef2f2",
      recoveryOpacity: 96,
      dialogOpacity: 96,
    },
  },
  terminal: {
    dark: {
      accent: "#22c55e",
      text: "#bbf7d0",
      composer: "#052e16",
      composerBorder: "#15803d",
      composerOpacity: 100,
      composerRadius: 2,
      composerOutlineWidth: 1,
      recovery: "#450a0a",
      recoveryOpacity: 100,
      dialogOpacity: 100,
    },
    light: {
      accent: "#15803d",
      text: "#052e16",
      composer: "#f0fdf4",
      composerBorder: "#16a34a",
      composerOpacity: 100,
      composerRadius: 2,
      composerOutlineWidth: 1,
      recovery: "#fef2f2",
      recoveryOpacity: 100,
      dialogOpacity: 100,
    },
  },
  warm: {
    dark: {
      accent: "#fb923c",
      text: "#ffedd5",
      composer: "#431407",
      composerBorder: "#c2410c",
      composerOpacity: 86,
      composerRadius: 20,
      composerOutlineWidth: 2,
      recovery: "#3b0a0a",
      recoveryOpacity: 88,
      dialogOpacity: 90,
    },
    light: {
      accent: "#ea580c",
      text: "#7c2d12",
      composer: "#fff7ed",
      composerBorder: "#fb923c",
      composerOpacity: 92,
      composerRadius: 20,
      composerOutlineWidth: 2,
      recovery: "#fff1f2",
      recoveryOpacity: 92,
      dialogOpacity: 90,
    },
  },
}

export function applyLookPreset(name: LookPreset) {
  const scheme = document.documentElement.dataset.colorScheme === "light" ? "light" : "dark"
  const palette = LOOK_PALETTES[name][scheme]
  setAccentColor(palette.accent)
  setTextColor(palette.text)
  setComposerColor(palette.composer)
  setComposerBorder(palette.composerBorder)
  setComposerOpacity(palette.composerOpacity)
  setComposerRadius(palette.composerRadius)
  setComposerOutlineWidth(palette.composerOutlineWidth)
  setRecoveryColor(palette.recovery)
  setRecoveryOpacity(palette.recoveryOpacity)
  setDialogOpacity(palette.dialogOpacity)
  restoreLook()
}

export function resetLook() {
  try {
    for (const [, key] of LOOK_FILE) localStorage.removeItem(key)
  } catch {}
  restoreLook()
}

export function setBackgroundFit(fit: "fill" | "fit") {
  try {
    localStorage.setItem(KEY_FIT, fit)
  } catch {}
  applyBackground()
}

export function setBackgroundBlur(value: number) {
  try {
    localStorage.setItem(KEY_BLUR, String(Math.min(100, Math.max(0, Math.round(value) || 0))))
  } catch {}
  applyBackground()
}

function createLayer(tag: string) {
  const layer = Object.assign(document.createElement(tag.toLowerCase()), { id: "infinite-wallpaper" })
  document.body.prepend(layer)
  return layer
}

function videoStore<T>(run: (store: IDBObjectStore) => IDBRequest<T>) {
  return new Promise<T>((resolve, reject) => {
    const open = indexedDB.open("infinite-look", 1)
    open.onupgradeneeded = () => open.result.createObjectStore("files")
    open.onerror = () => reject(open.error)
    open.onsuccess = () => {
      const request = run(open.result.transaction("files", "readwrite").objectStore("files"))
      request.onsuccess = () => resolve(request.result)
      request.onerror = () => reject(request.error)
    }
  })
}
const saveVideo = (file: Blob | undefined) =>
  file ? videoStore((store) => store.put(file, "background")) : videoStore((store) => store.delete("background"))
const loadVideo = () => videoStore<Blob | undefined>((store) => store.get("background")).catch(() => undefined)

export const getDialogOpacity = () => clampOpacity(Number(read(KEY_DIALOG_OPACITY) ?? 95))

export function setDialogOpacity(value: number) {
  try {
    localStorage.setItem(KEY_DIALOG_OPACITY, String(clampOpacity(value)))
  } catch {}
  applyBackground()
}

export function setBackgroundOpacity(value: number) {
  try {
    localStorage.setItem(KEY_OPACITY, String(clampOpacity(value)))
  } catch {}
  applyBackground()
}

export const getRainbow = (): RainbowTarget => (read(KEY_RAINBOW) === "background" ? "background" : "text")

export function setRainbow(target: RainbowTarget) {
  try {
    localStorage.setItem(KEY_RAINBOW, target)
  } catch {}
  restoreLook()
}

function restoreLook() {
  lastDrift = -1
  paintText(getTextColor() || undefined)
  applyBackground()
}

function tickRainbow() {
  const root = document.documentElement
  if (root.dataset.theme !== "rainbow") {
    if (!flowing) return
    flowing = false
    restoreLook()
    return
  }
  flowing = true
  const dark = root.dataset.colorScheme === "dark"
  const drift = Math.floor(Date.now() / 500) % 360
  if (drift === lastDrift) return
  lastDrift = drift
  if (getRainbow() === "background") {
    RAINBOW_SURFACES[dark ? "dark" : "light"].forEach((light, index) => {
      const surface = `hsl(${drift} ${dark ? 60 : 80}% ${light}%)`
      root.style.setProperty(
        SURFACES[index]!,
        surfaceAlpha === 100 ? surface : `color-mix(in srgb, ${surface} ${surfaceAlpha}%, transparent)`,
      )
    })
    return
  }
  if (!getTextColor()) paintText(`hsl(${(drift + 180) % 360} 90% ${dark ? 82 : 26}%)`)
}

export function initLook() {
  if (observer) return
  paintComposer()
  paintRecovery()
  applyBackground()
  paintText(getTextColor() || undefined)
  observer = new MutationObserver(() => applyBackground())
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "data-color-scheme"] })
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return
  setInterval(tickRainbow, 90)
}
