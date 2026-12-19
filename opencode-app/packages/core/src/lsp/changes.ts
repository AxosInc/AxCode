export interface FileChange {
  readonly path: string
  readonly content: string
  readonly environmentID: string
}

type Listener = (change: FileChange) => void

const listeners = new Set<Listener>()

export function subscribe(listener: Listener) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function notify(change: FileChange) {
  for (const listener of listeners) {
    try {
      listener(change)
    } catch {}
  }
}
