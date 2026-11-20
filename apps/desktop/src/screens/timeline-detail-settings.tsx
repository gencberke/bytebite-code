import { useCallback, useMemo, useSyncExternalStore, type ReactNode } from 'react'
import type { SettingsSource } from '@/app-source/settings-source'
import { defaultTimelineDetail, TimelineDetailContext } from '@/components/session-timeline/timeline-detail'

/** Only committed detail changes refresh timeline consumers. */
export function TimelineDetailSettings({ source, children }: { source?: SettingsSource; children: ReactNode }) {
  const subscribe = useCallback((listener: () => void) => source?.subscribe(listener) ?? (() => {}), [source])
  const read = useMemo(() => {
    let detail = defaultTimelineDetail
    return () => {
      const next = source?.read().committed.detail ?? defaultTimelineDetail
      if (
        next.reasoning !== detail.reasoning ||
        next.toolCalls !== detail.toolCalls ||
        next.commandOutput !== detail.commandOutput
      )
        detail = next
      return detail
    }
  }, [source])
  const detail = useSyncExternalStore(subscribe, read)
  return <TimelineDetailContext.Provider value={detail}>{children}</TimelineDetailContext.Provider>
}
