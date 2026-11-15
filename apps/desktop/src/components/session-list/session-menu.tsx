import {
  Archive,
  Ellipsis,
  FolderPlus,
  GitFork,
  Mail,
  MailOpen,
  Pencil,
  Pin,
  PinOff,
  Trash2,
  type LucideIcon
} from 'lucide-react'
import type { ReactNode } from 'react'
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger
} from '@/components/ui/context-menu'
import { IconButton } from '@/components/ui/icon-button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'

export type SessionMenuView = {
  pinned: boolean
  unread: boolean
}

export type SessionMenuActions = {
  onRename: () => void
  onTogglePin: () => void
  onToggleUnread: () => void
  /** Absent when the provider instance cannot fork. */
  onFork?: () => void
  onArchive?: () => void
  onPromote?: () => void
  onMove?: () => void
  onDelete: () => void
}

type Entry = { label: string; icon: LucideIcon; onSelect: () => void; destructive?: boolean; groupStart?: boolean }

/** One list for both menus, so the sidebar's context menu and the titlebar's "More" never drift apart. */
function entries(view: SessionMenuView, actions: SessionMenuActions): Entry[] {
  return [
    { label: 'Rename', icon: Pencil, onSelect: actions.onRename },
    { label: view.pinned ? 'Unpin' : 'Pin', icon: view.pinned ? PinOff : Pin, onSelect: actions.onTogglePin },
    {
      label: view.unread ? 'Mark as read' : 'Mark as unread',
      icon: view.unread ? MailOpen : Mail,
      onSelect: actions.onToggleUnread
    },
    ...(actions.onFork ? [{ label: 'Fork', icon: GitFork, onSelect: actions.onFork }] : []),
    ...(actions.onPromote
      ? [{ label: 'Make this folder a project', icon: FolderPlus, onSelect: actions.onPromote }]
      : []),
    ...(actions.onMove ? [{ label: 'Move to project…', icon: FolderPlus, onSelect: actions.onMove }] : []),
    ...(actions.onArchive ? [{ label: 'Archive', icon: Archive, onSelect: actions.onArchive, groupStart: true }] : []),
    { label: 'Delete…', icon: Trash2, onSelect: actions.onDelete, destructive: true }
  ]
}

/** The session's actions as the titlebar's "More" menu items. */
export function SessionDropdownMenuItems({ view, actions }: { view: SessionMenuView; actions: SessionMenuActions }) {
  return entries(view, actions).map((entry) => (
    <MenuEntry key={entry.label} entry={entry} separator={<DropdownMenuSeparator />}>
      <DropdownMenuItem variant={entry.destructive ? 'destructive' : 'default'} onSelect={entry.onSelect}>
        <entry.icon />
        {entry.label}
      </DropdownMenuItem>
    </MenuEntry>
  ))
}

/** The row's own "…" button, revealed on hover or focus: the same actions as right-click. */
export function SessionMenuButton({
  title,
  view,
  actions,
  defaultOpen
}: {
  title: string
  view: SessionMenuView
  actions: SessionMenuActions
  /** Fixtures only. */
  defaultOpen?: boolean
}) {
  return (
    <DropdownMenu modal={false} defaultOpen={defaultOpen}>
      <DropdownMenuTrigger asChild>
        <IconButton
          size="xs"
          label={`Session actions: ${title}`}
          tooltip="Session actions"
          className="text-sidebar-secondary-foreground"
        >
          <Ellipsis />
        </IconButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-52">
        <SessionDropdownMenuItems view={view} actions={actions} />
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

type SessionContextMenuProps = {
  title: string
  view: SessionMenuView
  actions: SessionMenuActions
  /** The session row or card. */
  children: ReactNode
}

/** Right-click on a session row or card. The same actions as the titlebar's "More" menu. */
export function SessionContextMenu({ title, view, actions, children }: SessionContextMenuProps) {
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        {/* `contents` keeps the row a direct child of its list for spacing. */}
        <div className="contents">{children}</div>
      </ContextMenuTrigger>
      <ContextMenuContent className="min-w-52">
        <p className="menu-label truncate">{title}</p>
        <ContextMenuSeparator />
        {entries(view, actions).map((entry) => (
          <MenuEntry key={entry.label} entry={entry} separator={<ContextMenuSeparator />}>
            <ContextMenuItem variant={entry.destructive ? 'destructive' : 'default'} onSelect={entry.onSelect}>
              <entry.icon />
              {entry.label}
            </ContextMenuItem>
          </MenuEntry>
        ))}
      </ContextMenuContent>
    </ContextMenu>
  )
}

function MenuEntry({ entry, separator, children }: { entry: Entry; separator: ReactNode; children: ReactNode }) {
  return (
    <>
      {entry.groupStart ? separator : null}
      {children}
    </>
  )
}
