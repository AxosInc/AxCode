import type { FileSystem } from "@axcode/core/filesystem"
import { Bus } from "@axcode/core/bus"
import { Image } from "@axcode/core/image"
import { LocationServiceMap } from "@axcode/core/location-service-map"
import { makeLocationServiceMap } from "./location-service-map"
import type { LocationServices } from "@axcode/core/location-services"
import { Plugin } from "@axcode/core/plugin"
import { PluginHooks } from "@axcode/core/plugin/hooks"
import { Skill } from "@axcode/core/skill"
import type { Location } from "@axcode/schema/location"
import { makeGlobalNode } from "@axcode/util/effect/app-node"
import { LayerNode } from "@axcode/util/effect/layer-node"
import { Effect, Layer } from "effect"

// Plain-prompt unit fixtures use virtual directories.
export const promptLocationNode = makeGlobalNode({
  service: LocationServiceMap.Service,
  layer: Layer.effect(
    LocationServiceMap.Service,
    Effect.gen(function* () {
      const bus = yield* Bus.Service
      return yield* makeLocationServiceMap(
        (_ref: Location.Ref) =>
          LayerNode.compile(LayerNode.group([PluginHooks.node, Image.node, Skill.node, Plugin.node]), {
            replacements: [
              Bus.node.replace(Layer.succeed(Bus.Service, bus)),
              Plugin.node.replace(Layer.mock(Plugin.Service, { awaitActivation: Effect.void })),
            ],
          }) as unknown as Layer.Layer<LocationServices, FileSystem.DirectoryNotFoundError>,
      )
    }),
  ),
  deps: [Bus.node],
})
