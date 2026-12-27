import {
  ArchiveIcon,
  BranchAltIcon,
  CopyIcon,
  DotsHorizontalIcon,
  FolderPlusIcon,
  type IconComponent,
  MailIcon,
  PencilIcon,
  PinIcon,
  TrashIcon,
  UnpinIcon
} from '@/components/ui/icons'
import { type ReactNode, useRef, useState } from 'react'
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

export type SessionIdActions = {
  onCopySessionId: () => void
  onCopyThreadId?: () => void
}

export type SessionMenuActions =
  | { ids: SessionIdActions; onArchive?: never }
  | {
      ids?: SessionIdActions
      onRename: () => void
      onTogglePin: () => void
      onToggleUnread: () => void
      /** Absent when the provider instance cannot fork. */
      onFork?: () => void
      onArchive?: () => void
      onPromote?: () => void
      onMove?: () => void
      onDelete?: () => void
    }

export type SessionMenuEntry = {
  label: string
  icon: IconComponent
  onSelect: () => void
  destructive?: boolean
  groupStart?: boolean
}

function idEntries(ids: SessionIdActions): SessionMenuEntry[] {
  return [
    { label: 'Copy session ID', icon: CopyIcon, onSelect: ids.onCopySessionId },
    ...(ids.onCopyThreadId ? [{ label: 'Copy thread ID', icon: CopyIcon, onSelect: ids.onCopyThreadId }] : [])
  ]
}

/** One list for every menu and the ⌘K palette, so the row's menus and the tab's "···" never drift apart. */
export function sessionMenuEntries(view: SessionMenuView, actions: SessionMenuActions): SessionMenuEntry[] {
  if (!('onRename' in actions)) return idEntries(actions.ids)
  return [
    { label: 'Rename', icon: PencilIcon, onSelect: actions.onRename },
    { label: view.pinned ? 'Unpin' : 'Pin', icon: view.pinned ? UnpinIcon : PinIcon, onSelect: actions.onTogglePin },
    {
      label: view.unread ? 'Mark as read' : 'Mark as unread',
      icon: MailIcon,
      onSelect: actions.onToggleUnread
    },
    ...(actions.onFork ? [{ label: 'Fork', icon: BranchAltIcon, onSelect: actions.onFork }] : []),
    ...(actions.onPromote
      ? [{ label: 'Make this folder a project', icon: FolderPlusIcon, onSelect: actions.onPromote }]
      : []),
    ...(actions.onMove ? [{ label: 'Move to project…', icon: FolderPlusIcon, onSelect: actions.onMove }] : []),
    ...(actions.ids ? idEntries(actions.ids).map((entry, index) => ({ ...entry, groupStart: index === 0 })) : []),
    ...(actions.onArchive
      ? [{ label: 'Archive', icon: ArchiveIcon, onSelect: actions.onArchive, groupStart: true }]
      : []),
    ...(actions.onDelete ? [{ label: 'Delete…', icon: TrashIcon, onSelect: actions.onDelete, destructive: true }] : [])
  ]
}

