import type { ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import { isWindowsPlatform } from '@/lib/desktop-platform'

type SidebarContentProps = {
  title?: string
  /** Icons at the right of the app's name: the view toggle and search. */
  actions?: ReactNode
  /** Fixed entries at the top (`SidebarNavButton`): New session, later other destinations. */
  nav?: ReactNode
  /** Narrows the list, on a phone: which computers it shows. */
  filter?: ReactNode
  /** The session list: sections and project groups. It scrolls; the entries stay. */
  children: ReactNode
  footer?: ReactNode
}

/**
 * The sidebar under the window bar, after Codex: the app's name with the view toggle and search
 * at its right, the fixed entries, then the scrolling session list. The status bar is the
 * sidebar's foot.
 */
export function SidebarContent({
  title = 'ByteBite Code',
  actions,
  nav,
  filter,
  children,
  footer
}: SidebarContentProps) {
  return (
    <>
      <div className="flex h-bar shrink-0 items-center gap-0.5 pr-2 pl-4">
        <h2 className="min-w-0 flex-1 truncate text-title">{title}</h2>
        {actions}
      </div>
      {nav && (
        <nav aria-label="Sidebar" className="flex shrink-0 flex-col gap-0.5 px-2 pt-1 pb-3">
          {nav}
        </nav>
      )}
      {filter}
      <div
        className={cn(
          'flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-2 pt-0 pb-3',
          isWindowsPlatform && 'not-forced-colors:scrollbar-none'
        )}
      >
        {children}
      </div>
      {footer}
    </>
  )
}
