import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { DeleteSessionDialog, type DeleteWorktreeView, type WorktreeRemovalLayout } from './delete-session-dialog'
import { sessions } from './session-list-samples'
import { SessionContextMenu, SessionMenuButton, type SessionMenuView } from './session-menu'
import { RemoveProjectDialog } from './remove-project-dialog'
import { SessionRow } from './session-row'
import type { SessionRowView } from './session-list-view'

/** A row with its context menu, wired to local state: right-click it to try the actions. */
function MenuRow({
  session: initial,
  renaming: startRenaming = false,
  deleting = false
}: {
  session: SessionRowView
  renaming?: boolean
  deleting?: boolean
}) {
  const [session, setSession] = useState(initial)
  const [view, setView] = useState<SessionMenuView>({ pinned: false, unread: initial.unread ?? false })
  const [renaming, setRenaming] = useState(startRenaming)
  const [confirmingDelete, setConfirmingDelete] = useState(deleting)

  return (
    <>
      <SessionContextMenu
        title={session.title}
        view={view}
        actions={{
          onRename: () => setRenaming(true),
          onTogglePin: () => setView((current) => ({ ...current, pinned: !current.pinned })),
          onToggleUnread: () => {
            setView((current) => ({ ...current, unread: !current.unread }))
            setSession((current) => ({ ...current, unread: !current.unread }))
          },
          onFork: () => undefined,
          onArchive: () => undefined,
          onDelete: () => setConfirmingDelete(true)
        }}
      >
        <SessionRow
          session={session}
          renaming={renaming}
          onRenameCommit={(title) => {
            setSession((current) => ({ ...current, title }))
            setRenaming(false)
          }}
          onRenameCancel={() => setRenaming(false)}
        />
      </SessionContextMenu>
      <DeleteSessionDialog
        open={confirmingDelete}
        onOpenChange={setConfirmingDelete}
        title={session.title}
        onConfirm={() => undefined}
      />
    </>
  )
}

export const rightClickForMenu = defineFixture({
  render: () => (
    <SidebarFrame>
      <MenuRow session={sessions.designReference} />
      <MenuRow session={sessions.backpressure} />
    </SidebarFrame>
  )
})

export const renamingInPlace = defineFixture({
  render: () => (
    <SidebarFrame>
      <MenuRow session={sessions.engineIpc} renaming />
    </SidebarFrame>
  )
})

export const deleteWithWorktree = defineFixture({
  render: () => (
    <SidebarFrame>
      <MenuRow session={sessions.backpressure} deleting />
    </SidebarFrame>
  )
})

export const rowActionsMenuOpen = defineFixture({
  render: () => (
    <SidebarFrame>
      <div className="h-80">
        <SessionRow
          session={sessions.designReference}
          actions={
            <SessionMenuButton
              title={sessions.designReference.title}
              view={{ pinned: false, unread: true }}
              actions={{
                onRename: () => undefined,
                onTogglePin: () => undefined,
                onToggleUnread: () => undefined,
                onDelete: () => undefined
              }}
              defaultOpen
            />
          }
        />
      </div>
    </SidebarFrame>
  )
})

export const removeProjectConfirm = defineFixture({
  render: () => (
    <SidebarFrame>
      <RemoveProjectDialog open onOpenChange={() => undefined} name="ledger-api" onConfirm={() => undefined} />
    </SidebarFrame>
  )
})

const worktree: DeleteWorktreeView = {
  name: 'bytebite-3f9a2c1d-5be0c7a91d2e4f60',
  branch: 'bytebite/3f9a2c1d',
  sharedWith: [],
  changed: 0,
  untracked: 0,
  locked: false,
  missing: false
}

const dirty: DeleteWorktreeView = { ...worktree, changed: 3, untracked: 2 }

function WorktreeDelete({
  view,
  layout,
  remove = false
}: {
  view: DeleteWorktreeView | 'loading'
  layout?: WorktreeRemovalLayout
  remove?: boolean
}) {
  return (
    <SidebarFrame>
      <DeleteSessionDialog
        open
        onOpenChange={() => undefined}
        title={sessions.backpressure.title}
        onConfirm={() => undefined}
        worktree={view}
        layout={layout}
        defaultRemove={remove}
      />
    </SidebarFrame>
  )
}

/** Pending (GEN-74), recommended (A): the Session's worktree with removal off by default. */
export const deleteWorktreeA = defineFixture({ render: () => <WorktreeDelete view={dirty} /> })

/** Pending (GEN-74), A with removal chosen: the warning counts what will be lost. */
export const deleteWorktreeARemove = defineFixture({ render: () => <WorktreeDelete view={dirty} remove /> })

/** Pending (GEN-74), A for a clean worktree with removal chosen: nothing to warn about. */
export const deleteWorktreeAClean = defineFixture({ render: () => <WorktreeDelete view={worktree} remove /> })

/** Pending (GEN-74): another Session uses the worktree, so no removal is offered. */
export const deleteWorktreeShared = defineFixture({
  render: () => <WorktreeDelete view={{ ...worktree, sharedWith: ['Add idempotency keys to payments'] }} />
})

/** Pending (GEN-74): the worktree's folder is already gone. */
export const deleteWorktreeMissing = defineFixture({
  render: () => <WorktreeDelete view={{ ...worktree, missing: true }} remove />
})

/** Pending (GEN-74): a locked worktree whose changes could not be counted. */
export const deleteWorktreeLocked = defineFixture({
  render: () => <WorktreeDelete view={{ ...worktree, locked: true, unreadable: 'git status timed out.' }} remove />
})

/** Pending (GEN-74): the dialog while the app reads the worktree. */
export const deleteWorktreeLoading = defineFixture({ render: () => <WorktreeDelete view="loading" /> })

/** Pending (GEN-74), for comparison (B): a Keep/Remove choice in place of the checkbox. */
export const deleteWorktreeB = defineFixture({
  render: () => <WorktreeDelete view={dirty} layout="choice" remove />
})

/** Pending (GEN-74), for comparison (C): two confirm buttons, one per outcome. */
export const deleteWorktreeC = defineFixture({ render: () => <WorktreeDelete view={dirty} layout="buttons" /> })
