import { useCallback, useSyncExternalStore } from 'react'
import type { AppearanceSource, AppearanceState } from '@/app-source/appearance-source'

/** The appearance state, or undefined where the source has no appearance (the mock app). */
export function useAppearance(source: AppearanceSource | undefined): AppearanceState | undefined {
  const subscribe = useCallback((listener: () => void) => source?.subscribe(listener) ?? (() => {}), [source])
  const read = useCallback(() => source?.read(), [source])
  return useSyncExternalStore(subscribe, read)
}
