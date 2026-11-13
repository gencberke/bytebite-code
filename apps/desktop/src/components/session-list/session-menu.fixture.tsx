import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { DeleteSessionDialog } from './delete-session-dialog'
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
