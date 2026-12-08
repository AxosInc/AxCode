/**
 * Install, update and remove run one at a time against the same config directory, so they queue here instead of racing
 * the lock file. The machine is pure: the component runs the request and dispatches the outcome.
 */
export type MarketplaceOperation = {
  readonly type: "install" | "update" | "remove"
  readonly name: string
}

export type MarketplaceNotice = {
  readonly kind: "success" | "error"
  readonly operation: MarketplaceOperation["type"]
  readonly name: string
  readonly message?: string
}

export type MarketplaceState = {
  readonly active?: MarketplaceOperation
  readonly pending: readonly MarketplaceOperation[]
  readonly notice?: MarketplaceNotice
}

export type MarketplaceEvent =
  | { readonly type: "operation.requested"; readonly operation: MarketplaceOperation }
  | { readonly type: "operation.succeeded"; readonly name: string; readonly message?: string }
  | { readonly type: "operation.failed"; readonly name: string; readonly message: string }
  | { readonly type: "notice.dismissed" }

export type MarketplaceEffect =
  | { readonly type: "run"; readonly operation: MarketplaceOperation }
  | { readonly type: "refresh" }

/** What a transition produces: the next state and the work the component still has to do. */
export type MarketplaceTransition = {
  readonly state: MarketplaceState
  readonly effects: readonly MarketplaceEffect[]
}

export const createMarketplaceState = (): MarketplaceState => ({ pending: [] })

const start = (operation: MarketplaceOperation): MarketplaceTransition => ({
  state: { active: operation, pending: [] },
  effects: [{ type: "run", operation }],
})

export function transitionMarketplace(state: MarketplaceState, event: MarketplaceEvent): MarketplaceTransition {
  if (event.type === "operation.requested") {
    const same = state.active?.name === event.operation.name && state.active?.type === event.operation.type

    const queued = state.pending.some(
      (item) => item.name === event.operation.name && item.type === event.operation.type,
    )

    if (state.active === undefined) return start(event.operation)

    if (same || queued) return { state, effects: [] }

    return { state: { ...state, pending: [...state.pending, event.operation] }, effects: [] }
  }

  if (event.type === "notice.dismissed")
    return { state: state.notice === undefined ? state : { ...state, notice: undefined }, effects: [] }

  const active = state.active

  // A result for an operation that is no longer active is a late answer from a superseded request.
  if (active === undefined || active.name !== event.name) return { state, effects: [] }

  const notice = noticeFor(active, event)
  const [next, ...rest] = state.pending

  if (next === undefined) return { state: { pending: [], notice }, effects: [{ type: "refresh" }] }

  return {
    state: { active: next, pending: rest, notice },
    effects: [{ type: "run", operation: next }, { type: "refresh" }],
  }
}

function noticeFor(
  active: MarketplaceOperation,
  event: Extract<MarketplaceEvent, { type: "operation.succeeded" | "operation.failed" }>,
): MarketplaceNotice {
  if (event.type === "operation.failed")
    return { kind: "error", operation: active.type, name: event.name, message: event.message }

  const notice: MarketplaceNotice = { kind: "success", operation: active.type, name: event.name }

  if (event.message === undefined) return notice

  return { ...notice, message: event.message }
}

/** What a row shows: which operation owns it right now, and whether the last one failed. */
export function marketplaceView(state: MarketplaceState, name: string) {
  const busy = state.active?.name === name ? state.active.type : undefined
  const pending = state.pending.find((item) => item.name === name)?.type

  return {
    busy,
    pending,
    disabled: busy !== undefined || pending !== undefined,
  }
}
