import { useContext, useSyncExternalStore } from 'react'
import { ArchiveWaitLine } from '@/components/session-list/delegated-archive-wait'
import type { ArchiveWait } from '@/generated/contracts'
import { childRunning, delegatedChild } from './child-work-mapping'
import { archiveWaitView } from './delegated-archive-mapping'
import { SessionSubagents } from './subagent-lines'

/**
 * A request to archive the open Session once its delegated tasks end, or why it ended without an
 * archive (GEN-69): one line after the Turn it was asked at. Its count is the delegated children
 * the Session's subagent list holds running.
 */
export function SessionArchiveWait({ wait, onCancel }: { wait: ArchiveWait; onCancel: () => void }) {
  const list = useContext(SessionSubagents)
  const running = useSyncExternalStore(
    list.subscribe,
    () => list.entries().filter((item) => delegatedChild(item) && childRunning(item)).length
  )
  return <ArchiveWaitLine view={archiveWaitView(wait, running)} onCancel={onCancel} />
}
