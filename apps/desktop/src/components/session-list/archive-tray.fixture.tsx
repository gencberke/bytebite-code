// GEN-310 pending. Exercise the real sidebar tray with the same paged archive shape as Settings.
import { useLayoutEffect, useRef, useState } from 'react'
import { archivedRows } from '@/components/settings/session-archive-samples'
import type { ArchivedSessionsView } from '@/components/settings/session-archive-view'
import { sessionArchiveLabels } from '@/components/settings/session-archive-wording'
import { defineFixture } from '@/fixtures/define-fixture'
import { ArchiveTray } from './archive-tray'
import { SessionSection } from './session-list-groups'
import { sessions } from './session-list-samples'
import { SessionRow } from './session-row'

const watch = () => () => {}
const ready = { status: 'ready', rows: archivedRows, hasMore: false, loadingMore: false } as const
const firstPage = { ...ready, rows: archivedRows.slice(0, 2), hasMore: true }

function TraySample({
  initial,
  collapsed,
  justArchived
}: {
  initial: ArchivedSessionsView
  collapsed?: boolean
  justArchived?: string
}) {
  const sidebar = useRef<HTMLDivElement>(null)
  const [view, setView] = useState(initial)
  const [selected, setSelected] = useState<string>()
  const loadMore = () => {
    if (view.status === 'ready') setView({ ...ready, rows: [...view.rows, ...archivedRows.slice(2)] })
  }
  // The tray starts closed in the app. Open through its disclosure once, including under StrictMode.
  const opened = useRef(false)
  useLayoutEffect(() => {
    if (collapsed || opened.current) return
    opened.current = true
    sidebar.current?.querySelector<HTMLButtonElement>('button[aria-label="Archived"]')?.click()
  }, [collapsed])
  return (
    <div ref={sidebar} className="flex h-150 w-70 flex-col bg-sidebar text-sidebar-foreground">
      <div className="min-h-0 flex-1 overflow-y-auto p-2">
        <SessionSection label="Pinned" count={1}>
          <SessionRow session={sessions.question} />
        </SessionSection>
      </div>
      <ArchiveTray
        idActions={() => ({ onCopySessionId: () => undefined, onCopyThreadId: () => undefined })}
        watch={watch}
        view={view}
        selected={selected}
        justArchived={justArchived}
        onUndo={() => undefined}
        onOpen={setSelected}
        onRestore={(id) => {
          if (view.status === 'ready') setView({ ...view, rows: view.rows.filter((row) => row.id !== id) })
        }}
        onRetry={view.status === 'ready' ? loadMore : () => setView(ready)}
        onShowMore={loadMore}
      />
    </div>
  )
}

export const collapsed = defineFixture({ render: () => <TraySample initial={ready} collapsed /> })
export const justArchived = defineFixture({
  render: () => <TraySample initial={ready} collapsed justArchived={archivedRows[0]!.title} />
})
export const expanded = defineFixture({ render: () => <TraySample initial={ready} /> })
export const empty = defineFixture({ render: () => <TraySample initial={{ ...ready, rows: [] }} /> })
export const loading = defineFixture({ render: () => <TraySample initial={{ status: 'loading' }} /> })
export const readFailed = defineFixture({
  render: () => <TraySample initial={{ status: 'error', error: sessionArchiveLabels.readFailed }} />
})
export const showMore = defineFixture({ render: () => <TraySample initial={firstPage} /> })
export const loadingMore = defineFixture({ render: () => <TraySample initial={{ ...firstPage, loadingMore: true }} /> })
export const nextPageFailed = defineFixture({
  render: () => <TraySample initial={{ ...firstPage, error: sessionArchiveLabels.readFailed }} />
})
export const restoreFailed = defineFixture({
  render: () => (
    <TraySample
      initial={{
        ...ready,
        rows: [
          {
            ...archivedRows[0]!,
            title: 'Investigate intermittent ledger failures across all supported checkout configurations',
            restoreError: 'Settings storage is read-only. The Session stays archived.'
          },
          archivedRows[1]!
        ]
      }}
    />
  )
})
