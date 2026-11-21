import { Search } from 'lucide-react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'

/** Search at the right of the sidebar's window bar. It opens session search as a palette. */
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
