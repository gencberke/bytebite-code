// View types for the session list composites. They describe what a row or card shows,
// not engine state: the engine contracts are generated later and mapped onto these.

export type SessionState =
  'working' | 'needs-approval' | 'needs-answer' | 'done' | 'failed' | 'error' | 'delivery-unconfirmed' | 'idle'

export const sessionStateLabel: Record<SessionState, string> = {
  working: 'Working',
  'needs-approval': 'Needs approval',
  'needs-answer': 'Needs answer',
  done: 'Done',
  failed: 'Failed',
  error: 'Error',
  'delivery-unconfirmed': 'Delivery unconfirmed',
  idle: 'Idle'
}

export type ProjectColor = 'teal' | 'violet' | 'amber' | 'rose' | 'sky' | 'lime' | 'orange' | 'fuchsia'

export type ProjectView = {
  id: string
  name: string
  /** One or two letters shown on the project tile. */
  initials: string
  color: ProjectColor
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
  model: string
  provider: ProviderView
  /**
   * Why the session needs the user, or its latest reply: the start of the last line of a row or
   * card. The engine's session summary does not carry it yet, so the app's rows show none.
   */
  preview?: string
}

export type SessionCardView = SessionRowView & { preview: string }
