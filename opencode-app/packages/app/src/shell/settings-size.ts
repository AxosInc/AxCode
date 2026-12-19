const SIZE_KEY = "opencode.infinite.settings-size"
const SIZE_DEFAULT = { width: 1120, height: 840 }
const SIZE_MIN = { width: 420, height: 320 }
// The size this window shipped with before it was made bigger counts as untouched.
const SIZE_LEGACY = { width: 720, height: 640 }

export const settingsSizeDefault = SIZE_DEFAULT
export const settingsSizeMin = SIZE_MIN

export function readSettingsSize() {
  try {
    const raw = localStorage.getItem(SIZE_KEY)
    if (!raw) return SIZE_DEFAULT
    const parsed = JSON.parse(raw) as { width?: number; height?: number }
    const width = Number(parsed.width)
    const height = Number(parsed.height)
    if (!Number.isFinite(width) || !Number.isFinite(height)) return SIZE_DEFAULT
    if (width === SIZE_LEGACY.width && height === SIZE_LEGACY.height) return SIZE_DEFAULT
    return { width, height }
  } catch {
    return SIZE_DEFAULT
  }
}

export function writeSettingsSize(size: { width: number; height: number }) {
  try {
    localStorage.setItem(SIZE_KEY, JSON.stringify(size))
    return true
  } catch {
    return false
  }
}

// Never bigger than the app window, so the close button and the tabs stay on screen.
export function applySettingsSize(size: { width: number; height: number }) {
  const container = document.querySelector(".infinite-settings")
  if (!(container instanceof HTMLElement)) return
  container.style.width = `${Math.min(size.width, window.innerWidth - 32)}px`
  container.style.height = `${Math.min(size.height, window.innerHeight - 32)}px`
}
