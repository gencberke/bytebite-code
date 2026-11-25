import { useContext, useSyncExternalStore, type ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import type { SessionRowView, SessionState } from './session-list-view'
import { PresentationClock } from '@/lib/presentation-clock'
import { SessionMetaLine } from './session-meta-line'
import { activityTimeLabel } from './session-list-wording'
import { SessionStateIcon } from './session-state-icon'
import { SessionSurface } from './session-surface'
import { SessionTitleEditor } from './session-title-editor'

const depthIndent = ['', 'ml-4', 'ml-8'] as const

type SessionRowProps = {
  session: Omit<SessionRowView, 'project' | 'timeLabel'> & ({ timeLabel: string } | { lastActivityAtMs: number })
  current?: boolean
  /** Nesting level for child sessions shown under their parent. */
  depth?: 0 | 1 | 2
  /** Inside a project group: the title starts where the project name starts (past the tile). */
  underProject?: boolean
  childrenExpanded?: boolean
  onSelect?: () => void
  /** The title is being renamed in place. */
  renaming?: boolean
  onRenameCommit?: (title: string) => void
  onRenameCancel?: () => void
  onToggleChildren?: () => void
  actions?: ReactNode
}

/** Only the displayed age subscribes to minute ticks, and only a changed label renders again. */
function SessionActivityTime({ timestamp }: { timestamp: number }) {
  return useMinuteValue((now) => activityTimeLabel(timestamp, now))
}

const unsubscribed = () => () => {}

/** A value of the minute clock; `active: false` reads it once without waking on later minutes. */
function useMinuteValue<T>(read: (now: number) => T, active = true): T {
  const clock = useContext(PresentationClock)
  const subscribe = active ? (clock.subscribeMinute ?? clock.subscribe) : unsubscribed
  const now = clock.getMinuteSnapshot ?? clock.getSnapshot ?? clock.now
  return useSyncExternalStore(subscribe, () => read(now()))
}

/** While these last, the state itself is the news; an age beside it adds nothing. */
const statesWithoutAge = new Set<SessionState>(['working', 'background', 'needs-approval', 'needs-answer'])

/** How long a read Session keeps its Done tick after it finished. Unread keeps it until read. */
const readDoneTickMs = 5 * 60_000

/**
 * The state the row shows. A Done the user has read fades back to idle a few minutes after the
 * Session finished, so ticks mark only news (after T3 Code's unseen completion).
 */
function useShownState(session: SessionRowProps['session']): SessionState {
  const finishedAt =
    session.state === 'done' && !session.unread && 'lastActivityAtMs' in session ? session.lastActivityAtMs : undefined
  const clock = useContext(PresentationClock)
  // Only a read Done whose tick has not faded yet waits for the minute that fades it.
  const fading = finishedAt !== undefined && clock.now() - finishedAt < readDoneTickMs
  const fresh = useMinuteValue((now) => now - (finishedAt ?? now) < readDoneTickMs, fading)
  return finishedAt === undefined || (fading && fresh) ? session.state : 'idle'
}

/**
 * Two-line session row of the project view: title, state and time; then the latest turn with
 * child sessions, a worktree, the model and its provider's mark at its end.
 */
export function SessionRow({
  session,
  current,
  depth = 0,
  underProject,
  childrenExpanded,
  onSelect,
  renaming,
  onRenameCommit,
  onRenameCancel,
  onToggleChildren,
  actions
}: SessionRowProps) {
  const state = useShownState(session)
  const showAge = !statesWithoutAge.has(state)
  // With a pointer, the actions take the end of the row instead of narrowing it: the age's place,
  // or the state mark's when no age is shown (the button is as wide as the mark and its gap).
  const hiddenUnderActions =
    actions &&
    'can-hover:group-hover/session:invisible can-hover:group-focus-within/session:invisible can-hover:group-has-[[data-state=open]]/session:invisible'
  return (
    <SessionSurface
      label={session.title}
      current={current}
      onSelect={onSelect}
      className={cn('group/session gap-0.5 py-1.5 pr-2', underProject ? 'pl-8' : 'pl-2', depthIndent[depth])}
    >
      <div className="relative flex min-w-0 items-center gap-2">
        {renaming && onRenameCommit && onRenameCancel ? (
          <SessionTitleEditor title={session.title} onCommit={onRenameCommit} onCancel={onRenameCancel} />
        ) : (
          <span className={cn('min-w-0 flex-1 text-fade text-row', session.unread && 'font-medium')}>
            {session.title}
          </span>
        )}
        <SessionStateIcon state={state} className={showAge ? undefined : hiddenUnderActions || undefined} />
        {showAge ? (
          <span className={cn('shrink-0 text-xs text-sidebar-secondary-foreground tabular-nums', hiddenUnderActions)}>
            {'timeLabel' in session ? session.timeLabel : <SessionActivityTime timestamp={session.lastActivityAtMs} />}
          </span>
        ) : null}
        {actions ? (
          <div
            className="flex can-hover:absolute can-hover:inset-y-0 can-hover:right-0 can-hover:items-center can-hover:opacity-0 can-hover:group-hover/session:opacity-100 can-hover:group-focus-within/session:opacity-100 can-hover:group-has-[[data-state=open]]/session:opacity-100"
            onClick={(event) => event.stopPropagation()}
            onKeyDown={(event) => event.stopPropagation()}
          >
            {actions}
          </div>
        ) : null}
      </div>
      <SessionMetaLine session={session} childrenExpanded={childrenExpanded} onToggleChildren={onToggleChildren} />
    </SessionSurface>
  )
}
