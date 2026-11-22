import { Search } from 'lucide-react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'

/** Search beside the app's name at the top of the sidebar. It opens session search as a palette. */
export function SidebarSearchButton({ onOpen }: { onOpen: () => void }) {
  return (
    <IconButton
      label="Search sessions"
      hint={<ShortcutHint id="search-sessions" />}
      onClick={onOpen}
      className="text-sidebar-secondary-foreground"
    >
      <Search />
    </IconButton>
  )
}
