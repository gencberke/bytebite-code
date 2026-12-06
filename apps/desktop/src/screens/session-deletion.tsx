import { useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { DeleteSessionDialog, type DeleteWorktreeView } from '@/components/session-list/delete-session-dialog'
import type { SessionDeletionPreview, SessionSummary } from '@/generated/contracts'

function worktreeView(preview: SessionDeletionPreview): DeleteWorktreeView | undefined {
  const worktree = preview.worktree
  if (!worktree) return undefined
  return {
    name: worktree.name,
    ...(worktree.branch === null ? {} : { branch: worktree.branch }),
    sharedWith: worktree.sharedWith,
    changed: worktree.changed,
    untracked: worktree.untracked,
    locked: worktree.locked,
    missing: worktree.missing,
    ...(worktree.unreadable === null ? {} : { unreadable: worktree.unreadable })
  }
}

/**
 * Deleting a Session. Its opener starts the preview read (`controller.worktrees.previewDeletion`).
 * For one in a worktree the app first reads what removal would delete and who
 * else uses it (GEN-74); a failed read still lets the user choose, and the engine checks again.
 */
export function SessionDeletion({
  controller,
  session,
  onClose
}: {
  controller: SessionController
  session: SessionSummary | undefined
  onClose: () => void
}) {
  const flow = controller.worktrees
  // Only the delete preview: reading New session's worktree list does not render this again.
  const preview = useSyncExternalStore(flow.subscribe, () => flow.read().deletion)
  const deletion = session?.worktree && preview?.sessionId === session.id ? preview : undefined
  const worktree: DeleteWorktreeView | 'loading' | undefined =
    !session?.worktree || !flow.available
      ? undefined
      : !deletion || deletion.status === 'loading'
        ? 'loading'
        : deletion.status === 'ready'
          ? worktreeView(deletion.preview)
          : {
              name: session.worktree.name,
              sharedWith: [],
              changed: 0,
              untracked: 0,
              locked: false,
              missing: false,
              unreadable: deletion.error
            }
  return (
    <DeleteSessionDialog
      open={session !== undefined}
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
      title={session?.title ?? ''}
      worktree={worktree}
      onConfirm={(removeWorktree) => {
        if (session)
          void controller.action({
            kind: 'deleteSession',
            commandId: controller.commandId(),
            sessionId: session.id,
            removeWorktree
          })
      }}
    />
  )
}
