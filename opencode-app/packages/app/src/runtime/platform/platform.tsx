import { createSimpleContext } from "@axcode/ui/context"
import type { AsyncStorage, SyncStorage } from "@solid-primitives/storage"
import type { Accessor } from "solid-js"
import type { DesktopMenuAction, DesktopZoomLevel } from "@/shell/commands/desktop-menu"
import type { DraftStore } from "@/runtime/persistence/drafts"
import type { Bridge } from "@axcode/plugin/gui/host"

type PickerPaths = string | string[] | null

type OpenDirectoryPickerOptions = { title?: string; multiple?: boolean }

type OpenAttachmentPickerOptions = {
  title?: string
  multiple?: boolean
  accept?: string[]
  extensions?: string[]
  defaultPath?: string
}

type OpenFilePathPickerOptions = { title?: string; multiple?: boolean; extensions?: string[] }

type SaveFilePickerOptions = { title?: string; defaultPath?: string }

export type InfiniteAgentsMd = {
  enabled: boolean
  custom: boolean
  content: string
  max: number
  maxPresets: number
  file: string
  active: string
  localFolder: string
  bundled: { id: string; name: string; length: number }[]
  presets: { id: string; name: string; length: number }[]
}

type PlatformName = "web" | "desktop"

type DesktopOS = "macos" | "windows" | "linux"

export type FatalRendererErrorLog = {
  error: string
  url: string
  version?: string
  platform: PlatformName
  os?: DesktopOS
}

