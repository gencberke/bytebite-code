/** One local branch in the picker. */
export type BranchRowView = {
  name: string
  current: boolean
  /** The folder of another worktree that has it checked out; such a row cannot be picked. */
  worktree?: string
}

/** What the picker's list shows in place of, or as, its rows. */
export type BranchListView =
  | { status: 'loading' }
  | { status: 'ready'; branches: BranchRowView[] }
  | { status: 'unavailable'; reason: string }

/** Switching under other Sessions that work in the same folder asks first. */
export type BranchConfirmationView = { branch: string; workingSessions: string[] }

export const branchSwitchBlockedReason = 'Stop the agent to switch branch'
