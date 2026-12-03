// Design (pending proposal, GEN-289): the archived Sessions in the floating layout's list column,
// opened from the Archived row at its foot. The same rows, actions and states as Settings →
// General's archived list (GEN-45), in the sidebar's shape.
import { useEffect, useRef } from 'react'
import { useArchivedRestoreFocus } from '@/components/settings/archived-restore-focus'
import type { ArchivedSessionsView } from '@/components/settings/session-archive-view'
import { sessionArchiveLabels as labels } from '@/components/settings/session-archive-wording'
import { Button } from '@/components/ui/button'
import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { Spinner } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'

/**
 * Archived Sessions, newest archived first: the title, then the Project and when it was
 * archived, or why its Restore failed. Choosing a row opens the Session to read; Restore, at its
 * end on hover and focus, brings it back to the sidebar. It reads in pages, as Settings does:
 * reading, a failed read with Retry, and Show more.
 */
export function ArchivedSessionList({
  view,
  watch,
  onOpen,
  onRestore,
  onRetry,
  onShowMore
}: {
  view: ArchivedSessionsView
  /** Held while the list shows, so it reads and follows changes meanwhile; returns the release. */
  watch?: () => () => void
  onOpen: (id: string) => void
  onRestore: (id: string) => void
  onRetry: () => void
  onShowMore: () => void
}) {
  useEffect(() => watch?.(), [watch])
  const list = useRef<HTMLDivElement>(null)
  const restoreFocus = useArchivedRestoreFocus(list, view.status === 'ready' ? view.rows : undefined)
  if (view.status === 'loading')
    return (
      <p role="status" className="flex items-center gap-2 px-2 py-1.5 text-row text-sidebar-secondary-foreground">
        <Spinner className="size-3.5" />
        {labels.loading}
      </p>
    )
  if (view.status === 'error') return <ArchiveError error={view.error} onRetry={onRetry} />
  if (!view.rows.length) return <p className="px-2 py-1.5 text-row text-sidebar-secondary-foreground">{labels.empty}</p>
  return (
    <div ref={list} data-slot="archived-sessions" className="flex flex-col gap-0.5">
      <ul aria-label={labels.list} className="flex flex-col gap-0.5">
        {view.rows.map((row, index) => (
          <li key={row.id} className="group/archived relative">
            <RowButton
              variant="sidebar"
              aria-label={`${labels.open} ${row.title}`}
              onClick={() => onOpen(row.id)}
              className="flex-col items-stretch gap-0.5 py-1.5 pr-24 pl-2 can-hover:pr-2 can-hover:group-hover/archived:pr-24 can-hover:group-focus-within/archived:pr-24"
            >
              <span className="text-fade text-row">{row.title}</span>
              {row.restoreError ? null : (
                <span className="text-fade text-xs text-sidebar-secondary-foreground">
                  {row.projectName ?? labels.withoutProject} · {row.archivedLabel}
                </span>
              )}
            </RowButton>
            {row.restoreError ? (
              <p role="alert" className="flex items-start gap-1.5 px-2 pb-1.5 text-xs text-destructive">
                <ExclamationMarkCircleIcon className="mt-px size-3.5 shrink-0" />
                {row.restoreError}
              </p>
            ) : null}
            <Button
              variant="outline"
              size="xs"
              data-archived-restore=""
              aria-label={`${labels.restore} ${row.title}`}
              disabled={row.restoring}
              onClick={() => {
                restoreFocus(row.id, index)
                onRestore(row.id)
              }}
              className={cn(
                'absolute right-2 can-hover:opacity-0 can-hover:group-hover/archived:opacity-100 can-hover:group-focus-within/archived:opacity-100',
                // Beside the title while a failed Restore's reason fills the row's foot.
                row.restoreError ? 'top-1.5' : 'top-1/2 -translate-y-1/2'
              )}
            >
              {row.restoring ? <Spinner /> : null}
              {labels.restore}
            </Button>
          </li>
        ))}
      </ul>
      {view.error ? <ArchiveError error={view.error} onRetry={onRetry} /> : null}
      {view.hasMore && !view.error ? (
        <div className="px-2 py-1.5">
          <Button variant="outline" size="xs" disabled={view.loadingMore} onClick={onShowMore}>
            {view.loadingMore ? <Spinner /> : null}
            {labels.showMore}
          </Button>
        </div>
      ) : null}
    </div>
  )
}

function ArchiveError({ error, onRetry }: { error: string; onRetry: () => void }) {
  return (
    <div className="flex flex-col items-start gap-2 px-2 py-1.5">
      <p role="alert" className="flex items-start gap-1.5 text-row">
        <ExclamationMarkCircleIcon className="mt-0.5 size-3.5 shrink-0 text-destructive" />
        {error}
      </p>
      <Button variant="outline" size="xs" onClick={onRetry}>
        {labels.retry}
      </Button>
    </div>
  )
}
