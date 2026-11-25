import { BranchIcon, FolderGit2Icon, FolderIcon } from '@/components/ui/icons'
import type { ReactNode } from 'react'
import type { ComposerCheckoutView } from './composer-view'

/** The current Git checkout (branch, detached HEAD or linked worktree) beside the project chip. */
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

/** The workspace and current checkout of an open Session. The checkout may be a branch picker in its place. */
export function ComposerLocation({
  workspace,
  projectName,
  checkout,
  checkoutControl
}: {
  workspace: string
  projectName?: string
  checkout?: ComposerCheckoutView
  /** Replaces the read-only checkout label, such as with the branch picker. */
  checkoutControl?: ReactNode
}) {
  const label = projectName ?? (workspace.split(/[\\/]/).filter(Boolean).at(-1) || workspace)
  return (
    <>
      <span
        data-slot="composer-project"
        title={workspace}
        className="flex min-w-0 max-w-52 items-center gap-1.5 text-row text-chat-foreground-faint"
      >
        <FolderIcon className="size-4 shrink-0" aria-hidden="true" />
        <span className="truncate">{label}</span>
      </span>
      {checkoutControl ?? (checkout ? <ComposerCheckout checkout={checkout} /> : null)}
    </>
  )
}
