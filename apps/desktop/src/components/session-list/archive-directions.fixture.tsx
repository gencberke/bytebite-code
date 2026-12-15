// GEN-310, pending design. Both samples restore into the original Project in memory.
import { useId, useRef, useState } from 'react'
import { SessionScreen, settledTurns } from '@/components/app-shell/session-screen-demo'
import { IconButton } from '@/components/ui/icon-button'
import { ArchiveIcon, ArrowRotateCcwIcon, ChevronDownMdIcon, ChevronRightMdIcon, PlusIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { defineFixture } from '@/fixtures/define-fixture'
import { SessionCard } from './session-card'
import { ProjectGroup, SessionSection } from './session-list-groups'
import { projects, sessions } from './session-list-samples'
import type { SessionCardView } from './session-list-view'
import { SessionRow } from './session-row'

const archived: SessionCardView[] = [
  sessions.flakyTest,
  { ...sessions.designReference, state: 'idle', unread: false, timeLabel: '3d' }
]

function ArchiveSidebar({ tray, initiallyOpen }: { tray: boolean; initiallyOpen: boolean }) {
  const [open, setOpen] = useState(initiallyOpen)
  const [remaining, setRemaining] = useState(archived)
  const heading = useRef<HTMLButtonElement>(null)
  const listId = useId()
  const Row = tray ? SessionCard : SessionRow
  const restoredRows = (projectId: string) =>
    archived
      .filter((row) => row.project.id === projectId && !remaining.includes(row))
      .map((row) => <SessionRow key={row.title} underProject session={row} />)
  const active = (
    <>
      <SessionSection label="Pinned" count={1}>
        <SessionRow session={sessions.question} />
      </SessionSection>
      <SessionSection
        label="Projects"
        action={
          <IconButton size="xs" label="Add project">
            <PlusIcon />
          </IconButton>
        }
      >
        <ProjectGroup project={projects.bytebiteCode} onNewSession={() => undefined}>
          <SessionRow underProject session={sessions.engineIpc} />
          <SessionRow underProject session={sessions.backpressure} />
          {restoredRows(projects.bytebiteCode.id)}
        </ProjectGroup>
        <ProjectGroup project={projects.ledger} onNewSession={() => undefined}>
          <SessionRow underProject session={sessions.idempotency} current />
          <SessionRow underProject session={sessions.heldQueue} />
          {restoredRows(projects.ledger.id)}
        </ProjectGroup>
        <ProjectGroup project={projects.thesis} onNewSession={() => undefined}>
          <SessionRow underProject session={sessions.outline} />
          <SessionRow underProject session={sessions.relatedWork} />
        </ProjectGroup>
      </SessionSection>
    </>
  )
  return (
    <>
      {tray ? <div className="min-h-0 flex-1 overflow-y-auto">{active}</div> : active}
      <section aria-label="Archived sessions" className={tray ? 'mt-2 shrink-0' : 'mt-4 shrink-0'}>
        <RowButton
          ref={heading}
          variant="sidebar"
          aria-controls={listId}
          aria-expanded={open}
          onClick={() => setOpen(!open)}
          className="h-control-md px-2 text-label text-sidebar-secondary-foreground"
        >
          <ArchiveIcon className="size-4" />
          <span className="flex-1">Archived</span>
          <span className="text-xs tabular-nums">{remaining.length}</span>
          {open ? <ChevronDownMdIcon className="size-4" /> : <ChevronRightMdIcon className="size-4" />}
        </RowButton>
        <div id={listId} hidden={!open}>
          {remaining.map((session) => (
            <Row
              key={session.title}
              session={session}
              actions={
                <IconButton
                  label={`Restore ${session.title}`}
                  tooltip="Restore"
                  size="xs"
                  className="bg-sidebar"
                  onClick={() => {
                    heading.current?.focus()
                    setRemaining(remaining.filter((row) => row !== session))
                  }}
                >
                  <ArrowRotateCcwIcon />
                </IconButton>
              }
            />
          ))}
          {!remaining.length && <p className="px-2 py-1 text-xs text-muted-foreground">No archived sessions</p>}
        </div>
      </section>
    </>
  )
}

function archivePreview(tray: boolean, initiallyOpen: boolean) {
  return defineFixture({
    width: 1280,
    render: () => (
      <SessionScreen
        sidebar={<ArchiveSidebar tray={tray} initiallyOpen={initiallyOpen} />}
        timeline={settledTurns}
        composer={{}}
      />
    )
  })
}

export const inlineRows = archivePreview(false, true)
export const inlineClosed = archivePreview(false, false)
export const anchoredCards = archivePreview(true, true)
export const anchoredClosed = archivePreview(true, false)
