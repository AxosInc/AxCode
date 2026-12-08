import { describe, expect } from "bun:test"
import { Bus } from "@axcode/core/bus"
import { Config } from "@axcode/core/config"
import { ConfigSessionSearchPlugin } from "@axcode/core/config/plugin/session-search"
import { Plugin } from "@axcode/core/plugin"
import { PluginHost } from "@axcode/core/plugin/host"
import { SessionSearchBuild } from "@axcode/core/session/search-build"
import { Document, Event, Info } from "@axcode/schema/config"
import { ConfigExperimental } from "@axcode/schema/config/experimental"
import { Effect, Layer } from "effect"
import { it } from "../lib/effect"
import { drain } from "../lib/clock"
import { PluginTestLayer } from "../plugin/fixture"

const documents = (on: boolean) => [
  new Document({ type: "document", info: new Info({ experimental: new ConfigExperimental.Info({ sqlite_fts: on }) }) }),
]

describe("ConfigSessionSearchPlugin.Plugin", () => {
  it.effect("starts the build once the location's config turns sqlite_fts on", () => {
    const starts = { count: 0 }
    const build = Layer.succeed(
      SessionSearchBuild.Service,
      SessionSearchBuild.Service.of({
        start: Effect.sync(() => starts.count++),
        run: Effect.void,
      }),
    )
    return Effect.gen(function* () {
      const bus = yield* Bus.Service
      const config = yield* Config.Test
      const plugins = yield* Plugin.Service
      yield* config.setEntries(documents(false))
      // The flag layer reads the config once when it is built, and every flag defaults to on, so the
      // off state has to travel through the bus to be the baseline this plugin sees.
      yield* bus.publish(Event.Updated, {})
      yield* drain
      yield* ConfigSessionSearchPlugin.Plugin.effect(yield* PluginHost.make(plugins, "test"))
      expect(starts.count).toBe(0)

      yield* config.setEntries(documents(true))
      yield* bus.publish(Event.Updated, {})
      yield* drain
      expect(starts.count).toBe(1)
      yield* bus.publish(Event.Updated, {})
      yield* drain
      expect(starts.count).toBe(1)
    }).pipe(Effect.scoped, Effect.provide(build), Effect.provide(PluginTestLayer))
  })

  it.effect("starts the build immediately when sqlite_fts is already on at load", () => {
    const starts = { count: 0 }
    const build = Layer.succeed(
      SessionSearchBuild.Service,
      SessionSearchBuild.Service.of({
        start: Effect.sync(() => starts.count++),
        run: Effect.void,
      }),
    )
    return Effect.gen(function* () {
      const config = yield* Config.Test
      const plugins = yield* Plugin.Service
      yield* config.setEntries(documents(true))
      yield* ConfigSessionSearchPlugin.Plugin.effect(yield* PluginHost.make(plugins, "test"))
      expect(starts.count).toBe(1)
    }).pipe(Effect.scoped, Effect.provide(build), Effect.provide(PluginTestLayer))
  })
})
