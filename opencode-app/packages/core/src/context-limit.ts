import fs from "node:fs"
import path from "node:path"
import { Global } from "@axcode/util/global"
import type { Model } from "./model.js"

/** File the desktop app writes when the user changes the context-window limit; null resets to model defaults. */
const file = () => path.join(Global.Path.data, "context-limit.json")

export function readContextLimit(): number | undefined {
  try {
    const parsed = JSON.parse(fs.readFileSync(file(), "utf8")) as { limit?: unknown }
    const limit = parsed?.limit
    if (typeof limit === "number" && Number.isFinite(limit) && limit > 0) return Math.floor(limit)
  } catch {}
  return undefined
}

/**
 * Applies the user's context-window override to a model's catalog limits so context management (compaction
 * thresholds, summary room and request output sizing) uses the window the usage menu shows.
 */
export function applyContextLimit(limit: Model.Info["limit"]): Model.Info["limit"] {
  const override = readContextLimit()
  if (override === undefined) return limit
  return {
    ...limit,
    context: override,
    ...(limit.input === undefined ? {} : { input: override }),
  }
}
