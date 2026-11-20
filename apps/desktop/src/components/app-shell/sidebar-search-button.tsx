import { Search } from 'lucide-react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { RowButton } from '@/components/ui/row-button'

/** The search pill at the top of the sidebar. It opens session search as a palette. */
export function SidebarSearchButton({ onOpen }: { onOpen: () => void }) {
  return (
    <RowButton
      variant="sidebar"
      onClick={onOpen}
      // It reads as a field: a quiet fill and an edge at rest, one step stronger on hover.
      className="h-control-md border-sidebar-border bg-sidebar-row-hover px-2 text-row text-sidebar-secondary-foreground can-hover:hover:bg-sidebar-row-current"
    >
      <Search className="size-4 shrink-0" />
      <span className="flex-1 truncate">Search sessions</span>
      <ShortcutHint id="search-sessions" className="text-2xs text-muted-foreground" />
    </RowButton>
  )
}
