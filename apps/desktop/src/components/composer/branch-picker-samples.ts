import type { BranchConfirmationView, BranchRowView } from './branch-picker-view'
import type { ComposerCheckoutView } from './composer-view'

export const mainCheckout: ComposerCheckoutView = { label: 'main', isWorktree: false, detached: false }

export const branches: BranchRowView[] = [
  { name: 'main', current: true },
  { name: 'feature/branch-picker', current: false },
  { name: 'fix/composer-focus', current: false },
  { name: 'release/0.4', current: false, worktree: 'bytebite-code-release' },
  { name: 'spike/remote-branches', current: false }
]

export const refusedMessage =
  'error: Your local changes to the following files would be overwritten by checkout:\n\tsrc/main.ts\nPlease commit your changes or stash them before you switch branches.'

export const workingSessions: BranchConfirmationView = {
  branch: 'feature/branch-picker',
  workingSessions: ['Tidy the composer track', 'Port the Files panel tree']
}
