import { useCallback, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import type { WorkspaceCheckout } from '@/generated/contracts'
import type { BranchView } from '@/components/session-list/session-list-view'
import { subscribeToNothing } from './session-background-tasks'

/**
 * The workspace checkouts the activity cards show. Subscribing while `active` is what watches
 * them, so Projects view costs no Git reads and the watch ends with the subscription.
 */
export function useSessionCheckouts(
  controller: SessionController,
  active: boolean
): ReadonlyMap<string, WorkspaceCheckout> | undefined {
  const source = controller.source.sessionCheckouts
  const subscribe = useCallback(
    (listener: () => void) => {
      if (!active || !source) return subscribeToNothing()
      const unsubscribe = source.subscribe(listener)
      const release = source.watch()
      return () => {
        release()
        unsubscribe()
      }
    },
    [active, source]
  )
  return useSyncExternalStore(subscribe, () => (active ? source?.read() : undefined))
}

/** A card's worktree: the branch a Session's own worktree has checked out. A plain checkout shows none. */
export function worktreeView(checkout: WorkspaceCheckout | undefined): BranchView | undefined {
  return checkout?.isWorktree ? { kind: 'worktree', name: checkout.label } : undefined
}
