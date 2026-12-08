export * as ConfigGoal from "./goal.js"

import { Schema } from "effect"
import { NonNegativeInt, optional } from "../schema.js"

/**
 * How a `/goal` loop proves it is finished. The reviewer can call a goal done, but when verification commands are
 * configured the loop spends one extra round on them first, and a failing command keeps the goal going.
 */
export class Info extends Schema.Class<Info>("Config.Goal")({
  verify: Schema.String.pipe(Schema.Array, optional).annotate({
    description:
      "Shell commands that must pass before a goal is reported complete, such as `bun run typecheck`, `bun test`, `bun run lint`. Run through the shell tool, so their output stays in the transcript.",
  }),
  verifyRounds: NonNegativeInt.pipe(optional).annotate({
    description: "How many verification rounds the loop may spend before it reports the goal as done anyway (default: 1).",
  }),
}) {}
