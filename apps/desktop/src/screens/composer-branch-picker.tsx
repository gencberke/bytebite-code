import { useSyncExternalStore } from 'react'
import { branchTargetKey, type BranchListState } from '@/app/branch-flow'
import type { SessionController } from '@/app/session-controller'
import { BranchPicker } from '@/components/composer/branch-picker'
import { branchSwitchBlockedReason, type BranchListView } from '@/components/composer/branch-picker-view'
import { ComposerCheckout } from '@/components/composer/composer-location'
import type { BranchTarget, WorkspaceCheckout } from '@/generated/contracts'

export function branchListView(state: BranchListState | undefined): BranchListView {
  if (!state || state.status === 'loading') return { status: 'loading' }
  const { list } = state
  if (list.unavailable !== null) return { status: 'unavailable', reason: list.unavailable }
  return {
    status: 'ready',
    branches: list.branches.map((branch) => ({
      name: branch.name,
      current: branch.current,
      ...(branch.worktree === null
        ? {}
        : { worktree: branch.worktree.split(/[\\/]/).filter(Boolean).at(-1) || branch.worktree })
    }))
  }
}

/**
 * The checkout label of the composer in view and its branch picker. An open Session switches on
 * pick; New session shows its pending choice until the first message switches to it.
 */
export function ComposerBranchPicker({
  controller,
  target,
  checkout,
  working = false,
  appearance
}: {
  controller: SessionController
  target: BranchTarget
  checkout: WorkspaceCheckout
  /** The Session's own Turn works or stops: its checkout cannot change. */
  working?: boolean
  /** `headline`: New session's headline word; the label (default) elsewhere. */
  appearance?: 'label' | 'headline'
}) {
  const flow = controller.branches
  const state = useSyncExternalStore(flow.subscribe, flow.read)
  if (!flow.available) return appearance === 'headline' ? checkout.label : <ComposerCheckout checkout={checkout} />
  const open = state.open === branchTargetKey(target)
  const choice = target.kind === 'draft' ? state.draftChoice : undefined
  return (
    <BranchPicker
      appearance={appearance}
      checkout={choice ? { label: choice.branch, isWorktree: checkout.isWorktree, detached: false } : checkout}
      list={open ? branchListView(state.list) : undefined}
      open={open}
      onOpenChange={(next) => flow.setOpen(target, next)}
      onPick={(branch, create) => void flow.pick(target, branch, create)}
      disabledReason={working ? branchSwitchBlockedReason : undefined}
      switching={open && state.switching}
      error={open ? state.error : undefined}
      confirmation={state.confirmation}
      onConfirm={flow.confirm}
    />
  )
}
