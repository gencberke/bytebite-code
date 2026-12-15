// View types for starting a session. A session is created by its first message (answer 8),
// so these describe the choices shown before that message, not a session.
import type { ProjectView, ProviderView } from '@/components/session-list/session-list-view'

export type ProviderInstanceView = {
  id: string
  provider: ProviderView
  /** Shown only when the user has more than one instance of the provider, e.g. "Work". */
  name?: string
  /** Why it cannot start a session now, e.g. "Not signed in." The row stays visible, disabled. */
  unavailableReason?: string
}

/** Where the session works: the root of a project or a projectless workspace (O24). */
export type LaunchLocationView =
  | { kind: 'project'; project: ProjectView; git?: GitCheckoutView }
  /** A managed workspace's path is allocated on first send. */
  | { kind: 'folder'; path: string; managed?: boolean; git?: GitCheckoutView }

export type GitCheckoutView = {
  /** The branch checked out in the folder. */
  branch: string
  /** Local branches a new worktree can start from, the checked-out one included (answer 19). */
  branches: string[]
  /** Worktrees that already exist for this repository, which a session can use (G2). */
  worktrees: { id: string; name: string; branch: string }[]
  /** This platform cannot make worktrees, so New worktree is not offered. */
  newWorktreeUnavailable?: boolean
}

/** In a Git folder: work in the checkout itself, in a new worktree, or in an existing one (G2). */
export type WorkspaceChoice =
  { kind: 'checkout' } | { kind: 'new-worktree'; baseBranch: string } | { kind: 'worktree'; id: string }
