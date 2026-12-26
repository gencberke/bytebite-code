import { FolderGit2Icon } from '@/components/ui/icons'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { cn } from '@/lib/class-names'
import { ProjectIcon } from './project-icon'
import { ProviderMark } from './provider-mark'
import { SessionCard } from './session-card'
import { SessionInteractionDemo } from './session-interaction-demo'
import { SessionSection } from './session-list-groups'
import { sessions } from './session-list-samples'
import type { BranchView, ProjectView, SessionCardView } from './session-list-view'
import { activityLabels } from './session-list-wording'
import { ChildSessionsToggle, SessionMetaLine } from './session-meta-line'
import { SessionStateIcon } from './session-state-icon'
import { SessionSurface } from './session-surface'

/** Needs you: each card says why by its mark alone. */
export const needsYou = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={sessions.idempotency} current />
      <SessionCard session={sessions.engineIpc} />
      <SessionCard session={sessions.question} />
      <SessionCard session={sessions.outline} />
      <SessionCard session={sessions.relatedWork} />
    </SidebarFrame>
  )
})

/** A held queue (GEN-245): its messages wait for Resume, so the card keeps its mark, read or not. */
export const queuePaused = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={sessions.heldQueue} />
      <SessionCard session={{ ...sessions.heldQueue, unread: true }} />
    </SidebarFrame>
  )
})

export const recent = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={sessions.literature} />
      <SessionCard session={sessions.designReference} />
      <SessionCard session={sessions.flakyTest} />
    </SidebarFrame>
  )
})

/** The list holds several computers: each card names its own after the Project. */
export const devices = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard
        session={{ ...sessions.idempotency, device: { name: 'Mac Server', kind: 'desktop', online: true } }}
      />
      <SessionCard
        session={{ ...sessions.engineIpc, device: { name: 'Mac Air', kind: 'laptop', online: true } }}
        current
      />
      <SessionCard
        session={{ ...sessions.designReference, device: { name: 'Windows', kind: 'desktop', online: false } }}
      />
    </SidebarFrame>
  )
})

export const shortPreviewAndLongTitle = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={{ ...sessions.flakyTest, preview: 'Done.' }} />
      <SessionCard
        session={{
          ...sessions.designReference,
          title: 'Design reference HTML for the sidebar, the composer and the request cards'
        }}
      />
    </SidebarFrame>
  )
})

export const keyboardAndPointer = defineFixture({ render: () => <SessionInteractionDemo variant="card" /> })

type TimedCardSample = Omit<SessionCardView, 'project'> & {
  project?: ProjectView
  /** Relative age ("2m", "2h", "1d") or live working duration ("42s"). */
  timeLabel: string
}

function PendingProjectAndWorktree({ project, branch }: { project?: ProjectView; branch?: BranchView }) {
  const worktree = branch?.kind === 'worktree' ? branch : undefined
  return (
    <span className="flex min-w-0 flex-1 items-center gap-1.5 text-fade text-xs text-sidebar-secondary-foreground">
      {project ? <ProjectIcon className="size-3.5 shrink-0" /> : null}
      <span className="shrink-0">{project?.name ?? activityLabels.withoutProject}</span>
      {worktree ? (
        <span title={`Worktree · ${worktree.name}`} className="ml-1.5 flex shrink-0 items-center gap-1.5">
          <FolderGit2Icon aria-hidden="true" className="size-3.5 shrink-0" />
          <span className="sr-only">Worktree</span>
          {worktree.name}
        </span>
      ) : null}
    </span>
  )
}

function PendingTimedSessionCard({
  session,
  placement,
  current
}: {
  session: TimedCardSample
  placement: 'top-row' | 'meta-line'
  current?: boolean
}) {
  return (
    <SessionSurface label={session.title} current={current} className="gap-1 px-2 py-2">
      <div className="relative flex min-w-0 items-center gap-2">
        <PendingProjectAndWorktree project={session.project} branch={session.branch} />
        {placement === 'top-row' ? (
          <span className="flex shrink-0 items-center gap-1.5 text-xs text-sidebar-secondary-foreground">
            <SessionStateIcon state={session.state} />
            <span className="whitespace-nowrap tabular-nums">{session.timeLabel}</span>
          </span>
        ) : (
          <SessionStateIcon state={session.state} />
        )}
      </div>
      <span className={cn('text-fade text-row', session.unread && 'font-medium')}>{session.title}</span>
      {placement === 'top-row' ? (
        <SessionMetaLine session={session} />
      ) : (
        <div className="flex min-w-0 items-center gap-2 text-xs">
          {session.preview ? <p className="min-w-0 flex-1 text-fade text-muted-foreground">{session.preview}</p> : null}
          <span className="ml-auto flex shrink-0 items-center gap-1.5 text-sidebar-secondary-foreground">
            {session.childCount > 0 ? <ChildSessionsToggle count={session.childCount} /> : null}
            <span className="whitespace-nowrap tabular-nums">{session.timeLabel}</span>
            <ProviderMark provider={session.provider} />
          </span>
        </div>
      )}
    </SessionSurface>
  )
}

function TimedActivityPreview({ placement }: { placement: 'top-row' | 'meta-line' }) {
  return (
    <SidebarFrame>
      <SessionSection label={activityLabels.working} count={1}>
        <PendingTimedSessionCard session={{ ...sessions.literature, timeLabel: '42s' }} placement={placement} />
      </SessionSection>
      <SessionSection label={activityLabels.today}>
        <PendingTimedSessionCard session={sessions.backpressure} placement={placement} current />
        <PendingTimedSessionCard session={sessions.engineIpc} placement={placement} />
        <PendingTimedSessionCard session={sessions.flakyTest} placement={placement} />
      </SessionSection>
      <SessionSection label={activityLabels.yesterday}>
        <PendingTimedSessionCard session={{ ...sessions.settlementStates, timeLabel: '1d' }} placement={placement} />
        <PendingTimedSessionCard
          session={{
            ...sessions.designReference,
            project: undefined,
            state: 'idle',
            unread: false,
            timeLabel: '1d'
          }}
          placement={placement}
        />
      </SessionSection>
    </SidebarFrame>
  )
}

/**
 * Pending (GEN-304, recommended): relative age and working duration on the card's top row beside
 * the state icon, restoring the pre-GEN-290 time slot while keeping states icon-only.
 */
export const timeTopRowRecommended = defineFixture({
  render: () => <TimedActivityPreview placement="top-row" />
})

/**
 * Pending (GEN-304, alternative): relative age and working duration on the bottom meta line beside
 * the harness mark, keeping the top row strictly Project/worktree and icon-only state.
 */
export const timeMetaLineAlternative = defineFixture({
  render: () => <TimedActivityPreview placement="meta-line" />
})
