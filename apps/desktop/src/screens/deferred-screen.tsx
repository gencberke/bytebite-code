import { lazy, Suspense, useState, type ComponentType } from 'react'

/**
 * A screen loaded in its own chunk, so the window's first paint does not wait for it (GEN-245).
 * Until its code arrives it renders nothing; once preloaded it renders at once, so opening it after
 * a preload shows no empty frame.
 */
export function deferredScreen<Props extends object>(load: () => Promise<ComponentType<Props>>) {
  let loaded: ComponentType<Props> | undefined
  let loading: Promise<ComponentType<Props>> | undefined
  const preload = () =>
    (loading ??= load().then(
      (component) => {
        loaded = component
        return component
      },
      (error: unknown) => {
        // A failed load can be tried again by the next preload.
        loading = undefined
        throw error
      }
    ))
  const Pending = lazy(async () => ({ default: await preload() }))
  function Deferred(props: Props) {
    // Chosen once per mount: switching from the pending element to the loaded one would remount
    // the screen and lose its state.
    const [Loaded] = useState(() => loaded)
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
