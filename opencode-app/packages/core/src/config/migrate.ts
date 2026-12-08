export * as ConfigMigrate from "./migrate.js"

import path from "path"
import { LegacyPaths } from "@axcode/util/legacy-paths"

/** The project config directories before the current name, newest first, so the newer fork wins. */
export const legacyProjectDirectories = [".jewishcode", ".opencode"] as const

/** The project config directory this build owns. */
export const projectDirectory = ".axcode"

/**
 * Copies a project's pre-rename config directory and config files to the current name, leaving the
 * old ones in place.
 *
 * Runs before the directory listing that discovery reads, so a migrated project is discovered under
 * its new name on the same load. Every step is best-effort: a read-only checkout, a locked file or a
 * case-insensitive filesystem that already collapsed the two names leaves the old layout readable
 * through the fallbacks in `discovery.ts`.
 */
export function migrateProject(directory: string) {
  let copied = 0
  for (const legacy of legacyProjectDirectories)
    copied += LegacyPaths.copyIfAbsent(path.join(directory, legacy), path.join(directory, projectDirectory))
  // The file beside the directory (`<project>/opencode.json`) and the file inside it
  // (`<project>/.axcode/opencode.json`) both carry an old name and both need the new one. Stems run
  // newest generation first, so a project holding two generations keeps the fork's file.
  LegacyPaths.copyConfigFiles(directory)
  LegacyPaths.copyConfigFiles(path.join(directory, projectDirectory))
  return copied
}
