import { ArchiveWaitLine } from '@/components/session-list/delegated-archive-wait'
import type { ArchiveWait } from '@/generated/contracts'
import { archiveWaitView } from './delegated-archive-mapping'

/**
 * A request to archive the open Session once its delegated tasks end, or why it ended without an
 * archive (GEN-69): one line after the Turn it was asked at. Its count is the Session's own count
 * of the tasks it delegated that still run, known as the line shows rather than once its subagent
 * list has been read (sixth outside review).
 */
export function SessionArchiveWait({
  wait,
  running,
  onCancel
}: {
  wait: ArchiveWait
  running: number
  onCancel: () => void
}) {
  return <ArchiveWaitLine view={archiveWaitView(wait, running)} onCancel={onCancel} />
}
