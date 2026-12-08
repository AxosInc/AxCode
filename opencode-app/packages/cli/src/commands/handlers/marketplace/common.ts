import type { ServerMarketplaceSearchOutput } from "@axcode/client"
import { EOL } from "node:os"

/** One line per entry: status, name, version and what it ships. */
export const itemsText = (result: ServerMarketplaceSearchOutput["data"]) => {
  const lines: string[] = []
  if (result.items.length === 0) lines.push("no entries in the configured marketplaces")
  for (const item of result.items) {
    const parts = [item.name]
    if (item.version) parts.push(item.version)
    parts.push(item.status)
    if (item.kinds.length > 0) parts.push(item.kinds.join("/"))
    lines.push("  " + parts.join(" \u00b7 "))
    if (item.description) lines.push(`    ${item.description}`)
  }
  for (const error of result.errors) lines.push(`source failed: ${error}`)
  return lines.join(EOL)
}
