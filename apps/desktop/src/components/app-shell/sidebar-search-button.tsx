import { Search } from 'lucide-react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'

/** The search pill at the top of the sidebar. It opens session search as a palette. */
export function SidebarSearchButton({ onOpen }: { onOpen: () => void }) {
  return (
    <button
      type="button"
      onClick={onOpen}
      className="flex h-8 w-full items-center gap-2 rounded-md border border-sidebar-border bg-sidebar-row-hover px-2 text-row text-sidebar-secondary-foreground outline-none hover:bg-sidebar-row-current focus-visible:ring-[3px] focus-visible:ring-ring/50"
    >
      <Search className="size-4" />
      <span className="flex-1 text-left">Search sessions</span>
      <ShortcutHint id="search-sessions" className="text-2xs" />
    </button>
  )
}
