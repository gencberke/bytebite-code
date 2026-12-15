import { useMemo, useRef, useSyncExternalStore } from 'react'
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
 * stands for it; it is always the project checkout's.
 */
function checkoutBranch(checkout: WorkspaceCheckout, list: WorktreeList | undefined) {
  if (list && list.unavailable === null) return list.checkoutBranch ?? 'HEAD'
  return checkout.detached ? 'HEAD' : checkout.label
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
  const worktreeFlow = controller.worktrees
  // Only the worktree list: a delete preview elsewhere does not render this menu again.
  const worktreeList = useSyncExternalStore(worktreeFlow.subscribe, () => worktreeFlow.read().list)
  const trigger = useRef<HTMLButtonElement>(null)
  const choice = setup.workspaceChoice ?? undefined
  // A list read for another folder says nothing about this one.
  const worktrees = worktreeList?.workspace === setup.workspace ? worktreeList.value : undefined

  const current = checkoutBranch(checkout, worktrees)
  const draftList = branchState.open === 'draft' ? branchState.list : undefined
  // Mapped once per read, not on every render of New session (a sidebar update re-renders it).
  const branchList = useMemo(() => branchListView(draftList), [draftList])
  // Each list is mapped when its own read changes; picking a choice remaps neither.
  const branches = useMemo(() => {
    const names = branchList.status === 'ready' ? branchList.branches.map((branch) => branch.name) : []
    return names.includes(current) || current === 'HEAD' ? names : [current, ...names]
  }, [branchList, current])
  const listed = useMemo(
    () =>
      worktrees?.worktrees.map((worktree) => ({
        id: worktree.path,
        name: worktree.name,
        branch: worktree.branch ?? `detached at ${worktree.commit}`
      })) ?? [],
    [worktrees]
  )
  const chosenPath = choice?.kind === 'existingWorktree' ? choice.path : undefined
  const newWorktreeUnavailable = Boolean(setup.worktreesUnavailable)
  const git = useMemo((): GitCheckoutView => {
    // The chosen worktree stays nameable before the list is read, or if it left the list.
    const unlisted = chosenPath !== undefined && !listed.some((worktree) => worktree.id === chosenPath)
    return {
      branch: current,
      branches,
      worktrees: unlisted ? [{ id: chosenPath, name: folderName(chosenPath), branch: '' }, ...listed] : listed,
      newWorktreeUnavailable
    }
  }, [current, branches, listed, chosenPath, newWorktreeUnavailable])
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
          if (open) worktreeFlow.readWorktrees(setup.workspace)
        }}
        checkoutBranches={
          flow.available
            ? {
                list: branchList,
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
