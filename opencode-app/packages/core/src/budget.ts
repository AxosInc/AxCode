export * as Budget from "./budget.js"

import type { ConfigBudget } from "@axcode/schema/config/budget"
import type { Money } from "@axcode/schema/money"
import { TokenUsage } from "@axcode/schema/token-usage"

export interface Usage {
  readonly cost: Money.USD
  readonly tokens: TokenUsage.Info
}

export type Decision =
  | { readonly ok: true }
  | {
      readonly ok: false
      readonly error: { readonly type: "budget.exceeded"; readonly message: string }
    }

const check = (scope: string, limit: ConfigBudget.Limit | undefined, usage: Usage) => {
  if (!limit) return undefined
  if (limit.cost !== undefined && usage.cost >= limit.cost)
    return `Budget exceeded for ${scope}: spent $${usage.cost.toFixed(4)} of $${limit.cost.toFixed(4)}`
  if (limit.tokens !== undefined) {
    const total = TokenUsage.total(usage.tokens)
    if (total >= limit.tokens) return `Budget exceeded for ${scope}: used ${total} of ${limit.tokens} tokens`
  }
  return undefined
}

export const decide = (input: {
  readonly usage: Usage
  readonly budget: ConfigBudget.Info | undefined
  readonly agent: string
}): Decision => {
  if (!input.budget) return { ok: true }
  const session = check("session", input.budget.session, input.usage)
  if (session) return { ok: false, error: { type: "budget.exceeded", message: session } }
  const agent = check(`agent ${input.agent}`, input.budget.agents?.[input.agent], input.usage)
  if (agent) return { ok: false, error: { type: "budget.exceeded", message: agent } }
  return { ok: true }
}
