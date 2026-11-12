import type { ReactNode } from 'react'

/** Renders fixture content on the sidebar surface at the sidebar's default width. */
export function SidebarFrame({ children }: { children: ReactNode }) {
  return <div className="flex w-70 flex-col gap-0.5 bg-sidebar p-1.5 text-sidebar-foreground">{children}</div>
}
