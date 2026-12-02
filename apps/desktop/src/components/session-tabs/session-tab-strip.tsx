import { ChatIcon, ComposeEditSquareIcon, DotsHorizontalIcon, PlusIcon, XIcon } from '@/components/ui/icons'
import { ProviderMark } from '@/components/session-list/provider-mark'
import type { ProviderView } from '@/components/session-list/session-list-view'
import {
  SessionDropdownMenuItems,
  type SessionMenuActions,
  type SessionMenuView
} from '@/components/session-list/session-menu'
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'

export type SessionTabView = {
  id: string
  title: string
  /** The New session draft rather than a Session. */
  draft?: boolean
  /** The Session's provider, whose mark leads the tab. */
  provider?: ProviderView
}

type SessionTabStripProps = {
  tabs: SessionTabView[]
  currentId?: string
  onSelect: (id: string) => void
  onClose: (id: string) => void
  /** Opens the draft in a new tab. */
  onNewTab: () => void
  /** A Session tab's actions, the sidebar row's menu; the draft has none. */
  menu?: (id: string) => { view: SessionMenuView; actions: SessionMenuActions } | undefined
  /** Fixtures only: the tab whose menu renders open. */
  openMenuId?: string
  /**
   * Design (pending, GEN-289, tab brainstorm): `fill`, today's strip, runs to the end of the room
   * it has and leaves the rest of it to drag the window; `hug` is as wide as its tabs and +, for a
   * strip set in the middle of the bar or in a capsule.
   */
  fit?: 'fill' | 'hug'
  /** Design (pending, GEN-289): pill-shaped tabs and +, concentric inside a floating capsule. */
  pill?: boolean
  /**
   * Design (pending, GEN-289): when the tabs outgrow the room. `scroll`, today's: every tab
   * shrinks to a short title, then the strip scrolls. `shrink`: the current tab keeps its title
   * and the others shrink to their mark before anything scrolls, so + stays in view.
   */
  crowd?: 'scroll' | 'shrink'
}

/**
 * The open Sessions along the window bar, after Capy's window tabs: one strip, on the chrome
 * above the panel. A tab names its Session after its provider's mark; state stays in the sidebar.
 * Its close button appears on hover, on focus and on the current tab; a Session's "···" beside it
 * appears on hover and focus only (owner, 2026-11-20). The last tab, when it is the draft, has
 * nothing to close.
 */
export function SessionTabStrip({
  tabs,
  currentId,
  onSelect,
  onClose,
  onNewTab,
  menu,
  openMenuId,
  fit = 'fill',
  pill = false,
  crowd = 'scroll'
}: SessionTabStripProps) {
  const lone = tabs.length === 1 && tabs[0]?.draft
  return (
    <nav
      aria-label="Open sessions"
      data-tauri-drag-region
      data-slot="session-tab-strip"
      className={cn(
        'flex min-w-0 items-center gap-1 self-stretch overflow-x-auto',
        fit === 'hug' ? 'shrink' : 'flex-1'
      )}
    >
      {tabs.map((tab) => {
        const current = tab.id === currentId
        const Icon = tab.draft ? ComposeEditSquareIcon : ChatIcon
        const actions = tab.draft ? undefined : menu?.(tab.id)
        return (
          <div
            key={tab.id}
            data-slot="session-tab"
            data-tab-id={tab.id}
            data-current={current ? 'true' : undefined}
            className={cn(
              'group/tab relative flex h-control-sm max-w-56 grow basis-56 items-center text-sidebar-secondary-foreground transition-control',
              pill ? 'rounded-full' : 'rounded-md',
              crowd === 'scroll' ? 'min-w-24' : current ? 'min-w-40' : 'min-w-9',
              // The current tab keeps its fill under the pointer; another tab keeps its wash while its menu is open.
              current
                ? 'bg-sidebar-row-current text-sidebar-foreground'
                : 'can-hover:hover:bg-sidebar-row-hover has-data-[state=open]:bg-sidebar-row-hover'
            )}
          >
            <RowButton
              variant="quiet"
              aria-current={current ? 'page' : undefined}
              title={tab.title}
              onClick={() => onSelect(tab.id)}
              className={cn(
                'h-full gap-2 pr-2 pl-2 text-row',
                pill && 'rounded-full pl-3',
                // Room for the buttons only where they show: always without a pointer, otherwise
                // the close button's on the current tab and both on a hovered, focused or open one.
                !lone &&
                  !actions &&
                  'pr-8 can-hover:pr-2 can-hover:group-hover/tab:pr-8 can-hover:group-focus-within/tab:pr-8 can-hover:group-data-[current=true]/tab:pr-8',
                actions &&
                  current &&
                  'pr-12 can-hover:pr-8 can-hover:group-hover/tab:pr-12 can-hover:group-focus-within/tab:pr-12 can-hover:group-has-data-[state=open]/tab:pr-12',
                actions &&
                  !current &&
                  'pr-12 can-hover:pr-2 can-hover:group-hover/tab:pr-12 can-hover:group-focus-within/tab:pr-12 can-hover:group-has-data-[state=open]/tab:pr-12'
              )}
            >
              {tab.provider?.mark ? (
                <ProviderMark provider={tab.provider} className="size-4 items-center justify-center" />
              ) : (
                <Icon className="size-4 shrink-0" />
              )}
              <span className="min-w-0 flex-1 truncate">{tab.title}</span>
            </RowButton>
            {actions ? (
              <DropdownMenu modal={false} defaultOpen={openMenuId === tab.id}>
                <DropdownMenuTrigger asChild>
                  <IconButton
                    size="2xs"
                    label={`Session actions: ${tab.title}`}
                    tooltip="Session actions"
                    className="absolute right-7 can-hover:opacity-0 can-hover:group-hover/tab:opacity-100 can-hover:group-focus-within/tab:opacity-100 data-[state=open]:opacity-100"
                  >
                    <DotsHorizontalIcon />
                  </IconButton>
                </DropdownMenuTrigger>
                <DropdownMenuContent
                  align="end"
                  className="min-w-52"
                  onFocusOutside={openMenuId === tab.id ? (event) => event.preventDefault() : undefined}
                >
                  <SessionDropdownMenuItems view={actions.view} actions={actions.actions} />
                </DropdownMenuContent>
              </DropdownMenu>
            ) : null}
            {lone ? null : (
              <IconButton
                size="2xs"
                label={`Close ${tab.title}`}
                tooltip="Close tab"
                onClick={() => onClose(tab.id)}
                className="absolute right-1 can-hover:opacity-0 can-hover:group-hover/tab:opacity-100 can-hover:group-focus-within/tab:opacity-100 can-hover:group-data-[current=true]/tab:opacity-100 can-hover:group-has-data-[state=open]/tab:opacity-100"
              >
                <XIcon />
              </IconButton>
            )}
          </div>
        )
      })}
      <IconButton
        label="New session tab"
        onClick={onNewTab}
        className={cn('text-sidebar-secondary-foreground', pill && 'rounded-full')}
      >
        <PlusIcon />
      </IconButton>
      {fit === 'fill' ? <div data-tauri-drag-region className="min-w-4 flex-1 self-stretch" /> : null}
    </nav>
  )
}
