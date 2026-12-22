export * as ConfigBudget from "./budget.js"

import { Schema } from "effect"
import { Money } from "../money.js"
import { NonNegativeInt, optional } from "../schema.js"

export class Limit extends Schema.Class<Limit>("Config.Budget.Limit")({
  cost: Money.USD.pipe(optional).annotate({
    description: "Total session spend in US dollars allowed before further steps are refused",
  }),
  tokens: NonNegativeInt.pipe(optional).annotate({
    description: "Total session tokens (input, output, reasoning, cache) allowed before further steps are refused",
  }),
}) {}

export class Info extends Schema.Class<Info>("Config.Budget")({
  session: Limit.pipe(optional).annotate({
    description: "Hard limit applied to every session",
  }),
  agents: Schema.Record(Schema.String, Limit).pipe(optional).annotate({
    description: "Additional hard limits applied while the named agent is active",
  }),
}) {}
