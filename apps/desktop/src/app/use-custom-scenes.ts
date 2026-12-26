import { useCallback, useEffect, useSyncExternalStore } from 'react'
import type { CustomScenesSource, CustomScenesState } from '@/app-source/custom-scenes-source'
import type { NewSessionScene } from '@/generated/contracts'

// The panes and Settings share one source. Keep a single focus listener for
// as long as any of them has a use for the files.
const viewers = new WeakMap<CustomScenesSource, { count: number; refresh: () => void }>()
const preloaded = new WeakSet<CustomScenesSource>()

/** Only a saved file needs a folder read before the first paint. */
export async function prepareInitialScene(source: CustomScenesSource, choice: NewSessionScene) {
  if (typeof choice !== 'object') return
  await source.refresh()
  preloaded.add(source)
}

/** Read on first use and on focus while the folder is in use. */
export function useCustomScenes(source: CustomScenesSource | undefined): CustomScenesState | undefined {
  const subscribe = useCallback((listener: () => void) => source?.subscribe(listener) ?? (() => {}), [source])
  const read = useCallback(() => source?.read(), [source])
  useEffect(() => {
    if (!source) return
    const view = viewers.get(source) ?? { count: 0, refresh: () => void source.refresh() }
    if (++view.count === 1) {
      viewers.set(source, view)
      window.addEventListener('focus', view.refresh)
      // Let StrictMode finish replaying effects before the surviving viewer
      // takes the startup read or requests the folder for the first time.
      queueMicrotask(() => {
        if (viewers.get(source) === view && !preloaded.delete(source)) view.refresh()
      })
    }
    return () => {
      if (--view.count === 0) {
        window.removeEventListener('focus', view.refresh)
        viewers.delete(source)
      }
    }
  }, [source])
  return useSyncExternalStore(subscribe, read)
}
