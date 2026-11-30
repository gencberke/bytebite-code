// View types for the session list composites. They describe what a row or card shows,
// not engine state: the engine contracts are generated later and mapped onto these.

export type SessionState =
  | 'working'
  | 'background'
  | 'needs-approval'
  | 'needs-answer'
  | 'done'
  | 'failed'
  | 'error'
  | 'delivery-unconfirmed'
  | 'idle'

export const sessionStateLabel: Record<SessionState, string> = {
  working: 'Working',
  background: 'Background tasks running',
  'needs-approval': 'Needs approval',
  'needs-answer': 'Needs answer',
  done: 'Done',
  failed: 'Failed',
  error: 'Error',
  'delivery-unconfirmed': 'Delivery unconfirmed',
  idle: 'Idle'
}

export type ProjectView = {
  id: string
  name: string
}

export type ProviderMarkId = 'claude' | 'codex'

export type ProviderView = {
  /** Accessible name, e.g. "Claude Code". */
  name: string
  mark?: ProviderMarkId
}

export type BranchView = {
  /** `worktree` when the session runs in its own worktree. */
  kind: 'branch' | 'worktree'
  name: string
}

export type SessionRowView = {
  title: string
  unread: boolean
  state: SessionState
  /** Relative time of the last activity, already formatted ("now", "2m", "5h"). */
  timeLabel: string
  project: ProjectView
  branch?: BranchView
  childCount: number
  provider: ProviderView
  /** The latest Turn's model as the catalog names it ("Opus 5.5"); the activity card shows it. */
  model?: string
  /** Why the session needs the user, or its latest reply; the activity card shows its opening. */
  preview?: string
}

export type SessionCardView = SessionRowView & { preview: string }
