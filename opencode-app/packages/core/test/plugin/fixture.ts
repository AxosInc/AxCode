import { Agent } from "@axcode/core/agent"
import { App } from "@axcode/core/app"
import { Artifact } from "@axcode/core/artifact"
import { BlobStore } from "@axcode/core/blob-store"
import { AISDK } from "@axcode/core/aisdk"
import { Automation } from "@axcode/core/automation"
import { Command } from "@axcode/core/command"
import { Config } from "@axcode/core/config"
import { Credential } from "@axcode/core/credential"
import { Database } from "@axcode/core/database/database"
import { Environment } from "@axcode/core/environment/index"
import { FileAccess } from "@axcode/core/file-access"
import { Flag } from "@axcode/core/flag"
import { LayerNodePlatform } from "@axcode/util/effect/app-node-platform"
import { AppProcess } from "@axcode/util/process"
import { LayerNode } from "@axcode/util/effect/layer-node"
import { Bus } from "@axcode/core/bus"
import { FileSystem } from "@axcode/core/filesystem"
import { FSUtil } from "@axcode/util/fs-util"
import { Global } from "@axcode/util/global"
import { Form } from "@axcode/core/form"
import { Generate } from "@axcode/core/generate"
import { InstructionDiscovery } from "@axcode/core/instruction-discovery"
import { Integration } from "@axcode/core/integration"
import { Job } from "@axcode/core/job"
import { KV } from "@axcode/core/kv"
import { Location } from "@axcode/core/location"
import { Machines } from "@axcode/core/machine/machines"
import { Mcp } from "@axcode/core/mcp/index"
import { Model } from "@axcode/core/model"
import { ModelsDev } from "@axcode/core/models-dev"
import { Npm } from "@axcode/util/npm"
import { Plugin } from "@axcode/core/plugin"
import { PluginHooks } from "@axcode/core/plugin/hooks"
import { Provider } from "@axcode/core/provider"
import { PushList } from "@axcode/core/push/list"
import { PushSender } from "@axcode/core/push/sender"
import { Session } from "@axcode/core/session"
import { SessionInbox } from "@axcode/core/session/inbox"
import { SharedCache } from "@axcode/core/shared-cache"
import { InstructionEntry } from "@axcode/core/session/instruction-entry"
import { PersistentPty } from "@axcode/core/persistent-pty"
import { LocationServiceMap } from "@axcode/core/location-service-map"
import { AppNodeBuilder } from "@axcode/core/effect/app-node-builder"
import { Permission } from "@axcode/core/permission"
import { Reference } from "@axcode/core/reference"
import { Rpc } from "@axcode/core/rpc"
import { Skill } from "@axcode/core/skill"
import { SkillDiscovery } from "@axcode/core/skill/discovery"
import { Watcher } from "@axcode/core/filesystem/watcher"
import { Tool } from "@axcode/core/tool"
import { Vcs } from "@axcode/core/vcs"
import { VideoGeneration } from "@axcode/core/video-generation"
import { WebSearch } from "@axcode/core/websearch"
import { Worktree } from "@axcode/core/worktree"
import { WorktreeStrategies } from "@axcode/core/worktree/strategies"
import { Effect, Layer } from "effect"
import { tempLocationLayer } from "../fixture/location"
import { emptyMcpLayer } from "../fixture/mcp"
import { offlineModels } from "../fixture/models"

const npmLayer = Layer.succeed(
  Npm.Service,
  Npm.Service.of({
    add: (name) => Effect.succeed({ directory: "", name }),
    resolve: (name) => Effect.succeed({ directory: "", name }),
    check: () => Effect.succeed(false),
    update: (name) => Effect.succeed({ directory: "", name }),
    follows: () => Effect.succeed(false),
    reject: () => Effect.succeed(false),
    which: () => Effect.undefined,
  }),
)

const generateLayer = Layer.succeed(
  Generate.Service,
  Generate.Service.of({
    text: () => Effect.succeed(""),
    image: () => Effect.die("unused"),
    decisions: () => Effect.die("unused"),
    video: {
      start: () => Effect.die("unused"),
      status: () => Effect.die("unused"),
      result: () => Effect.die("unused"),
      cancel: () => Effect.die("unused"),
    },
  }),
)

const configLayer = Config.testLayer()

const permissionLayer = Layer.succeed(
  Permission.Service,
  Permission.Service.of({
    close: Effect.void,
    ask: (input) => Effect.succeed({ id: input.id ?? Permission.ID.create(), effect: "ask" }),
    assert: () => Effect.void,
    assertNotDenied: () => Effect.void,
    allows: () => Effect.succeed(false),
    reply: () => Effect.void,
    get: () => Effect.succeed(undefined),
    forSession: () => Effect.succeed([]),
    list: () => Effect.succeed([]),
    nested: () => Effect.void,
  }),
)

export const makePluginTestLayer = (
  permission = permissionLayer,
  generate = generateLayer,
  replacements: LayerNode.Replacements = [],
) =>
  AppNodeBuilder.build(
    LayerNode.group([
      App.node,
      AppProcess.node,
      FileSystem.node,
      FSUtil.node,
      Location.node,
      Npm.node,
      Credential.node,
      Config.node,
      Flag.node,
      Database.node,
      Environment.node,
      FileAccess.node,
      Global.node,
      Bus.node,
      Form.node,
      Generate.node,
      LayerNodePlatform.httpClient,
      Plugin.node,
      Agent.node,
      Artifact.node,
      AISDK.node,
      Automation.node,
      BlobStore.node,
      Provider.node,
      Model.node,
      ModelsDev.node,
      Command.node,
      InstructionDiscovery.node,
      Integration.node,
      Job.node,
      KV.node,
      Machines.node,
      Mcp.node,
      SessionInbox.node,
      Session.node,
      SharedCache.node,
      InstructionEntry.node,
      PersistentPty.node,
      LocationServiceMap.node,
      Permission.node,
      PluginHooks.node,
      PushList.node,
      PushSender.node,
      Reference.node,
      Rpc.node,
      Skill.node,
      SkillDiscovery.node,
      Tool.node,
      Vcs.node,
      VideoGeneration.node,
      Watcher.node,
      WebSearch.node,
      Worktree.node,
      WorktreeStrategies.node,
    ]),
    [
      Location.node.replace(tempLocationLayer),
      Npm.node.replace(npmLayer),
      Config.node.replace(configLayer),
      Mcp.node.replace(emptyMcpLayer),
      Generate.node.replace(generate),
      Permission.node.replace(permission),
      offlineModels,
      ...replacements,
    ],
  ).pipe(Layer.provideMerge(configLayer))

export const PluginTestLayer = makePluginTestLayer()
