// Pending proposal, GEN-289: not approved, nothing wired into the app. The sidebar card of the
// floating layout in its states: Projects with a folded Project and Show more, Activity in both
// orders, the Session menu open, a row being renamed, the archived list, the rail alone with a
// tooltip, and the list at its narrowest and widest. Built through `FloatingScreenDemo`.
import { useState } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { PlusIcon } from '@/components/ui/icons'
import { ProjectGroup, SessionSection } from '@/components/session-list/session-list-groups'
import { projects, sessions } from '@/components/session-list/session-list-samples'
import { SessionMenuButton } from '@/components/session-list/session-menu'
import { SessionRow } from '@/components/session-list/session-row'
import { ShowMoreRow } from '@/components/session-list/show-more-row'
import { archivedRows } from '@/components/settings/session-archive-samples'
import { sessionArchiveLabels } from '@/components/settings/session-archive-wording'
import { defineFixture } from '@/fixtures/define-fixture'
import { FloatingScreenDemo, noop, settledTurns } from './floating-screen-demo'

const width = 1440

const menuActions = {
  onRename: noop,
  onTogglePin: noop,
  onToggleUnread: noop,
  onFork: noop,
  onArchive: noop,
  onDelete: noop
}

/** The Projects view as the samples have it, with the states a long list needs. */
function ProjectsList({
  menuOn,
  renaming = false
}: {
  /** The row whose "···" menu shows open. */
  menuOn?: 'designReference'
  renaming?: boolean
}) {
  const [sphyrnaOpen, setSphyrnaOpen] = useState(menuOn !== undefined || renaming)
  const [thesisOpen, setThesisOpen] = useState(true)
  const [allLedger, setAllLedger] = useState(false)
  return (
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
        <ProjectGroup
          project={projects.sphyrna}
          expanded={sphyrnaOpen}
          onToggle={() => setSphyrnaOpen(!sphyrnaOpen)}
          onNewSession={noop}
        >
          <SessionRow
            underProject
            session={sessions.designReference}
            actions={
              menuOn === 'designReference' ? (
                <SessionMenuButton
                  title={sessions.designReference.title}
                  view={{ pinned: false, unread: true }}
                  actions={menuActions}
                  defaultOpen
                />
              ) : undefined
            }
          />
          <SessionRow
            underProject
            session={sessions.engineIpc}
            renaming={renaming}
            onRenameCommit={noop}
            onRenameCancel={noop}
          />
          <SessionRow underProject session={sessions.backpressure} />
        </ProjectGroup>
        <ProjectGroup project={projects.ledger} onToggle={noop} onNewSession={noop}>
          <SessionRow underProject session={sessions.idempotency} current />
          <SessionRow underProject session={sessions.flakyTest} />
          <SessionRow underProject session={sessions.settlementStates} />
          <SessionRow
            underProject
            session={{ ...sessions.flakyTest, title: 'Retry policy for webhooks', timeLabel: '1d' }}
          />
          <SessionRow
            underProject
            session={{ ...sessions.flakyTest, title: 'Ledger schema review', timeLabel: '2d' }}
          />
          {allLedger ? (
            <SessionRow underProject session={{ ...sessions.flakyTest, title: 'Currency rounding', timeLabel: '4d' }} />
          ) : (
            <ShowMoreRow hidden={4} onShowMore={() => setAllLedger(true)} />
          )}
        </ProjectGroup>
        <ProjectGroup
          project={projects.thesis}
          expanded={thesisOpen}
          onToggle={() => setThesisOpen(!thesisOpen)}
          onNewSession={noop}
        >
          <SessionRow underProject session={sessions.outline} />
          <SessionRow underProject session={sessions.relatedWork} />
        </ProjectGroup>
      </SessionSection>
    </>
  )
}

/** Projects view: sphyrna folded by its bar, ledger-api listing its newest five, then Show more. */
export const projectsFoldedAndShowMore = defineFixture({
  width,
  render: () => <FloatingScreenDemo list={<ProjectsList />} timeline={settledTurns} composer={{}} />
})

/** Activity view by attention: Needs you, Working, Recent. */
export const activityByAttention = defineFixture({
  width,
  render: () => <FloatingScreenDemo view="activity" timeline={settledTurns} composer={{}} />
})

/** Activity view by last activity: Working, then the date groups. */
export const activityByLastActivity = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo view="activity" activityOrder="last-activity" timeline={settledTurns} composer={{}} />
  )
})

/** A row's "···" menu open: Archive in its own group before Delete, as in every Session menu. */
export const sessionMenuOpen = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo list={<ProjectsList menuOn="designReference" />} timeline={settledTurns} composer={{}} />
  )
})

/** A Session renamed in place: its title becomes the field. */
export const rowRenaming = defineFixture({
  width,
  render: () => <FloatingScreenDemo list={<ProjectsList renaming />} timeline={settledTurns} composer={{}} />
})

/**
 * Proposal: the Archived row at the list's foot opens the archived Sessions in the column, with
 * Back to the list; a row opens its Session to read and Restore brings it back.
 */
export const archivedList = defineFixture({
  width,
  render: () => <FloatingScreenDemo archivedOpen timeline={settledTurns} composer={{}} />
})

/** The archived list's first read, as Settings words it. */
export const archivedLoading = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo archivedOpen archived={{ status: 'loading' }} timeline={settledTurns} composer={{}} />
  )
})

/** The first read failed: the reason and Retry. */
export const archivedReadFailed = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo
      archivedOpen
      archived={{ status: 'error', error: sessionArchiveLabels.readFailed }}
      timeline={settledTurns}
      composer={{}}
    />
  )
})

/** More archived Sessions follow the page, and one Restore was refused: its reason takes its second line. */
export const archivedMoreAndRestoreFailed = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo
      archivedOpen
      archived={{
        status: 'ready',
        rows: archivedRows.map((row, index) =>
          index === 1 ? { ...row, restoreError: 'Settings storage is read-only. The Session stays archived.' } : row
        ),
        hasMore: true,
        loadingMore: false
      }}
      timeline={settledTurns}
      composer={{}}
    />
  )
})

/** The sidebar folded to its rail; Search's tooltip names it and its shortcut. */
export const railOnlyWithTooltip = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo collapsed searchConnected railTooltip="Search sessions" timeline={settledTurns} composer={{}} />
  )
})

/** The list at its narrowest, 208px. */
export const listNarrowest = defineFixture({
  width,
  render: () => <FloatingScreenDemo listWidth={208} timeline={settledTurns} composer={{}} />
})

/** The list at its widest, 440px. */
export const listWidest = defineFixture({
  width,
  render: () => <FloatingScreenDemo listWidth={440} view="activity" timeline={settledTurns} composer={{}} />
})
