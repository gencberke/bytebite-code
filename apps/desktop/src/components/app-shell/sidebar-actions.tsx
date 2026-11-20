import { Search, SquarePen } from 'lucide-react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'

type SidebarActionsProps = {
  /** Absent while session search is not available. */
  onOpenSearch?: () => void
  /** The New session draft is showing in the current tab. */
  newSessionCurrent?: boolean
  onNewSession: () => void
}

/**
 * Search and New session on the window bar, after the sidebar toggle (after Capy's sidebar
 * header). With the sidebar hidden they stay beside the traffic lights.
 */
export function SidebarActions({ onOpenSearch, newSessionCurrent, onNewSession }: SidebarActionsProps) {
  return (
    <nav aria-label="Sidebar" className="flex items-center gap-0.5 text-sidebar-secondary-foreground">
      {onOpenSearch ? (
        <IconButton label="Search sessions" hint={<ShortcutHint id="search-sessions" />} onClick={onOpenSearch}>
          <Search />
        </IconButton>
      ) : null}
      <IconButton
        label="New session"
        hint={<ShortcutHint id="new-session" />}
        data-current={newSessionCurrent ? 'true' : undefined}
        aria-current={newSessionCurrent ? 'page' : undefined}
        onClick={onNewSession}
      >
        <SquarePen />
      </IconButton>
    </nav>
  )
}
