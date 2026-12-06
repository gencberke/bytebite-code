import { useEffect, useState } from 'react'
import type { SessionController } from '@/app/session-controller'
import { DeleteSessionDialog, type DeleteWorktreeView } from '@/components/session-list/delete-session-dialog'
import type { SessionDeletionPreview, SessionSummary } from '@/generated/contracts'

type Preview = { sessionId: string; worktree: DeleteWorktreeView | undefined }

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
 * Deleting a Session. For one in a worktree the app first reads what removal would delete and who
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
  const [preview, setPreview] = useState<Preview>()
  const source = controller.source.worktrees
  const sessionId = session?.worktree ? session.id : undefined
  const worktreeName = session?.worktree?.name
  useEffect(() => {
    if (!sessionId || !source) return
    let current = true
    source.previewDeletion(sessionId).then(
      (read) => {
        if (current) setPreview({ sessionId, worktree: worktreeView(read) })
      },
      (error: unknown) => {
        if (!current) return
        setPreview({
          sessionId,
          worktree: {
            name: worktreeName ?? '',
            sharedWith: [],
            changed: 0,
            untracked: 0,
            locked: false,
            missing: false,
            unreadable: String(error)
          }
        })
      }
    )
    return () => {
      current = false
    }
  }, [sessionId, worktreeName, source])

  const worktree =
    !session?.worktree || !source
      ? undefined
      : preview?.sessionId === session.id
        ? preview.worktree
        : ('loading' as const)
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
