import { createReactiveTimelineProjection } from "@axcode/session-ui/timeline/projection"

export { reuseTimelineRows } from "@axcode/session-ui/timeline/projection"

export function createTimelineProjection(input: Parameters<typeof createReactiveTimelineProjection>[0]) {
  return createReactiveTimelineProjection(input)
}