type PlatformBase = {
  requestMicrophone?(): Promise<boolean>
  setVoiceCallActive?(active: boolean): Promise<void>
  version?: string

  openExternal(url: string): void

  openBrowser?(url: string): Promise<boolean>

  openPath?(path: string, app?: string): Promise<void>

  openLocalFile?(url: string): void

  revealPath?(path: string): Promise<boolean>

  restart(): Promise<void>

  notify(
    title: string,
    description?: string,
    onClick?: () => void,
    options?: { tag?: string; detail?: string },
  ): Promise<void>

  dismissNotification?(tag: string): void

  requestAttention?(): Promise<void>

  openAttachmentPickerDialog?<Value>(
    opts: OpenAttachmentPickerOptions,
    onFile: (file: File) => Promise<Value>,
  ): Promise<void>

  openFilePathPickerDialog?(opts: OpenFilePathPickerOptions): Promise<string[] | null>

  getPathForFile?(file: File): string

  startFileDrag?(path: string): Promise<boolean>

  onDeepLinks?(listener: (urls: string[]) => void): () => void

  onDragCancel?(callback: () => void): () => void

  onSystemResume?(callback: () => void): () => void

  saveFile?(opts: SaveFilePickerOptions, content: string): Promise<boolean>

  storage?: (name?: string) => SyncStorage | AsyncStorage

  draftStore?: DraftStore

  fetch?: typeof fetch

  webviewZoom?: Accessor<number>

  zoomLevel?: Accessor<DesktopZoomLevel>

  setZoomLevel?(level: DesktopZoomLevel): Promise<void>

  windowFullscreen?: Accessor<boolean>

  setTrafficLightsPosition?(position: { x: number; y: number }): Promise<void>

  getPinchZoomEnabled?(): Promise<boolean> | boolean

  setPinchZoomEnabled?(enabled: boolean): Promise<void> | void

  getSpellcheckEnabled?(): Promise<boolean>

  setSpellcheckEnabled?(enabled: boolean): Promise<void>

  getSmoothScrollingEnabled?(): Promise<boolean>

  setSmoothScrollingEnabled?(enabled: boolean): Promise<void>

  getKeepServiceRunning?(): Promise<boolean>

  setKeepServiceRunning?(enabled: boolean): Promise<void>

  infinite?: {
    diagnosticsLogs?: () => Promise<string>
    getMode(): Promise<"WARP" | "TOR" | "PROXY" | "SOCKS" | "MULLVAD" | "WINDSCRIBE" | "PSIPHON" | "LANTERN" | "URNETWORK" | "NONE">
    setMode(mode: "AUTO" | "WARP" | "TOR" | "PROXY" | "SOCKS" | "MULLVAD" | "WINDSCRIBE" | "PSIPHON" | "LANTERN" | "URNETWORK" | "NONE"): Promise<{ ok: boolean; message: string; ip?: string }>
    newIp(): Promise<{ ok: boolean; message: string; ip?: string }>
    stop(): Promise<{ ok: boolean; message: string; ip?: string }>
    providersStatus(): Promise<{ deepai: boolean; deepaiKey: boolean; omniroute: boolean; omnirouteKey: boolean; omnirouteUrl: string }>
    providersSave(input: { deepaiKey: string; omnirouteUrl: string; omnirouteKey: string }): Promise<{ ok: boolean; message: string; ip?: string }>
    providersDeepAILogin(): Promise<{ ok: boolean; message: string; ip?: string }>
    getOptions(): Promise<{ auto: boolean; country: string; custom: string; fast: boolean; attempts: number; rotateUrl: string; vpnLocations: string; socks: string; warpEngine: string; warpStable?: boolean; rotateForever?: boolean; autoResumeGoal?: boolean; burned: number; autoRoute?: boolean; contextLimit?: number | null }>
    setOptions(options: { auto: boolean; country: string; custom: string; fast: boolean; attempts: number; rotateUrl: string; vpnLocations: string; socks: string; warpEngine: string; warpStable?: boolean; rotateForever?: boolean; autoResumeGoal?: boolean; burned: number; contextLimit?: number | null }): Promise<{ auto: boolean; country: string; custom: string; fast: boolean; attempts: number; rotateUrl: string; vpnLocations: string; socks: string; warpEngine: string; warpStable?: boolean; rotateForever?: boolean; autoResumeGoal?: boolean; burned: number; contextLimit?: number | null }>
    checkIp(): Promise<{ ok: boolean; message: string; ip?: string }>
    autoRotate(sessionID: string): Promise<void>
    fetchList(url: string): Promise<{ ok: boolean; text: string }>
    agentsMdState(): Promise<InfiniteAgentsMd>
    agentsMdSetEnabled(enabled: boolean): Promise<InfiniteAgentsMd>
    agentsMdSetContent(content: string): Promise<InfiniteAgentsMd>
    agentsMdReset(): Promise<InfiniteAgentsMd>
    agentsMdSavePreset(name: string, content: string): Promise<InfiniteAgentsMd>
    agentsMdDeletePreset(id: string): Promise<InfiniteAgentsMd>
    agentsMdPresetContent(id: string): Promise<{ content: string }>
    dictate(): Promise<{ ok: boolean; message: string }>
    clearBurned(): Promise<{ ok: boolean; message: string }>
    toolPlan(
      tool: "WARP" | "WIREGUARD" | "MULLVAD" | "WINDSCRIBE" | "PSIPHON" | "LANTERN",
    ): Promise<{ installed: boolean; url?: string; publisher?: string }>
    toolInstall(tool: "WARP" | "WIREGUARD", confirmed: boolean): Promise<{ ok: boolean; message: string }>
    getTokenStats?(): Promise<{
      allTime: { input: number; output: number; reasoning: number; cacheRead: number; cacheWrite: number; total: number }
      ip: string
      ipTokens: { input: number; output: number; reasoning: number; cacheRead: number; cacheWrite: number; total: number }
      ipCount: number
    }>
  }

  runDesktopMenuAction?(action: DesktopMenuAction): Promise<void> | void

  checkAppExists?(appName: string): Promise<boolean>

  readClipboardImage?(): Promise<File | null>

  writeClipboardText?(text: string): Promise<void>

  exportDebugLogs?(): Promise<string>

  retryLocalServer?(): Promise<void>

  setForceFocus?(enabled: boolean): Promise<void>

  recordFatalRendererError?(error: FatalRendererErrorLog): Promise<void>

  settingsWindow?: boolean

  openSettingsWindow?(url: string): Promise<boolean> | boolean

  plugins?: Bridge
}

export type Platform = PlatformBase &
  (
    | { platform: "web"; os?: never; windowID?: never }
    | {
        platform: "desktop"
        os?: DesktopOS
        windowID: string
        openDirectoryPickerDialog(opts?: OpenDirectoryPickerOptions): Promise<PickerPaths>
      }
  )

export const { use: usePlatform, provider: PlatformProvider } = createSimpleContext({
  name: "Platform",
  init: (props: { value: Platform }) => {
    return props.value
  },
})
