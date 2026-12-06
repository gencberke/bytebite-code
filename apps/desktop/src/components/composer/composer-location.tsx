import { BranchIcon, FolderGit2Icon } from '@/components/ui/icons'
import type { ComposerCheckoutView } from './composer-view'

/** The current Git checkout (branch, detached HEAD or linked worktree), read-only where no branch picker can switch it. */
export function ComposerCheckout({ checkout }: { checkout: ComposerCheckoutView }) {
  const Icon = checkout.isWorktree ? FolderGit2Icon : BranchIcon
  const title = checkout.isWorktree
    ? `Worktree · ${checkout.label}`
    : checkout.detached
      ? `Detached HEAD · ${checkout.label}`
      : `Branch · ${checkout.label}`
  return (
    <span
      data-slot="composer-checkout"
      title={title}
      className="flex min-w-0 max-w-44 items-center gap-1.5 text-row text-chat-foreground-faint"
    >
      <Icon className="size-4 shrink-0" aria-hidden="true" />
      <span className="truncate">{checkout.label}</span>
    </span>
  )
}
