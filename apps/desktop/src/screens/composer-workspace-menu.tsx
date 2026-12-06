import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { BranchSwitchConfirmation } from '@/components/composer/branch-picker'
import type { GitCheckoutView, WorkspaceChoice as WorkspaceChoiceView } from '@/components/new-session/new-session-view'
import { WorkspacePicker } from '@/components/new-session/workspace-picker'
import type { DraftState, WorkspaceCheckout, WorkspaceChoice, WorktreeList } from '@/generated/contracts'
import { branchListView } from './composer-branch-picker'

const draftTarget = { kind: 'draft' } as const

function folderName(path: string) {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path
}

export function workspaceChoiceView(choice: WorkspaceChoice | undefined): WorkspaceChoiceView {
  if (choice?.kind === 'newWorktree') return { kind: 'new-worktree', baseBranch: choice.base }
  if (choice?.kind === 'existingWorktree') return { kind: 'worktree', id: choice.path }
  return { kind: 'checkout' }
}

function workspaceChoice(view: WorkspaceChoiceView): WorkspaceChoice {
  if (view.kind === 'new-worktree') return { kind: 'newWorktree', base: view.baseBranch }
  if (view.kind === 'worktree') return { kind: 'existingWorktree', path: view.id }
  return { kind: 'checkout' }
}

/**
 * The project checkout's branch, which Current checkout works on and a new worktree starts from by
 * default; `HEAD` when it is detached. Before the worktrees are read, the draft's own checkout
 * stands for it unless an existing worktree is chosen.
 */
function checkoutBranch(
  checkout: WorkspaceCheckout,
  choice: WorkspaceChoice | undefined,
  list: WorktreeList | undefined
) {
  if (list && list.unavailable === null) return list.checkoutBranch ?? 'HEAD'
  if (choice?.kind === 'existingWorktree' || checkout.detached) return 'HEAD'
  return checkout.label
}

/**
 * New session's headline checkout in a Git folder (GEN-74): Current checkout with its branch
 * submenu, a new worktree from a chosen base, or an existing worktree. The draft keeps the choice;
 * a branch picked for the current checkout waits for the first message, as the branch picker's does.
 */
export function ComposerWorkspaceMenu({
  controller,
  setup,
  checkout
}: {
  controller: SessionController
  setup: DraftState
  checkout: WorkspaceCheckout
}) {
  const flow = controller.branches
  const branchState = useSyncExternalStore(flow.subscribe, flow.read)
  const [worktrees, setWorktrees] = useState<WorktreeList>()
  const reads = useRef(0)
  const trigger = useRef<HTMLButtonElement>(null)
  const source = controller.source.worktrees
  const choice = setup.workspaceChoice ?? undefined
  // A list read for another folder says nothing about this one.
  useEffect(() => {
    reads.current++
    setWorktrees(undefined)
  }, [setup.workspace])

  const current = checkoutBranch(checkout, choice, worktrees)
  const list = branchState.open === 'draft' && branchState.list?.status === 'ready' ? branchState.list.list : undefined
  const names = list && list.unavailable === null ? list.branches.map((branch) => branch.name) : []
  const listed =
    worktrees?.worktrees.map((worktree) => ({
      id: worktree.path,
      name: worktree.name,
      branch: worktree.branch ?? `detached at ${worktree.commit}`
    })) ?? []
  // The chosen worktree stays nameable before the list is read, or if it left the list.
  const chosen =
    choice?.kind === 'existingWorktree' && !listed.some((worktree) => worktree.id === choice.path)
      ? [{ id: choice.path, name: folderName(choice.path), branch: checkout.label }]
      : []
  const git: GitCheckoutView = {
    branch: current,
    branches: names.includes(current) || current === 'HEAD' ? names : [current, ...names],
    worktrees: [...chosen, ...listed]
  }
  const pending = branchState.draftChoice
  return (
    <>
      <WorkspacePicker
        appearance="headline"
        triggerRef={trigger}
        git={git}
        choice={workspaceChoiceView(choice)}
        checkoutLabel={pending?.branch ?? checkout.label}
        onChoiceChange={(next) => {
          const wanted = workspaceChoice(next)
          if (JSON.stringify(wanted) !== JSON.stringify(choice ?? { kind: 'checkout' }))
            void controller.chooseWorkspace(wanted)
        }}
        onOpenChange={(open) => {
          flow.setOpen(draftTarget, open)
          if (!open || !source) return
          const read = ++reads.current
          source.read().then(
            (next) => {
              if (read === reads.current) setWorktrees(next)
            },
            (error: unknown) => {
              if (read === reads.current)
                setWorktrees({ worktrees: [], checkoutBranch: null, unavailable: String(error) })
            }
          )
        }}
        checkoutBranches={
          flow.available
            ? {
                list: branchListView(branchState.open === 'draft' ? branchState.list : undefined),
                onPick: (branch, create) => void flow.pick(draftTarget, branch, create),
                error: branchState.open === 'draft' ? branchState.error : undefined
              }
            : undefined
        }
      />
      <BranchSwitchConfirmation
        confirmation={branchState.confirmation}
        onConfirm={flow.confirm}
        returnFocus={trigger}
      />
    </>
  )
}
