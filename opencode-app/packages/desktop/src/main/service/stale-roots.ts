import { app } from "electron"

// app.getPath throws before the app is ready on some Electron versions; a path this app cannot resolve yet
// only means nothing matches, never that the service start should fail.
const path = (name: "userData" | "appData"): string | undefined => {
  try {
    return app.getPath(name)
  } catch {
    return undefined
  }
}

/**
 * The directories this app ships or stages a CLI in. Only a CLI under one of them can be a leftover of this app;
 * a different build of the same product keeps its own data directory and must keep its service running.
 */
export function staleRoots(): string[] {
  // Only this build's own roots: userData already names the channel's appData directory
  // (ai.axcode.desktop for prod, ai.axcode.desktop.dev for dev). Adding the prod directory here made
  // a dev build kill the running prod CLI, which is a different product's service.
  const roots = [process.resourcesPath, path("userData")]
  return roots.filter((root): root is string => typeof root === "string" && root.length > 0)
}
