import { type ParentProps, Show, createMemo } from "solid-js"
import { ModelsProvider } from "@/providers/models/models"
import { ServerProvider } from "@/runtime/server/current"
import { ServerConnection } from "@/runtime/server/registry"
import { serverPagesConnection } from "./servers/machine"
import { useSettingsSurface } from "./surface"

export function SettingsServerDataScope(props: ParentProps<{ server: ServerConnection.Any; directory?: string }>) {
  return (
    <ServerProvider conn={props.server}>
      <ModelsProvider directory={props.directory}>{props.children}</ModelsProvider>
    </ServerProvider>
  )
}

/**
 * The same scope for a page that is not one of the server tabs.
 *
 * Client tabs — Preferences, Experimental — render outside `SettingsServerDataScope`, so a card there that reads this
 * server's SDK throws `Server context must be used within a context provider`. This resolves the selected server the
 * way the server tabs do and renders nothing while that server cannot answer.
 */
export function SettingsServerGate(props: ParentProps) {
  const surface = useSettingsSurface()

  const connection = createMemo(() => {
    const entry = surface.server()

    return entry && serverPagesConnection(entry.availability)
  })

  return (
    <Show when={connection()} keyed>
      {(server) => <SettingsServerDataScope server={server}>{props.children}</SettingsServerDataScope>}
    </Show>
  )
}
