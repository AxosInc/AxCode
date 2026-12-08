import { existsSync, mkdirSync, writeFileSync } from "node:fs"
import path from "node:path"
import { LegacyPaths } from "@axcode/util/legacy-paths"

/** The app IDs the desktop shipped under, newest generation first. */
const legacyProfilePrefixes = ["ai.jewishcode.", "ai.opencode."] as const

/**
 * Directories the pre-rename desktop launcher kept beside the installed app, and the names this build
 * owns. The launcher wrote its config, themes and route tables there, so an upgraded machine keeps its
 * setup instead of starting from the launcher defaults.
 */
const legacyLauncherDirectories = [["opencode-infinite", "axcode-infinite"]] as const

/** Written into the current profile once the copy ran, so a launch does not walk the old tree again. */
const marker = ".legacy-copy"

/**
 * Copies the previous install's desktop profile and launcher directory into this build's names.
 *
 * The copy never overwrites and never removes: the old app keeps working from its own profile, and a
 * user can compare or roll back. A profile the current name already wrote wins over every generation,
 * so an existing install is never rewritten by a leftover one. Best-effort by design — a locked file
 * is skipped, and the next launch picks up whatever the marker missed only after the marker is gone.
 */
export function migrateLegacyData(input: { appData: string; localAppData?: string; appID: string }) {
  const current = path.join(input.appData, input.appID)
  if (existsSync(path.join(current, marker))) return

  for (const prefix of legacyProfilePrefixes) {
    const legacy = path.join(input.appData, input.appID.replace(/^ai\.axcode\./, prefix))
    LegacyPaths.copyIfAbsent(legacy, current)
  }

  if (input.localAppData)
    for (const [from, to] of legacyLauncherDirectories)
      LegacyPaths.copyIfAbsent(path.join(input.localAppData, from), path.join(input.localAppData, to))

  try {
    mkdirSync(current, { recursive: true })
    writeFileSync(path.join(current, marker), "")
  } catch {}
}
