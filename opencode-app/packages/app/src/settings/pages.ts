import type { IconProps } from "@axcode/ui/icon"
import type { useLanguage } from "@/runtime/i18n/language"
import type { SettingsRootTab } from "./surface"

export const pageIcons = {
  general: "sliders",
  appearance: "appearance",
  interface: "window-analytics",
  background: "photo",
  ambience: "photo",
  pets: "models",
  notifications: "notifications",
  shortcuts: "keyboard",
  projects: "folder",
  workspaces: "outline-worktree",
  providers: "providers",
  models: "models",
  local: "server",
  extensions: "extensions",
  automation: "clock",
  "auto-jb": "shield",
  warp: "server",
  servers: "server",
  experimental: "flask",
  about: "info",
} as const satisfies Record<SettingsRootTab, IconProps["name"]>

export const pageLabels = {
  general: "settings.tab.preferences",
  appearance: "settings.general.section.appearance",
  interface: "settings.interface.title",
  background: "settings.background.title",
  ambience: "settings.tab.ambience",
  pets: "settings.tab.pets",
  notifications: "settings.tab.notifications",
  shortcuts: "settings.shortcuts.title",
  projects: "settings.tab.projects",
  workspaces: "settings.tab.workspaces",
  providers: "settings.providers.title",
  models: "settings.models.title",
  local: "settings.tab.local",
  extensions: "settings.tab.extensions",
  automation: "settings.tab.automation",
  "auto-jb": "settings.autoJb.title",
  warp: "settings.warp.title",
  servers: "settings.section.server",
  experimental: "settings.tab.experimental",
  about: "settings.tab.about",
} as const satisfies Record<SettingsRootTab, Parameters<ReturnType<typeof useLanguage>["t"]>[0]>
