import type { ReactNode, Ref } from 'react'
import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
import type { HistoryContentView } from './history-content-view'
import { useHistoryLayout } from '@/components/session-view/history-layout'

/** Pending loading/retry state for content read through the normal conversation. */
export function HistoryContent({
  view,
  onRetry,
  children
}: {
  view: HistoryContentView
  onRetry(): void
  children?: ReactNode
}) {
  useHistoryLayout(children)
  if (!view.pending && !view.error) return children
  return (
    <>
      {children}
      <div
        data-slot="history-content"
        role="status"
        className="flex min-h-control-sm items-center gap-2 text-xs text-chat-foreground-faint"
      >
        {view.error ? (
          <>
            {children ? <span>Showing previously loaded content.</span> : null}
            <span>{view.error}</span>
            <Button variant="ghost" size="xs" onClick={onRetry}>
              Retry
            </Button>
          </>
        ) : (
          <>
            <PendingIcon className="size-3.5" />
            Loading content…
          </>
        )}
      </div>
    </>
  )
}

/** An unobtrusive observation point, not a second paging toolbar. */
export function HistoryContinuation({ ref }: { ref: Ref<HTMLDivElement> }) {
  return <div ref={ref} aria-hidden="true" className="h-px" />
}

/** Transparent ownership markers keep normal message/receipt layout intact. */
export function HistoryRange({
  ref,
  page,
  children
}: {
  ref: Ref<HTMLSpanElement>
  page: string
  children: ReactNode
}) {
  return (
    <span ref={ref} data-history-page={page} className="contents">
      {children}
    </span>
  )
}
export function HistoryEntry({ id, children }: { id: string; children: ReactNode }) {
  return (
    <span data-history-entry={id} className="contents">
      {children}
    </span>
  )
}