/** The session's actions as dropdown menu items: the row's and the tab's "···". */
export function SessionDropdownMenuItems({ view, actions }: { view: SessionMenuView; actions: SessionMenuActions }) {
  return sessionMenuEntries(view, actions).map((entry) => (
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
  // A mounted Radix menu watches every keypress in the document, even when
  // closed. Keep just its accessible button until the user asks for actions.
  const [active, setActive] = useState(!!defaultOpen)
  const keyboard = useRef(false)
  const trigger = useRef<HTMLButtonElement>(null)
  const button = {
    label: `Session actions: ${title}`,
    tooltip: 'Session actions',
    size: 'xs' as const,
    className: 'text-sidebar-secondary-foreground',
    children: <DotsHorizontalIcon />
  }
  if (!active)
    return (
      <IconButton
        {...button}
        aria-haspopup="menu"
        aria-expanded={false}
        onPointerDown={(event) => {
          if (event.button !== 0 || event.ctrlKey) return
          event.preventDefault()
          setActive(true)
        }}
        onKeyDown={(event) => {
          if (!['Enter', ' ', 'ArrowDown'].includes(event.key)) return
          event.preventDefault()
          keyboard.current = true
          setActive(true)
        }}
      />
    )

  return (
    <DropdownMenu modal={false} defaultOpen>
      <DropdownMenuTrigger asChild>
        <IconButton
          {...button}
          ref={trigger}
          onBlur={(event) => {
            if (event.currentTarget.getAttribute('aria-expanded') === 'false') setActive(false)
          }}
        />
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        className="min-w-52"
        onFocus={(event) => {
          // The first key preceded the menu's own keyboard tracking.
          if (keyboard.current && event.target === event.currentTarget) {
            keyboard.current = false
            event.currentTarget.querySelector<HTMLElement>('[role="menuitem"]')?.focus({ preventScroll: true })
          }
        }}
        onCloseAutoFocus={() => {
          // Let the primitive restore focus first. Keep its trigger until blur
          // if focus returned, otherwise release it with the closing portal.
          queueMicrotask(() => {
            const button = trigger.current
            if (button && button.getAttribute('aria-expanded') === 'false' && document.activeElement !== button)
              setActive(false)
          })
        }}
      >
        <SessionDropdownMenuItems view={view} actions={actions} />
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

type SessionContextMenuProps = { title: string } & (
  { view: SessionMenuView; actions: SessionMenuActions } | { view?: never; actions: SessionIdActions }
)

/** A contiguous group needs only one context menu. Resolve the target by ID, even if it reorders. */
export function SessionGroupMenu({
  children,
  resolve
}: {
  children: ReactNode
  resolve: (id: string) => SessionContextMenuProps | undefined
}) {
  const target = useRef<string | undefined>(undefined)
  const [selection, setSelection] = useState<{ id: string; open: boolean }>()
  const menu = selection && resolve(selection.id)
  // A removed Session cannot reopen its old menu if it later returns to this group.
  if (selection && !menu) setSelection(undefined)
  const remember = (element: EventTarget) => {
    target.current =
      element instanceof Element
        ? element.closest<HTMLElement>('[data-session-row-id]')?.dataset.sessionRowId
        : undefined
  }
  return (
    <ContextMenu
      open={!!selection?.open && !!menu}
      onOpenChange={(open) => {
        // Keep the target through the closing animation. A new press may already be on another row.
        if (open && target.current) setSelection({ id: target.current, open: true })
        else if (selection) setSelection({ ...selection, open: false })
      }}
    >
      <ContextMenuTrigger
        asChild
        onContextMenu={(event) => remember(event.target)}
        onPointerDown={(event) => {
          // Radix opens on long press for touch and pen, without a contextmenu event.
          if (event.pointerType !== 'mouse') remember(event.target)
        }}
      >
        <div className="contents">{children}</div>
      </ContextMenuTrigger>
      {menu && (
        <ContextMenuContent
          className="min-w-52"
          onCloseAutoFocus={() => setSelection((current) => (current?.open ? current : undefined))}
        >
          <SessionContextMenuItems {...menu} />
        </ContextMenuContent>
      )}
    </ContextMenu>
  )
}

/** Right-click on a session row or card. The same actions as its "···" menu. */
export function SessionContextMenu({ children, ...menu }: SessionContextMenuProps & { children: ReactNode }) {
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        {/* `contents` keeps the row a direct child of its list for spacing. */}
        <div className="contents">{children}</div>
      </ContextMenuTrigger>
      <ContextMenuContent className="min-w-52">
        <SessionContextMenuItems {...menu} />
      </ContextMenuContent>
    </ContextMenu>
  )
}

/** Leave the entries behind the portal so closed rows never build their menu trees. */
function SessionContextMenuItems({ title, view, actions }: SessionContextMenuProps) {
  const items = view ? sessionMenuEntries(view, actions) : idEntries(actions)
  return (
    <>
      <p className="menu-label truncate">{title}</p>
      <ContextMenuSeparator />
      {items.map((entry) => (
        <MenuEntry key={entry.label} entry={entry} separator={<ContextMenuSeparator />}>
          <ContextMenuItem variant={entry.destructive ? 'destructive' : 'default'} onSelect={entry.onSelect}>
            <entry.icon />
            {entry.label}
          </ContextMenuItem>
        </MenuEntry>
      ))}
    </>
  )
}

function MenuEntry({
  entry,
  separator,
  children
}: {
  entry: SessionMenuEntry
  separator: ReactNode
  children: ReactNode
}) {
  return (
    <>
      {entry.groupStart ? separator : null}
      {children}
    </>
  )
}
