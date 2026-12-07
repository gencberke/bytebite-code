import { Button } from '@/components/ui/button'
import { ArchiveIcon, WarningIcon } from '@/components/ui/icons'
import { PlainNotice } from '@/components/session-timeline/notice-row'
import type { ArchiveWaitView } from './delegated-archive-view'
import { archivesWhenTheyEnd, cancelArchive, newWorkCancels, notArchived } from './delegated-archive-wording'

type ArchiveWaitProps = {
  view: ArchiveWaitView
  /** Waiting: drop the request and keep the Session. */
  onCancel?: () => void
}

/**
 * Pending (GEN-69, variant A, the owner's choice): a waiting archive at the end of the conversation, one faint line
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
