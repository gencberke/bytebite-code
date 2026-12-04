import { lazy, Suspense, type ComponentType } from 'react'

/**
 * A screen loaded in its own chunk, so the window's first paint does not wait for it (GEN-245).
 * Until its code arrives it renders nothing; once preloaded it renders at once, so opening it after
 * a preload shows no empty frame.
 */
export function deferredScreen<Props extends object>(load: () => Promise<ComponentType<Props>>) {
  let loaded: ComponentType<Props> | undefined
  let loading: Promise<ComponentType<Props>> | undefined
  const preload = () =>
    (loading ??= load().then((component) => {
      loaded = component
      return component
    }))
  const Pending = lazy(async () => ({ default: await preload() }))
  function Deferred(props: Props) {
    const Loaded = loaded
    return Loaded ? (
      <Loaded {...props} />
    ) : (
      <Suspense fallback={null}>
        <Pending {...props} />
      </Suspense>
    )
  }
  return { Deferred, preload }
}
