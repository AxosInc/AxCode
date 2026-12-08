import { ensurePluginRuntime, provides } from "@axcode/plugin/runtime"
import { Plugin, PluginContextProvider, usePlugin } from "@axcode/plugin/tui"
import { ensureRuntimePluginSupport } from "@opentui/solid/runtime-plugin-support/configure"

ensurePluginRuntime()
ensureRuntimePluginSupport({
  additional: {
    "@axcode/plugin/tui": { Plugin, PluginContextProvider, usePlugin },
  },
  preserve: provides,
})
