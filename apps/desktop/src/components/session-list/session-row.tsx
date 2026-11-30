import type { ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import type { SessionRowView } from './session-list-view'
import { SessionAge, showsAge, useShownState, type SessionActivity } from './session-activity-time'
import { ChildSessionsToggle } from './session-meta-line'
import { ProviderMark } from './provider-mark'
import { SessionStateIcon } from './session-state-icon'
import { SessionSurface } from './session-surface'
import { SessionTitleEditor } from './session-title-editor'

const depthIndent = ['', 'ml-4', 'ml-8'] as const

type SessionRowProps = {
  session: Omit<SessionRowView, 'project' | 'timeLabel'> & SessionActivity
  current?: boolean
  /** Nesting level for child sessions shown under their parent. */
  depth?: 0 | 1 | 2
  /** Inside a project group: the harness mark starts where the project name starts (past the folder). */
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

/**
 * One-line session row of the project view: the harness mark, the title, then the state and
 * time. The latest Turn stays in the activity card, so a project's Sessions read as a compact list.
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
  const showAge = showsAge(state)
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
      className={cn('group/session py-1.5 pr-2', underProject ? 'pl-8' : 'pl-2', depthIndent[depth])}
    >
      <div className="relative flex min-w-0 items-center gap-2">
        <span className="flex shrink-0 text-sidebar-secondary-foreground">
          <ProviderMark provider={session.provider} />
        </span>
        {renaming && onRenameCommit && onRenameCancel ? (
          <SessionTitleEditor title={session.title} onCommit={onRenameCommit} onCancel={onRenameCancel} />
        ) : (
          <span className={cn('min-w-0 flex-1 text-fade text-row', session.unread && 'font-medium')}>
            {session.title}
          </span>
        )}
        {session.childCount > 0 && (
          <ChildSessionsToggle count={session.childCount} expanded={childrenExpanded} onToggle={onToggleChildren} />
        )}
        <SessionStateIcon state={state} className={showAge ? undefined : hiddenUnderActions || undefined} />
        {showAge ? (
          <span className={cn('shrink-0 text-xs text-sidebar-secondary-foreground tabular-nums', hiddenUnderActions)}>
            <SessionAge session={session} />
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
    </SessionSurface>
  )
}
