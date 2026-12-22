import { describe, expect, test } from "bun:test"
import { ConfigModel } from "@axcode/schema/config/model"
import { Model } from "@axcode/schema/model"
import { SessionRunnerFallback } from "@axcode/core/session/runner/fallback"
import { Schema } from "effect"

const decode = Schema.decodeUnknownSync(ConfigModel.Selection)
const ref = (providerID: string, id: string, variant?: string) =>
  Model.Ref.parse(`${providerID}/${id}${variant === undefined ? "" : `#${variant}`}`)

describe("SessionRunnerFallback", () => {
  test("normalizes ordered string and object fallbacks", () => {
    const selection = decode({
      providerID: "primary",
      model: "main",
      fallback: ["backup/other", { providerID: "third", model: "last", variant: "high" }],
    })
    expect(SessionRunnerFallback.chain(selection)).toEqual([
      ref("backup", "other"),
      ref("third", "last", "high"),
    ])
  })

  test("uses no fallback without a configured list", () => {
    expect(SessionRunnerFallback.chain(decode("primary/main"))).toEqual([])
    expect(SessionRunnerFallback.chain(undefined)).toEqual([])
  })

  test("selects the next untried fallback only for retryable failures", () => {
    const candidates = [ref("one", "a"), ref("two", "b"), ref("three", "c")]
    expect(SessionRunnerFallback.decide({ chain: candidates, tried: [ref("primary", "main")], retryable: false })).toBeUndefined()
    expect(
      SessionRunnerFallback.decide({ chain: candidates, tried: [ref("primary", "main")], retryable: true }),
    ).toEqual(ref("one", "a"))
  })

  test("skips candidates already tried in order", () => {
    const candidates = [ref("one", "a"), ref("two", "b", "fast"), ref("three", "c")]
    expect(
      SessionRunnerFallback.decide({
        chain: candidates,
        tried: [ref("one", "a"), ref("two", "b", "fast")],
        retryable: true,
      }),
    ).toEqual(ref("three", "c"))
    expect(
      SessionRunnerFallback.decide({
        chain: candidates,
        tried: [ref("one", "a"), ref("two", "b", "fast"), ref("three", "c")],
        retryable: true,
      }),
    ).toBeUndefined()
  })

  test("treats a variant as a distinct candidate", () => {
    const candidates = [ref("one", "a", "fast"), ref("one", "a", "slow")]
    expect(
      SessionRunnerFallback.decide({ chain: candidates, tried: [ref("one", "a", "fast")], retryable: true }),
    ).toEqual(ref("one", "a", "slow"))
  })
})
