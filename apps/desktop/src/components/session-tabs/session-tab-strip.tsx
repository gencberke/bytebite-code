import { MessageSquare, Plus, SquarePen, X } from 'lucide-react'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import type { SessionState } from '@/components/session-list/session-list-view'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'

export type SessionTabView = {
  id: string
  title: string
  /** The New session draft rather than a Session. */
  draft?: boolean
  state?: SessionState
}

type SessionTabStripProps = {
  tabs: SessionTabView[]
  currentId?: string
  onSelect: (id: string) => void
  onClose: (id: string) => void
  /** Opens the draft in a new tab. */
  onNewTab: () => void
}

/**
 * The open Sessions along the window bar, after Capy's window tabs: one strip, on the chrome
 * above the panel. A tab names its Session and shows the state the sidebar row shows; its close
 * button appears on hover, on focus and on the current tab. The last tab, when it is the draft,
 * has nothing to close.
 */
export function SessionTabStrip({ tabs, currentId, onSelect, onClose, onNewTab }: SessionTabStripProps) {
  const lone = tabs.length === 1 && tabs[0]?.draft
  return (
    <nav
      aria-label="Open sessions"
      data-tauri-drag-region
      className="flex min-w-0 flex-1 items-center gap-1 self-stretch overflow-x-auto"
    >
      {tabs.map((tab) => {
        const current = tab.id === currentId
        const Icon = tab.draft ? SquarePen : MessageSquare
        // A state that asks for attention or shows work takes the icon's place, so it reads first.
        return (
          <div
            key={tab.id}
            data-slot="session-tab"
            data-current={current ? 'true' : undefined}
            className="group/tab relative flex h-control-sm max-w-56 min-w-24 flex-1 items-center rounded-md text-sidebar-secondary-foreground transition-control can-hover:hover:bg-sidebar-row-hover data-[current=true]:bg-sidebar-row-current data-[current=true]:text-sidebar-foreground"
          >
            <RowButton
              variant="quiet"
              aria-current={current ? 'page' : undefined}
              title={tab.title}
              onClick={() => onSelect(tab.id)}
              className={cn('h-full gap-2 pl-2.5 text-row', lone ? 'pr-2.5' : 'pr-7')}
            >
              {tab.state ? <SessionStateIcon state={tab.state} /> : <Icon className="size-4 shrink-0" />}
              <span className="min-w-0 flex-1 truncate">{tab.title}</span>
            </RowButton>
            {lone ? null : (
              <IconButton
                size="2xs"
                label={`Close ${tab.title}`}
                tooltip="Close tab"
                onClick={() => onClose(tab.id)}
                className="absolute right-1 can-hover:opacity-0 can-hover:group-hover/tab:opacity-100 can-hover:group-focus-within/tab:opacity-100 can-hover:group-data-[current=true]/tab:opacity-100"
              >
                <X />
              </IconButton>
            )}
          </div>
        )
      })}
      <IconButton label="New session tab" onClick={onNewTab} className="text-sidebar-secondary-foreground">
        <Plus />
      </IconButton>
      <div data-tauri-drag-region className="min-w-4 flex-1 self-stretch" />
    </nav>
  )
}
