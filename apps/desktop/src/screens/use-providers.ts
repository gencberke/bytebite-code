import { useCallback, useSyncExternalStore } from 'react'
import type { ProviderSource } from '@/app-source/provider-source'

export function useProviders(source: ProviderSource | undefined) {
  const subscribe = useCallback((listener: () => void) => source?.subscribe(listener) ?? (() => {}), [source])
  const read = useCallback(() => source?.read(), [source])
  return useSyncExternalStore(subscribe, read)
}
