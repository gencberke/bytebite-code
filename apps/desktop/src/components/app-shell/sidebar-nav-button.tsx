import type { LucideIcon } from 'lucide-react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { cn } from '@/lib/class-names'
import type { ShortcutId } from '@/lib/shortcuts'

type SidebarNavButtonProps = {
  icon: LucideIcon
  label: string
  /** The center pane shows this entry, e.g. the empty session view for New session. */
  current?: boolean
  /** Shown at the end of the row while it is hovered or focused. */
  shortcut?: ShortcutId
  onSelect: () => void
}

/**
 * A fixed entry at the top of the sidebar, under search: New session today, other
 * destinations later. Same row shape as the session list, one line.
 */
export function SidebarNavButton({ icon: Icon, label, current, shortcut, onSelect }: SidebarNavButtonProps) {
  return (
    <button
      type="button"
      onClick={onSelect}
      aria-current={current ? 'page' : undefined}
      data-current={current ? 'true' : undefined}
      className={cn(
        'group/nav flex h-8 w-full items-center gap-2 rounded-lg border border-transparent px-2 text-row text-sidebar-foreground outline-none',
        'can-hover:hover:bg-sidebar-row-hover',
        'data-[current=true]:border-sidebar-row-current-border data-[current=true]:bg-sidebar-row-current data-[current=true]:shadow-xs',
        'focus-visible:ring-2 focus-visible:ring-sidebar-ring focus-visible:ring-inset'
      )}
    >
      <Icon className="size-4 text-sidebar-secondary-foreground" />
      <span className="flex-1 truncate text-left">{label}</span>
      {shortcut ? (
        <ShortcutHint id={shortcut} className="text-2xs text-sidebar-secondary-foreground can-hover:opacity-0 can-hover:group-hover/nav:opacity-60 group-focus-visible/nav:opacity-60" />
      ) : null}
    </button>
  )
}
