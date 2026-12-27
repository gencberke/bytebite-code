import { useContext } from 'react'
import type { ArchivedSessionsSource, SessionArchiveSource } from '@/app-source/session-archive-source'
import type { SessionDevice } from '@/components/session-list/session-list-view'
import { ArchiveTray, type ArchiveTraySection } from '@/components/session-list/archive-tray'
import { ClipboardWriter } from '@/components/session-timeline/copy-button'
import type { ListedEnvironment } from './merged-lists'
import { sessionIdActions } from './session-commands'
import { useArchivedSessionsGroup, useNewestArchiveUndo } from './use-archived-sessions'

type ArchiveEntry = {
  list: ListedEnvironment
  source: ArchivedSessionsSource
  writable?: SessionArchiveSource
}

/** One archive tray for every computer in the list; labels name the computer when several contribute. */
export function ComputerArchive({
  lists,
  selected,
  onOpen
}: {
  lists: readonly ListedEnvironment[]
  selected?: string
  onOpen: (list: ListedEnvironment, sessionId: string) => void
}) {
  const writeText = useContext(ClipboardWriter)
  const current = lists.find((list) => !list.other) ?? lists[0]
  const archiveEntries: ArchiveEntry[] = lists.flatMap((list) => {
    const writable = list.controller.source.sessionArchive
    const source = list.controller.source.archivedSessions ?? writable
    return source ? [{ list, source, writable }] : []
  })
  const { views, watch } = useArchivedSessionsGroup(archiveEntries.map(({ source }) => source))
  const undo = useNewestArchiveUndo(lists)
  const mixed = archiveEntries.length > 1
  const sections: ArchiveTraySection[] = archiveEntries.map(({ list, source, writable }, index) => {
    const device: SessionDevice | undefined = mixed ? (list.device ?? { name: list.id, online: true }) : undefined
    return {
      id: list.id,
      device,
      view: views[index]!,
      selected: list === current ? selected : undefined,
      idActions: (row) => sessionIdActions(list.controller, writeText, row.id, row.threadId),
      onOpen: (sessionId) => onOpen(list, sessionId),
      onRestore: writable ? (sessionId) => void writable.restore(sessionId) : undefined,
      onRetry: () => source.retryArchived(),
      onShowMore: () => source.loadMoreArchived()
    }
  })
  if (!sections.length) return null
  return (
    <ArchiveTray
      sections={sections}
      watch={watch}
      justArchived={undo?.title}
      onUndo={undo ? () => void undo.controller.undoArchive() : undefined}
    />
  )
}
