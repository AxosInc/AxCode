export * as SessionRunnerFallback from "./fallback.js"

import type { ConfigModel } from "@axcode/schema/config/model"
import { Model } from "@axcode/schema/model"

export const chain = (selection: ConfigModel.Selection | undefined): ReadonlyArray<Model.Ref> => {
  if (!selection?.fallback) return []
  return selection.fallback.map((item) =>
    typeof item === "string"
      ? Model.Ref.parse(item)
      : Model.Ref.make({
          providerID: item.providerID,
          id: item.model,
          ...(item.variant === undefined ? {} : { variant: item.variant }),
        }),
  )
}

export interface Input {
  readonly chain: ReadonlyArray<Model.Ref>
  readonly tried: ReadonlyArray<Model.Ref>
  readonly retryable: boolean
}

const same = (a: Model.Ref, b: Model.Ref) =>
  a.providerID === b.providerID && a.id === b.id && a.variant === b.variant

export const decide = (input: Input): Model.Ref | undefined => {
  if (!input.retryable) return undefined
  return input.chain.find((candidate) => !input.tried.some((tried) => same(tried, candidate)))
}
