import { useSyncExternalStore, type ComponentType, type ReactNode } from 'react'

/** Load on mount and render as soon as the import settles, without a Suspense retry delay. */
export function deferComponent<Props extends object>(load: () => Promise<ComponentType<Props>>, fallback: ReactNode) {
  type Result = { Component: ComponentType<Props> } | { error: unknown }
  let result: Result | undefined
  let started = false
  const listeners = new Set<() => void>()
  const read = () => result
  const publish = (next: Result) => {
    result = next
    for (const listener of listeners) listener()
  }
  const subscribe = (listener: () => void) => {
    listeners.add(listener)
    if (!started) {
      started = true
      void Promise.resolve()
        .then(load)
        .then(
          (Component) => publish({ Component }),
          (error: unknown) => publish({ error })
        )
    }
    return () => {
      listeners.delete(listener)
    }
  }

  return function DeferredComponent(props: Props) {
    const current = useSyncExternalStore(subscribe, read, read)
    if (!current) return fallback
    if ('error' in current) throw current.error
    return <current.Component {...props} />
  }
}
