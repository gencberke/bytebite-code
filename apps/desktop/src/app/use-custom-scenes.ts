import { useCallback, useEffect, useSyncExternalStore } from 'react'
import type { CustomScenesSource, CustomScenesState } from '@/app-source/custom-scenes-source'

/** The user's scenes, read again when a surface that shows them appears and when the window gets focus. */
export function useCustomScenes(source: CustomScenesSource | undefined): CustomScenesState | undefined {
  const subscribe = useCallback((listener: () => void) => source?.subscribe(listener) ?? (() => {}), [source])
  const read = useCallback(() => source?.read(), [source])
  useEffect(() => {
    if (!source) return
    const refresh = () => void source.refresh()
    refresh()
    window.addEventListener('focus', refresh)
    return () => window.removeEventListener('focus', refresh)
  }, [source])
  return useSyncExternalStore(subscribe, read)
}
