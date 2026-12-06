import type { ReactNode } from 'react'

/** The right end of the window bar on the chrome, with room below for the Session popover. */
export function WindowBarEnd({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-110 w-120 flex-col bg-sidebar">
      <div className="flex h-bar items-center justify-end gap-0.5 pr-2">{children}</div>
    </div>
  )
}
