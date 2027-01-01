// PLANNED (D-108, approved by the owner 2026-12-31): Project rows without an indent, and a folded
// Project that still says what waits. The app does not do this yet. Delete this preview when it is built.
import { useState } from 'react'
import { SessionScreen, settledTurns } from '@/components/app-shell/session-screen-demo'
import { IconButton } from '@/components/ui/icon-button'
import { DotsHorizontalIcon, PlusIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { ProjectIcon } from './project-icon'
import { MoreSessions, ProjectGroup, SessionSection } from './session-list-groups'
import { providers } from './session-list-samples'
import { type ProviderView, type SessionRowView, type SessionState } from './session-list-view'
import { SessionRow } from './session-row'
import { SessionStateIcon } from './session-state-icon'

type SampleSession = Omit<SessionRowView, 'project'>
const row = (
  title: string,
  provider: ProviderView,
  timeLabel: string,
  state: SessionState = 'idle',
  extra: Partial<SampleSession> = {}
): SampleSession => ({ title, provider, timeLabel, state, unread: false, childCount: 0, ...extra })

const { claude, codex, antigravity, opencode } = providers
const pinned = row('Review the settings migration', codex, '3h')
type AgedSession = SampleSession & { idleMinutes: number }
const aged = (idleMinutes: number, ...args: Parameters<typeof row>): AgedSession => ({ ...row(...args), idleMinutes })
const day = 1440

/** Newest created first, as the app orders them. */
const sampleProjects: { name: string; folded?: boolean; sessions: AgedSession[] }[] = [
  {
    name: 'bytebite-code',
    sessions: [
      aged(0, 'Build the first slice of the new sync engine', codex, 'now', 'working', { childCount: 2 }),
      aged(4, 'Simplify the comments in the parser', antigravity, '4m', 'needs-approval'),
      aged(13, 'Audit the queue for lost and repeated messages', codex, '13m', 'done', { unread: true }),
      aged(3 * day, 'Check the parallel subagent setting', codex, '3d'),
      aged(48, 'Reach the Linux and Windows machines', codex, '48m'),
      aged(4 * day, 'Move the storage layer', codex, '4d'),
      aged(5 * day, 'Find out why the build stalls', antigravity, '5d'),
      // Created long ago and resumed today: today's shelf hides it.
      aged(120, 'Question the history design', claude, '2h'),
      aged(6 * day, 'Weigh the streaming design', claude, '6d'),
      aged(12 * day, 'Look into the draft errors', opencode, '12d')
    ]
  },
  {
    name: 'ledger-api',
    folded: true,
    sessions: [
      aged(1, 'Summarize the settlement notes', codex, '1m', 'working'),
      aged(9, 'Add idempotency keys to payments', codex, '9m', 'needs-approval'),
      aged(30, 'Pick a chart library', claude, '30m', 'needs-answer'),
      aged(3 * day, 'Flaky settlement test', claude, '3d')
    ]
  },
  { name: 'thesis-notes', folded: true, sessions: [aged(2 * day, 'Outline chapter 3', claude, '2d')] },
  {
    name: 'portfolio',
    sessions: [
      aged(day, 'Tighten the landing copy', claude, '1d'),
      aged(7 * day, 'Try a darker hero', antigravity, '7d')
    ]
  }
]

const waitsOnUser: SessionState[] = [
  'needs-approval',
  'needs-answer',
  'error',
  'failed',
  'limited',
  'delivery-unconfirmed'
]
const byUrgency: SessionState[] = [...waitsOnUser, 'paused', 'working', 'background', 'done']
const shelfSize = 5

function shelve(sessions: AgedSession[], byActivity: boolean) {
  const ranked = byActivity ? [...sessions].sort((a, b) => a.idleMinutes - b.idleMinutes) : sessions
  const first = new Set(ranked.slice(0, shelfSize))
  return sessions.filter((session) => first.has(session) || (session.state !== 'idle' && session.state !== 'done'))
}

/** The approved Project: flush rows, a quiet name, and what waits while it is folded. */
function PlannedProject({ project }: { project: (typeof sampleProjects)[number] }) {
  const [expanded, setExpanded] = useState(!project.folded)
  const [showAll, setShowAll] = useState(false)
  const { name, sessions } = project
  const shelf = shelve(sessions, true)
  const shown = showAll ? sessions : shelf
  return (
    <section
      aria-label={name}
      data-folded={!expanded || undefined}
      // Folded Projects stand together as a list; space marks only where an open one begins or ends.
      className="flex flex-col gap-0.5 not-first-of-type:mt-3 [[data-folded]+&[data-folded]]:mt-0"
    >
      <div className="group/project flex h-control-md items-center gap-1 rounded-md pr-2 text-sidebar-secondary-foreground transition-colors hover:bg-sidebar-row-hover">
        <RowButton
          variant="quiet"
          aria-expanded={expanded}
          onClick={() => setExpanded(!expanded)}
          className="h-full min-w-0 flex-1 gap-2 pl-2"
        >
          <ProjectIcon open={expanded} />
          <span className="min-w-0 flex-1 text-fade text-row font-medium">{name}</span>
        </RowButton>
        <span className="hidden items-center group-focus-within/project:flex group-hover/project:flex">
          <IconButton size="xs" label={`New session in ${name}`}>
            <PlusIcon />
          </IconButton>
          <IconButton size="xs" label={`Project actions: ${name}`}>
            <DotsHorizontalIcon />
          </IconButton>
        </span>
        {expanded ? null : <FoldedWaiting sessions={sessions} />}
      </div>
      {expanded ? (
        <>
          {shown.map((session) => (
            <SessionRow
              key={session.title}
              session={session}
              current={session === sampleProjects[0]?.sessions[0]}
              actions={
                <IconButton size="xs" label="Session actions">
                  <DotsHorizontalIcon />
                </IconButton>
              }
            />
          ))}
          <MoreSessions
            underProject // its text starts where the titles start
            more={sessions.length - shown.length}
            canShowLess={showAll && shelf.length < sessions.length}
            onShowMore={() => setShowAll(true)}
            onShowLess={() => setShowAll(false)}
          />
        </>
      ) : null}
    </section>
  )
}

/** The count, then the most pressing state in the rows' own state column. */
function FoldedWaiting({ sessions }: { sessions: AgedSession[] }) {
  const state = byUrgency.find((candidate) => sessions.some((session) => session.state === candidate))
  if (!state) return null
  const waiting = sessions.filter((session) => waitsOnUser.includes(session.state)).length
  return (
    <span className="flex shrink-0 items-center gap-1.5">
      {waiting > 0 ? (
        <span className="text-xs tabular-nums">
          {waiting}
          <span className="sr-only"> waiting on you</span>
        </span>
      ) : null}
      <SessionStateIcon state={state} />
    </span>
  )
}

function PlannedView() {
  return (
    <>
      <SessionSection label="Pinned" count={1}>
        <SessionRow session={pinned} />
      </SessionSection>
      <SessionSection label="Projects" headless>
        {sampleProjects.map((project) => (
          <PlannedProject key={project.name} project={project} />
        ))}
      </SessionSection>
    </>
  )
}

/** The same Projects with today's rows, order and folding. */
function TodayView() {
  return (
    <>
      <SessionSection label="Pinned" count={1}>
        <SessionRow session={pinned} />
      </SessionSection>
      <SessionSection label="Projects" headless>
        {sampleProjects.map(({ name, folded, sessions }) => (
          <ProjectGroup
            key={name}
            project={{ id: name, name }}
            expanded={!folded}
            onToggle={() => undefined}
            onNewSession={() => undefined}
          >
            {shelve(sessions, false).map((session) => (
              <SessionRow
                key={session.title}
                session={session}
                current={session === sampleProjects[0]?.sessions[0]}
                underProject
              />
            ))}
            <MoreSessions
              underProject
              more={sessions.length - shelve(sessions, false).length}
              canShowLess={false}
              onShowMore={() => undefined}
              onShowLess={() => undefined}
            />
          </ProjectGroup>
        ))}
      </SessionSection>
    </>
  )
}

export const comparison = defineFixture({
  render: () => (
    <div className="flex gap-6">
      <div className="flex flex-col gap-2">
        <span className="text-label">Today</span>
        <SidebarFrame>
          <TodayView />
        </SidebarFrame>
      </div>
      <div className="flex flex-col gap-2">
        <span className="text-label">Approved</span>
        <SidebarFrame>
          <PlannedView />
        </SidebarFrame>
      </div>
    </div>
  )
})

export const inApp = defineFixture({
  width: 1280,
  render: () => <SessionScreen sidebar={<PlannedView />} timeline={settledTurns} composer={{}} />
})
