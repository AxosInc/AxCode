export * as ModelRetry from "./model-retry.js"

import { AIError, isRetryable } from "@axcode/ai/effect"
import { Clock, Duration, Effect, Pull, Schedule } from "effect"
import { WarpPool } from "./warp/index.js"

interface Input {
  readonly cause: AIError
  readonly retry: boolean
}

/** Bound provider-requested delays so a hostile or buggy retry-after cannot stall a call for hours. */
const RETRY_AFTER_MAX = Duration.toMillis("15 minutes")

const retryAfter = (input: Input) => {
  if (input.cause.reason._tag === "RateLimit" || input.cause.reason._tag === "ProviderInternal")
    return input.cause.reason.retryAfterMs === undefined
      ? undefined
      : Math.min(input.cause.reason.retryAfterMs, RETRY_AFTER_MAX)
  return undefined
}

// Exponential from 2s capped at 10s per gap, for 10 retries: 2, 4, 8, then 10 × 7, about 84s of
// waiting when every attempt fails (67–101s with jitter). `min` takes the faster schedule, so the
// cap applies per gap; `max` with `recurs` bounds the count.
//
// Builtin WARP turns a retryable failure into a silent IP change, so the budget must outlast the
// limit rather than give up on it: 120 attempts on a 10s cap is about 20 minutes of rotating before
// the turn says anything. The pool can be switched on while the service runs, so the count is
// decided per attempt in `policy`; the schedule always carries the wider bound.
const MAX_GENERAL_RETRIES = 120
const MAX_GENERAL_RETRIES_DIRECT = 10
const MAX_TIMEOUT_RETRIES_POOL = 20
const MAX_TIMEOUT_RETRIES_DIRECT = 3

const schedule = Schedule.max([
  Schedule.min([Schedule.exponential("2 seconds"), Schedule.spaced("10 seconds")]),
  Schedule.recurs(MAX_GENERAL_RETRIES),
]).pipe(
  Schedule.jittered,
  Schedule.setInputType<Input>(),
  Schedule.modifyDelay(({ input, duration: delay }) => {
    const minimum = retryAfter(input)
    const duration = minimum === undefined ? delay : Duration.max(delay, Duration.millis(minimum))
    return Effect.succeed(Duration.millis(Math.ceil(Duration.toMillis(duration))))
  }),
)

// This machine has no network path to the provider: the host name didn't resolve, or there is no route or interface.
// While that lasts every attempt fails before reaching the provider, and the outage behind it (a router restart, a
// dropped VPN, a laptop between networks) usually outlasts the general allowance, so these retry on their own budget:
// exponential from 2s capped at 30s per gap, for up to an hour after the first one. A refused connection is left out:
// something answered, so it is the server's state.
const UNREACHABLE_CODES = new Set(["ENOTFOUND", "EAI_AGAIN", "ENETUNREACH", "EHOSTUNREACH", "ENETDOWN"])
export const UNREACHABLE_WINDOW = Duration.hours(1)
const UNREACHABLE_GAP_MAX = 30_000

/** Whether the failure says this machine has no network path to the provider's host. */
export const isUnreachable = (error: AIError) =>
  error.reason._tag === "Transport" && error.reason.code !== undefined && UNREACHABLE_CODES.has(error.reason.code)

const unreachableSchedule = Schedule.max([
  Schedule.min([Schedule.exponential("2 seconds"), Schedule.spaced(Duration.millis(UNREACHABLE_GAP_MAX))]),
  Schedule.during(UNREACHABLE_WINDOW),
]).pipe(
  Schedule.jittered,
  Schedule.setInputType<Input>(),
  // Jitter scales the capped gap by up to 1.2, so cap it again after.
  Schedule.modifyDelay(({ duration }) =>
    Effect.succeed(Duration.millis(Math.min(Math.ceil(Duration.toMillis(duration)), UNREACHABLE_GAP_MAX))),
  ),
)

// A timed-out attempt already waited minutes before failing, so the general allowance would let a
// dead provider hold a call for most of an hour. Cap those attempts well below it. Builtin WARP
// retries a timeout on a fresh exit, so the cap is wider there.

// A silent lane means the queue slot is stuck, not that the model is dead. Each retry takes a fresh slot. The budget is
// small because one attempt now costs the full first-output allowance (35 s on DeepAI, sized above the slowest prefill
// measured on the lane): two retries is three independent chances bounded at ~2 minutes, where five would hold a
// hopeless turn for five minutes before saying so.
const MAX_SILENCE_RETRIES = 2

// A content filter that fires before any output is retried as a transient gateway fault (see
// SessionStep). A genuine refusal must not sit through the whole general allowance, so it gets its
// own small budget: 6 attempts, which clears an upstream that flickers the filter on a fraction of
// requests.
const MAX_CONTENT_FILTER_RETRIES = 5

// Each attempt already costs the model's full thinking time before the filter answers, so the
// general 2/4/8/10s backoff is most of the wall clock the user sees for a filter that clears on the
// next try. A flat half second is enough to let a momentary flap pass.
const CONTENT_FILTER_GAP = "500 millis"

