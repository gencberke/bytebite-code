import type { ReactNode } from 'react'

/**
 * The sidebar's scrolling list: sections and project groups. Search and New session sit on the
 * window bar (`SidebarActions`); the status bar is the sidebar's foot.
 */
export function SidebarContent({ children }: { children: ReactNode }) {
  return <div className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-1.5 pt-2 pb-3">{children}</div>
}
