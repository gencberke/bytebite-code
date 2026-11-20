import type { ReactNode } from 'react'
import { SidebarSearchButton } from './sidebar-search-button'

type SidebarContentProps = {
  /** Absent while session search is not available: the entries start at the top. */
  onOpenSearch?: () => void
  /** Fixed entries under search (`SidebarNavButton`): New session, later other destinations. */
  nav: ReactNode
  /** The session list: sections and project groups. It scrolls; search and the entries stay. */
  children: ReactNode
}

/**
 * The sidebar under the window bar: search, the fixed entries, then the scrolling session list.
 * The status bar is the sidebar's foot.
 */
export function SidebarContent({ onOpenSearch, nav, children }: SidebarContentProps) {
  return (
    <>
      <nav aria-label="Sidebar" className="flex shrink-0 flex-col gap-0.5 px-1.5 pt-1 pb-3">
        {onOpenSearch ? (
          <div className="pb-1">
            <SidebarSearchButton onOpen={onOpenSearch} />
          </div>
        ) : null}
        {nav}
      </nav>
      <div className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto p-1.5 pt-0 pb-3">{children}</div>
    </>
  )
}
