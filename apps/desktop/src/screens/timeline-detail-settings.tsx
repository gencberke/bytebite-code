import { useCallback, useMemo, useSyncExternalStore, type ReactNode } from 'react'
import type { SettingsSource } from '@/app-source/settings-source'
import { FoldMemoryContext, type FoldMemory } from '@/components/session-timeline/fold-memory'
import { defaultTimelineDetail, TimelineDetailContext } from '@/components/session-timeline/timeline-detail'

/**
 * How much of the work a timeline shows: the user's setting, and what they folded or opened
 * themselves. Only committed detail changes refresh timeline consumers.
 */
export function TimelineDetailSettings({
  source,
  folds,
  children
}: {
  source?: SettingsSource
  folds?: FoldMemory
  children: ReactNode
}) {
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
  return (
    <FoldMemoryContext.Provider value={folds}>
      <TimelineDetailContext.Provider value={detail}>{children}</TimelineDetailContext.Provider>
    </FoldMemoryContext.Provider>
  )
}
