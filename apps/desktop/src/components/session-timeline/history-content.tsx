import { useEffect, useState, type ReactNode, type Ref } from 'react'
import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
import type { HistoryContentView } from './history-content-view'
import { openingDelay } from '@/components/session-view/use-history-opening'
import { useHistoryLayout } from '@/components/session-view/history-layout'

/** Pending loading/retry state for content read through the normal conversation. */
export function HistoryContent({
  view,
  onRetry,
  findTarget,
  children
}: {
  view: HistoryContentView
  onRetry(): void
  findTarget?: { revision: string; sequence: number; ready: boolean }
  children?: ReactNode
}) {
  useHistoryLayout(children)
  if (!findTarget && !view.pending && !view.error) return children
  return (
    <>
      {children}
      {findTarget ? (
        <span
          hidden
          data-find-body={view.error ? 'failed' : findTarget.ready ? 'ready' : 'pending'}
          data-find-revision={findTarget.revision}
          data-find-sequence={findTarget.sequence}
        />
      ) : null}
      {view.error || view.pending ? (
        <div
          data-slot="history-content"
          data-history-pending={(view.pending && !view.error) || undefined}
          data-history-error={view.error ? true : undefined}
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
      ) : null}
    </>
  )
}

/** Fast initial reads should not briefly displace the composer with a loading row. */
export function OpeningHistoryContent({ view, onRetry }: { view: HistoryContentView; onRetry(): void }) {
  const [slow, setSlow] = useState(false)
  useEffect(() => {
    if (!view.pending || view.error) return
    const timer = setTimeout(() => setSlow(true), openingDelay)
    return () => clearTimeout(timer)
  }, [view.pending, view.error])
  return slow || view.error ? <HistoryContent view={view} onRetry={onRetry} /> : null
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
/** A history row's marker. `through` names the last row it displays when it shows several. */
export function HistoryEntry({ id, through, children }: { id: string; through?: string; children: ReactNode }) {
  return (
    <span data-history-entry={id} data-history-through={through} className="contents">
      {children}
    </span>
  )
}
