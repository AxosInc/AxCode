import { describe, expect, test } from "bun:test"
import { Budget } from "@axcode/core/budget"
import { ConfigBudget } from "@axcode/schema/config/budget"
import { Money } from "@axcode/schema/money"
import { TokenUsage } from "@axcode/schema/token-usage"

const tokens = (input = 0, output = 0, reasoning = 0, read = 0, write = 0): TokenUsage.Info => ({
  input,
  output,
  reasoning,
  cache: { read, write },
})

const usage = (cost: number, tokenUsage = tokens()) => ({
  cost: Money.USD.make(cost),
  tokens: tokenUsage,
})

describe("Budget.decide", () => {
  test("allows usage under an unset budget", () => {
    expect(Budget.decide({ usage: usage(100), budget: undefined, agent: "build" })).toEqual({ ok: true })
  })

  test("allows usage below the cost limit and refuses at the boundary", () => {
    const budget = new ConfigBudget.Info({
      session: new ConfigBudget.Limit({ cost: Money.USD.make(2) }),
    })
    expect(Budget.decide({ usage: usage(1.5), budget, agent: "build" })).toEqual({ ok: true })
    expect(Budget.decide({ usage: usage(2), budget, agent: "build" })).toEqual({
      ok: false,
      error: {
        type: "budget.exceeded",
        message: "Budget exceeded for session: spent $2.0000 of $2.0000",
      },
    })
    expect(Budget.decide({ usage: usage(2.5), budget, agent: "build" }).ok).toBe(false)
  })

  test("counts input, output, reasoning and cache tokens toward the token limit", () => {
    const budget = new ConfigBudget.Info({
      session: new ConfigBudget.Limit({ tokens: 100 }),
    })
    expect(Budget.decide({ usage: usage(0, tokens(40, 20, 10, 14, 15)), budget, agent: "build" })).toEqual({ ok: true })
    expect(Budget.decide({ usage: usage(0, tokens(40, 20, 10, 15, 15)), budget, agent: "build" })).toEqual({
      ok: false,
      error: {
        type: "budget.exceeded",
        message: "Budget exceeded for session: used 100 of 100 tokens",
      },
    })
  })

  test("applies an agent limit alongside the session limit", () => {
    const budget = new ConfigBudget.Info({
      session: new ConfigBudget.Limit({ cost: Money.USD.make(10) }),
      agents: {
        build: new ConfigBudget.Limit({ tokens: 50 }),
      },
    })
    expect(Budget.decide({ usage: usage(1, tokens(10, 10)), budget, agent: "build" }).ok).toBe(true)
    expect(Budget.decide({ usage: usage(1, tokens(50)), budget, agent: "build" })).toEqual({
      ok: false,
      error: {
        type: "budget.exceeded",
        message: "Budget exceeded for agent build: used 50 of 50 tokens",
      },
    })
    expect(Budget.decide({ usage: usage(1, tokens(50)), budget, agent: "plan" })).toEqual({ ok: true })
  })

  test("refuses when the session limit is reached before the agent limit", () => {
    const budget = new ConfigBudget.Info({
      session: new ConfigBudget.Limit({ cost: Money.USD.make(1) }),
      agents: {
        build: new ConfigBudget.Limit({ tokens: 100 }),
      },
    })
    expect(Budget.decide({ usage: usage(1, tokens(10)), budget, agent: "build" })).toEqual({
      ok: false,
      error: {
        type: "budget.exceeded",
        message: "Budget exceeded for session: spent $1.0000 of $1.0000",
      },
    })
  })

  test("enforces a zero limit immediately", () => {
    const budget = new ConfigBudget.Info({
      agents: { build: new ConfigBudget.Limit({ tokens: 0 }) },
    })
    expect(Budget.decide({ usage: usage(0), budget, agent: "build" }).ok).toBe(false)
  })
})
