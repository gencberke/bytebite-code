import { useEffect, useRef, type ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { ChatsIcon, ChevronLeftMdIcon, DesktopIcon, SettingsIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'

export type MobileTab = 'sessions' | 'devices' | 'settings'
const tabs = [
  { id: 'sessions', label: 'Sessions', Icon: ChatsIcon },
  { id: 'devices', label: 'Devices', Icon: DesktopIcon },
  { id: 'settings', label: 'Settings', Icon: SettingsIcon }
] as const

/** Each place mounts its own tabs. The one just chosen keeps the focus. */
let moved = false

/** The phone's three places, at the bottom where the thumb rests. An open Session covers them. */
export function MobileTabs({ current, onSelect }: { current: MobileTab; onSelect(tab: MobileTab): void }) {
  const nav = useRef<HTMLElement>(null)
  useEffect(() => {
    // The tabs of a hidden place follow the choice too. Only the visible ones take the focus.
    if (!moved || !nav.current?.offsetParent) return
    moved = false
    nav.current.querySelector<HTMLElement>('[aria-current]')?.focus({ preventScroll: true })
  }, [current])
  return (
    <nav ref={nav} aria-label="Main" data-slot="mobile-tabs" className="flex shrink-0 border-t bg-sidebar px-2">
      {tabs.map(({ id, label, Icon }) => (
        <RowButton
          key={id}
          variant="quiet"
          aria-current={id === current ? 'page' : undefined}
          onClick={() => {
            moved = id !== current
            onSelect(id)
          }}
          className={cn(
            'flex-1 flex-col justify-center gap-1 py-2 text-xs',
            id === current ? 'text-sidebar-foreground' : 'text-sidebar-secondary-foreground'
          )}
        >
          <Icon className="size-5" />
          {label}
        </RowButton>
      ))}
    </nav>
  )
}

/** A full phone page beside the Session list: its title, what it holds, and the tabs or a way back. */
export function MobilePage({
  title,
  titleHidden,
  actions,
  tabs,
  onBack,
  children
}: {
  title: string
  /** The page shows its own heading. */
  titleHidden?: boolean
  actions?: ReactNode
  tabs?: ReactNode
  onBack?: () => void
  children: ReactNode
}) {
  return (
    <div
      data-slot="mobile-page"
      data-color-area="sidebar"
      className="flex h-full flex-col bg-sidebar text-sidebar-foreground"
    >
      <header className="flex h-bar shrink-0 items-center gap-2 px-2">
        {onBack && (
          <IconButton label="Back" onClick={onBack}>
            <ChevronLeftMdIcon />
          </IconButton>
        )}
        <h1 className={cn('min-w-0 flex-1 truncate px-2 text-title', titleHidden && 'sr-only')}>{title}</h1>
        {actions}
      </header>
      <main className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto overscroll-contain px-2 py-3 text-foreground">
        {children}
      </main>
      {tabs}
    </div>
  )
}
