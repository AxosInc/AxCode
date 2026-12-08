export * as ConfigHeartbeat from "./heartbeat.js"

import { Schema } from "effect"
import { Heartbeat } from "../heartbeat.js"
import { NonNegativeInt, optional } from "../schema.js"

/**
 * A local always-on heartbeat: a set of targets, each inspected on an interval. A target that finds nothing
 * worth mentioning stays quiet; one that finds something raises an alert and optionally wakes its session.
 */
export class Info extends Schema.Class<Info>("Config.Heartbeat")({
  enabled: Schema.Boolean.pipe(optional).annotate({
    description: "Run the heartbeat (default: true). Targets still list when it is off, but nothing fires.",
  }),
  every: Schema.String.pipe(optional).annotate({
    description: 'How often targets are inspected (default: "15 minutes").',
  }),
  maxRunsPerDay: NonNegativeInt.pipe(optional).annotate({
    description: "Upper bound on runs per target per day, so a tight interval cannot spin (default: 96).",
  }),
  targets: Heartbeat.Target.pipe(Schema.Array, optional).annotate({
    description: "Targets to inspect. Each one becomes an automation named heartbeat:<id>.",
  }),
}) {}
