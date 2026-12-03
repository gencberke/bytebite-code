// Design (pending proposal, GEN-289; not approved, not wired into the app): the floating layout's
// detail column. It extends the Session popover's view only with data the app already has
// elsewhere: the worktree mark (the session list's `BranchView`, the composer's checkout), the
// runtime mode (the composer's picker), the child Sessions (the sidebar's rows) and the Turn's
// task list (the tray above the composer).
import type { RuntimeModeView } from '@/components/composer/composer-view'
import type { SessionRowView } from '@/components/session-list/session-list-view'
import type { TaskListView } from '@/components/session-timeline/timeline-view'
import type { SessionInspectorView } from './session-inspector-view'

/** A Session this one delegated work to, as its sidebar row shows it. */
export type ChildSessionView = Pick<SessionRowView, 'title' | 'state' | 'timeLabel' | 'provider'> & { id: string }

export type SessionDetailView = SessionInspectorView & {
  /** The Session runs in its own linked worktree rather than the project's checkout. */
  worktree?: boolean
  /** How the agent may act: the composer's runtime mode. */
  mode?: Pick<RuntimeModeView, 'label' | 'icon' | 'warning'>
  /** Sessions this one delegated work to; the card leaves when there are none. */
  children?: ChildSessionView[]
  /** The running Turn's task list, when it shows here instead of above the composer (a variant). */
  taskList?: TaskListView
}
