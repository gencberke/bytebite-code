import { useLayoutEffect, useRef, type ReactNode } from 'react'
import type { ListMemory } from '@/lib/list-memory'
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
  /** Where the list was scrolled before it mounted again for another computer. */
  memory?: ListMemory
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
  footer,
  memory
}: SidebarContentProps) {
  const list = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    if (list.current && memory) list.current.scrollTop = memory.scroll
  }, [memory])
  const Title = nav ? 'h2' : 'h1'
  return (
    <>
      <div data-slot="sidebar-title" className="flex h-bar shrink-0 items-center gap-0.5 pr-2 pl-4">
        <Title className="min-w-0 flex-1 truncate text-title">{title}</Title>
        {actions}
      </div>
      {nav && (
        <nav aria-label="Sidebar" className="flex shrink-0 flex-col gap-0.5 px-2 pt-1 pb-3">
          {nav}
        </nav>
      )}
      {filter}
      <div
        ref={list}
        onScroll={
          memory &&
          ((event) => {
            memory.scroll = event.currentTarget.scrollTop
          })
        }
        className={cn(
          'flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-2 pt-0 pb-3',
          isWindowsPlatform && 'not-forced-colors:scrollbar-none'
        )}
      >
        {children}
        {/* A phone has its tabs at the foot, so what follows the list scrolls with it. */}
        {!nav && footer && <div className="mt-auto pt-4">{footer}</div>}
      </div>
      {nav && footer}
    </>
  )
}
