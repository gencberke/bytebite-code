import type { ReactNode } from 'react'

type SidebarContentProps = {
  /** Fixed entries at the top (`SidebarNavButton`): New session, later other destinations. */
  nav: ReactNode
  /** The session list: sections and project groups. It scrolls; the entries stay. */
  children: ReactNode
}

/**
 * The sidebar under the window bar: the fixed entries, then the scrolling session list. Search
 * and the view toggle sit on the window bar above it (AppShell's `sidebarActions`); the status
 * bar is the sidebar's foot.
 */
export function SidebarContent({ nav, children }: SidebarContentProps) {
  return (
    <>
      <nav aria-label="Sidebar" className="flex shrink-0 flex-col gap-0.5 px-2 pt-1 pb-3">
        {nav}
      </nav>
      <div className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-2 pt-0 pb-3">{children}</div>
    </>
  )
}
