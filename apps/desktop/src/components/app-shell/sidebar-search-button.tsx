import { SearchIcon } from '@/components/ui/icons'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'

/**
 * Search beside the app's name at the top of the sidebar. It opens session search as a palette.
 * Without `onOpen` (search is not connected yet) it holds its place and says so, like the view
 * toggle.
 */
export function SidebarSearchButton({ onOpen }: { onOpen?: () => void }) {
  if (!onOpen)
    return (
      <IconButton
        label="Search sessions"
        tooltip="Search is not available yet"
        aria-disabled
        className="text-sidebar-secondary-foreground opacity-50 hover:bg-transparent active:scale-100"
      >
        <SearchIcon />
      </IconButton>
    )
  return (
    <IconButton
      label="Search sessions"
      hint={<ShortcutHint id="search-sessions" />}
      onClick={onOpen}
      className="text-sidebar-secondary-foreground"
    >
      <SearchIcon />
    </IconButton>
  )
}
