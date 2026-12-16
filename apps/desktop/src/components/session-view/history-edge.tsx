import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'

export type HistoryEdgeView = {
  firstVisiblePosition: number
  hasOlder: boolean
  loading: boolean
  error?: string
  onLoad(): void
}

/** Pending D-38 cue: older work loads at the top edge, without a paging toolbar. */
export function HistoryEdge({ view }: { view: HistoryEdgeView }) {
  if (!view.hasOlder && !view.loading && !view.error) return null
  return (
    <div
      data-slot="history-edge"
      className="flex min-h-control-sm items-center gap-2 text-xs text-chat-foreground-faint"
      role="status"
    >
      {view.loading ? (
        <>
          <PendingIcon className="size-3.5" />
          Loading older messages…
        </>
      ) : null}
      {view.error ? (
        <>
          <span>{view.error}</span>
          <Button variant="ghost" size="xs" onClick={view.onLoad}>
            Retry
          </Button>
        </>
      ) : null}
    </div>
  )
}
