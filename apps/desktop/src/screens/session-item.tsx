import { memo, useCallback, useSyncExternalStore } from 'react'
import { TimelineItem } from './timeline-item'
import type { SessionDetailState } from './session-detail-state'

export const SessionItem = memo(function SessionItem({
  id,
  source,
  active,
  showControls = false
}: {
  id: string
  source: SessionDetailState
  active: boolean
  showControls?: boolean
}) {
  const item = useSyncExternalStore(
    useCallback((listener) => source.subscribe(id, listener), [id, source]),
    useCallback(() => source.item(id), [id, source])
  )
  if (!item || (!item.completed && !item.text && !item.work)) return null
  return (
    <div data-item-id={item.id}>
      <TimelineItem item={item} active={active} showControls={showControls} />
    </div>
  )
})
