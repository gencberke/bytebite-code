import type { DeviceKind } from '@/components/remote/remote-view'

// View types for the session list composites. They describe what a row or card shows,
// not engine state: the engine contracts are generated later and mapped onto these.

export type SessionState =
  | 'working'
  | 'background'
  | 'needs-approval'
  | 'needs-answer'
  | 'paused'
  | 'done'
  | 'failed'
  | 'limited'
  | 'error'
  | 'delivery-unconfirmed'
  | 'idle'

export const sessionStateLabel: Record<SessionState, string> = {
  working: 'Working',
  background: 'Background tasks running',
  'needs-approval': 'Needs approval',
  'needs-answer': 'Needs answer',
  paused: 'Queue paused',
  done: 'Done',
  failed: 'Failed',
  limited: 'Usage limit reached',
  error: 'Error',
  'delivery-unconfirmed': 'Delivery unconfirmed',
  idle: 'Idle'
}

export type ProjectView = {
  root?: string
  id: string
  name: string
}

export type ProviderMarkId = 'claude' | 'codex' | 'antigravity' | 'opencode'

export type ProviderView = {
  /** Accessible name, e.g. "Claude Code". */
  name: string
  mark?: ProviderMarkId
}

export type BranchView = {
  /** `worktree` when the session runs in its own worktree. */
  kind: 'branch' | 'worktree'
  /** The branch name, or the short commit of a detached HEAD. */
  name: string
}

/** The computer a Session runs on, once the list holds more than this one. */
export type SessionDevice = { name: string; kind?: DeviceKind; online: boolean }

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
  /** Why the session needs the user, or its latest reply: the start of an activity card's last line. */
  preview?: string
}

export type SessionCardView = SessionRowView & { preview: string }
