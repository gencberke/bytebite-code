import type { IconComponent } from '@/components/ui/icons'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { RowButton } from '@/components/ui/row-button'
import type { ShortcutId } from '@/lib/shortcuts'

type SidebarNavButtonProps = {
  icon: IconComponent
  label: string
  /** The center pane shows this entry, e.g. the empty session view for New session. */
  current?: boolean
  /** Shown at the end of the row while it is hovered or focused. */
  shortcut?: ShortcutId
  onSelect: () => void
}

/**
 * A fixed entry at the top of the sidebar, under the app's name: New session today, other
 * destinations later. Same row shape as the session list, one line.
 */
export function SidebarNavButton({ icon: Icon, label, current, shortcut, onSelect }: SidebarNavButtonProps) {
  return (
    <RowButton
      variant="sidebar"
      current={current}
      aria-current={current ? 'page' : undefined}
      onClick={onSelect}
      className="group/nav h-control-md px-2 text-row"
    >
      <Icon className="size-4 shrink-0 text-sidebar-secondary-foreground" />
      <span className="flex-1 truncate">{label}</span>
      {shortcut ? (
        <ShortcutHint
          id={shortcut}
          className="text-xs text-sidebar-secondary-foreground transition-opacity can-hover:opacity-0 can-hover:group-hover/nav:opacity-100 group-focus-visible/nav:opacity-100"
        />
      ) : null}
    </RowButton>
  )
}
