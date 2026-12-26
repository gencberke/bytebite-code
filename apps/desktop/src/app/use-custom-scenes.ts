import { useCallback, useEffect, useSyncExternalStore } from 'react'
import type { CustomScenesSource, CustomScenesState } from '@/app-source/custom-scenes-source'
import type { NewSessionScene } from '@/generated/contracts'

// The panes and Settings share one source. Keep a single focus listener for
// as long as any of them has a use for the files.
type Viewers = { count: number; refresh: () => void; pending?: 'backdrop' | 'settings' }
const viewers = new WeakMap<CustomScenesSource, Viewers>()
// A restored chat may not show a scene at all. Only reuse its startup read
// for an immediate first viewer, never for Settings opened much later.
const STARTUP_REUSE_MS = 1000
const preloadedAt = new WeakMap<CustomScenesSource, number>()

/** Only a saved file needs a folder read before the first paint. */
export async function prepareInitialScene(source: CustomScenesSource, choice: NewSessionScene) {
  if (typeof choice !== 'object') return
  await source.refresh()
  preloadedAt.set(source, Date.now())
}

/** Read on first use and on focus while the folder is in use. */
export function useCustomScenes(
  source: CustomScenesSource | undefined,
  purpose: 'backdrop' | 'settings' = 'backdrop'
): CustomScenesState | undefined {
  const subscribe = useCallback((listener: () => void) => source?.subscribe(listener) ?? (() => {}), [source])
  const read = useCallback(() => source?.read(), [source])
  useEffect(() => {
    if (!source) return
    const view: Viewers = viewers.get(source) ?? { count: 0, refresh: () => void source.refresh() }
    if (++view.count === 1) {
      viewers.set(source, view)
      window.addEventListener('focus', view.refresh)
    }
    // Opening the chooser must pick up changed files even while the selected
    // scene is still on screen. Share one read across the same React commit.
    if (view.count === 1 || purpose === 'settings') {
      if (!view.pending) {
        queueMicrotask(() => {
          if (viewers.get(source) !== view) return
          const chooser = view.pending === 'settings'
          view.pending = undefined
          const loaded = preloadedAt.get(source)
          preloadedAt.delete(source)
          const age = loaded === undefined ? Infinity : Date.now() - loaded
          if (chooser || age < 0 || age >= STARTUP_REUSE_MS) view.refresh()
        })
      }
      if (!view.pending || purpose === 'settings') view.pending = purpose
    }
    return () => {
      if (--view.count === 0) {
        window.removeEventListener('focus', view.refresh)
        viewers.delete(source)
      }
    }
  }, [source, purpose])
  return useSyncExternalStore(subscribe, read)
}