// A stuck queue slot clears on the next request, so the wait between silence retries is short and flat, not the general
// 2/4/8/10s backoff — the point is to grab another slot quickly, the way DeepAI Code's relay does.
const SILENCE_GAP = "1 seconds"

export const policy = Effect.gen(function* () {
  const step = yield* Schedule.toStep(schedule)
  const unreachable = yield* Schedule.toStep(unreachableSchedule)
  const contentFilter = yield* Schedule.toStep(
    Schedule.max([Schedule.spaced(CONTENT_FILTER_GAP), Schedule.recurs(MAX_CONTENT_FILTER_RETRIES + 1)]).pipe(
      Schedule.setInputType<Input>(),
    ),
  )
  const silence = yield* Schedule.toStep(
    Schedule.max([Schedule.spaced(SILENCE_GAP), Schedule.recurs(MAX_SILENCE_RETRIES + 1)]).pipe(
      Schedule.setInputType<Input>(),
    ),
  )
  let attempt = 1
  let timeouts = 0
  let silences = 0
  let contentFilters = 0
  return (input: Input) =>
    Effect.gen(function* () {
      const now = yield* Clock.currentTimeMillis
      // The pool can be switched on or off while this service runs, so both budgets follow it now.
      const pooled = WarpPool.enabled()
      const retries = pooled ? MAX_GENERAL_RETRIES : MAX_GENERAL_RETRIES_DIRECT
      const timeoutsAllowed = pooled ? MAX_TIMEOUT_RETRIES_POOL : MAX_TIMEOUT_RETRIES_DIRECT
      // Unreachable failures don't spend the general allowance, so a flaky link that also drops streams keeps it.
      // Content filters and silent (stalled) slots each get their own flat, fast gap instead of the general backoff.
      const reason = input.cause.reason
      const next = yield* (reason._tag === "ContentPolicy"
        ? contentFilter
        : reason._tag === "Transport" && reason.code === "Stalled"
          ? silence
          : input.retry && isUnreachable(input.cause)
            ? unreachable
            : step)(now, input).pipe(Pull.catchDone(() => Effect.succeed(undefined)))
      if (!next) return undefined
      const [, duration] = next
      attempt++
      if (input.cause.reason._tag === "Transport" && input.cause.reason.code === "Timeout") timeouts++
      if (input.cause.reason._tag === "Transport" && input.cause.reason.code === "Stalled") silences++
      if (input.cause.reason._tag === "ContentPolicy") contentFilters++
      return {
        attempt,
        delay: Math.ceil(Duration.toMillis(duration)),
        retry:
          input.retry &&
          attempt <= retries &&
          timeouts <= timeoutsAllowed &&
          silences <= MAX_SILENCE_RETRIES &&
          contentFilters <= MAX_CONTENT_FILTER_RETRIES,
      }
    })
})

/** Retry a buffered model call from scratch; failed attempts never contribute to its returned output. */
export const retry = <A, R>(effect: Effect.Effect<A, AIError, R>) =>
  Effect.gen(function* () {
    const decide = yield* policy
    while (true) {
      const result = yield* Effect.result(effect)
      if (result._tag === "Success") return result.success
      const decision = yield* decide({ cause: result.failure, retry: isRetryable(result.failure) })
      if (!decision?.retry) return yield* result.failure
      yield* Effect.sleep(Duration.millis(decision.delay))
    }
  })

// One-shot generations (stateless text, images, decisions) can be billed per attempt, so they retry only failures
// the provider never ran, a few times, with the same backoff and retry-after handling.
const ONE_SHOT_RETRIES = 3
// Only codes that fail before a connection exists: a dropped interface or route can also fail a response already being read.
const NOT_SENT_CODES = new Set(["ECONNREFUSED", "ENOTFOUND", "EAI_AGAIN"])

const notRun = (error: AIError) => {
  if (error.retryHint !== undefined) return error.retryHint
  const reason = error.reason
  if (reason._tag === "RateLimit") return true
  if (reason._tag === "ProviderInternal") return reason.http?.status === 503 || reason.http?.status === 529
  if (reason._tag === "Transport")
    return reason.delivery === "not-sent" || (reason.code !== undefined && NOT_SENT_CODES.has(reason.code))
  return false
}

/** Retry a one-shot call only when the provider clearly didn't run it: rate limits, overload, unreachable hosts. */
export const retryOneShot = <A, R>(effect: Effect.Effect<A, AIError, R>) =>
  Effect.gen(function* () {
    const decide = yield* policy
    let retries = 0
    while (true) {
      const result = yield* Effect.result(effect)
      if (result._tag === "Success") return result.success
      const decision = yield* decide({ cause: result.failure, retry: notRun(result.failure) })
      if (!decision?.retry || retries++ >= ONE_SHOT_RETRIES) return yield* result.failure
      yield* Effect.sleep(Duration.millis(decision.delay))
    }
  })
