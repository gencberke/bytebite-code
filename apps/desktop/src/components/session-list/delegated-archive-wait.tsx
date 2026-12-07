import { Button } from '@/components/ui/button'
import { ArchiveIcon, WarningIcon } from '@/components/ui/icons'
import { PlainNotice } from '@/components/session-timeline/notice-row'
import type { ArchiveWaitView } from './delegated-archive-view'
import { archivesWhenTheyEnd, cancelArchive, newWorkCancels, notArchived } from './delegated-archive-wording'

type ArchiveWaitProps = {
  view: ArchiveWaitView
  /** Waiting: drop the request and keep the Session. */
  onCancel?: () => void
  /** Ended: put the tray away. */
  onDismiss?: () => void
}

/**
 * Pending (GEN-69, variant A): a waiting archive at the end of the conversation, one faint line
 * with Cancel inline, as an armed usage-limit resume is shown (GEN-72). When the request ends
 * without an archive the line says so and why, and stays as history.
 */
export function ArchiveWaitLine({ view, onCancel }: ArchiveWaitProps) {
  if (view.state === 'ended')
    return (
      <div data-slot="archive-wait">
        <PlainNotice icon={<WarningIcon className="text-chat-warning" />}>{notArchived(view.reason)}</PlainNotice>
      </div>
    )
  return (
    <div data-slot="archive-wait">
      <PlainNotice icon={<ArchiveIcon />}>
        <span className="mr-1">
          {archivesWhenTheyEnd(view.taskCount)} {newWorkCancels}
        </span>
        <Button variant="ghost" size="2xs" aria-label={cancelArchive} onClick={onCancel}>
          Cancel
        </Button>
      </PlainNotice>
    </div>
  )
}

/**
 * Pending (GEN-69, variant B): a waiting archive in a tray on top of the composer, where the next
 * message would cancel it, with Cancel on its row. When the request ends without an archive the
 * tray says so and why until it is dismissed.
 */
export function ArchiveWaitTray({ view, onCancel, onDismiss }: ArchiveWaitProps) {
  const ended = view.state === 'ended'
  return (
    <section
      data-slot="archive-wait"
      aria-label={ended ? 'Archive' : 'Waiting to archive'}
      className="mx-composer-tray -mb-2 flex flex-col rounded-t-lg rounded-b-none border-b-0 surface-glass px-3 pt-1 pb-3 text-xs text-chat-foreground"
    >
      <div className="flex min-h-control-sm min-w-0 items-center gap-2">
        {ended ? (
          <WarningIcon aria-hidden="true" className="size-3.5 shrink-0 text-chat-warning" />
        ) : (
          <ArchiveIcon aria-hidden="true" className="size-3.5 shrink-0 text-chat-foreground-faint" />
        )}
        <p className="min-w-0 flex-1">
          {ended ? (
            notArchived(view.reason)
          ) : (
            <>
              <span className="text-chat-foreground-strong">{archivesWhenTheyEnd(view.taskCount)}</span>
              <span className="text-chat-foreground-faint"> {newWorkCancels}</span>
            </>
          )}
        </p>
        {ended ? (
          <Button variant="ghost" size="xs" onClick={onDismiss}>
            Dismiss
          </Button>
        ) : (
          <Button variant="ghost" size="xs" aria-label={cancelArchive} onClick={onCancel}>
            Cancel
          </Button>
        )}
      </div>
    </section>
  )
}
