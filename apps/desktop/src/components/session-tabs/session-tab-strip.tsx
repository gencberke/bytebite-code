import { useLayoutEffect, useRef } from 'react'
import {
  ChatIcon,
  ComposeEditSquareIcon,
  DotsHorizontalIcon,
  PlusIcon,
  SettingsIcon,
  XIcon
} from '@/components/ui/icons'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { useShownState, type SessionActivity } from '@/components/session-list/session-activity-time'
import type { ProviderView, SessionState } from '@/components/session-list/session-list-view'
import {
  SessionDropdownMenuItems,
  type SessionMenuActions,
  type SessionMenuView
} from '@/components/session-list/session-menu'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { ComputerMark, connectionLabel, type SessionComputer } from '@/components/remote/session-computer'
import { cn } from '@/lib/class-names'

export type SessionTabView = {
  id: string
  title: string
  /** The New session draft rather than a Session. */
  draft?: boolean
  /** The app's Settings rather than a Session. Its close button always shows. */
  settings?: boolean
  /** The Session's provider, whose mark leads the tab. */
  provider?: ProviderView
  /** The other computer the Session runs on, beside the provider's mark. A local Session has none. */
  computer?: SessionComputer
  /** The Session's state, shown at the tab's end as its sidebar row shows it. */
  activity?: { state: SessionState; unread: boolean } & SessionActivity
}

type SessionTabStripProps = {
  tabs: SessionTabView[]
  currentId?: string
  onSelect: (id: string) => void
  onClose: (id: string) => void
  /** Opens the draft in a new tab. */
  onNewTab?: () => void
  /** A Session tab's actions, the sidebar row's menu; the draft has none. */
  menu?: (id: string) => { view: SessionMenuView; actions: SessionMenuActions } | undefined
  /** Fixtures only: the tab whose menu renders open. */
  openMenuId?: string
}

/** Shown with a pointer while the tab is hovered, keyboard-focused or has its menu open. */
const revealed =
  'can-hover:group-hover/tab:opacity-100 can-hover:group-has-[:focus-visible]/tab:opacity-100 can-hover:group-has-data-[state=open]/tab:opacity-100'

/** The actions replace the glyph on focus. Keep its text in the tab's accessible name. */
function TabState({ activity }: { activity: NonNullable<SessionTabView['activity']> }) {
  const state = useShownState(activity)
  return (
    <SessionStateIcon
      state={state}
      className="can-hover:group-hover/tab:sr-only can-hover:group-has-[:focus-visible]/tab:sr-only can-hover:group-has-data-[state=open]/tab:sr-only"
    />
  )
}

/** Where a remote Session runs. Its connection speaks up only while it is not simply there. */
function TabComputer({ computer }: { computer: SessionComputer }) {
  const state = connectionLabel[computer.connection]
  return (
    <span
      data-slot="session-tab-computer"
      title={state ? `${computer.name} · ${state}` : computer.name}
      className="flex shrink-0 text-muted-foreground"
    >
      <ComputerMark computer={computer} />
      <span className="sr-only">
        On {computer.name}
        {state ? `, ${state}` : ''}:
      </span>
    </span>
  )
}

/**
 * The open Sessions, after Capy's window tabs: one strip on the top row of the main frame, or of
 * each pane of a split. A tab names its Session after its provider's mark, its title fading at its end
 * as a sidebar row's does, and ends with the Session's state as the row's icon. With a pointer,
 * the close button and a Session's "···" show only while the tab is hovered, keyboard-focused or
 * its menu is open, in the state's place (owner, 2026-12-03). The last tab, when it is the draft,
 * has nothing to close.
 */
export function SessionTabStrip({
  tabs,
  currentId,
  onSelect,
  onClose,
  onNewTab,
  menu,
  openMenuId
}: SessionTabStripProps) {
  const strip = useRef<HTMLElement>(null)
  useLayoutEffect(() => {
    const current = strip.current?.querySelector<HTMLElement>('[data-tab-id][data-current]')
    current?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' })
  }, [strip, currentId, tabs.length])
  const lone = tabs.filter((tab) => !tab.settings).length === 1
  const owners = new Map<string, string | undefined>()
  const sharedTitles = new Set<string>()
  for (const { title, computer, settings } of tabs) {
    if (settings) continue
    if (owners.has(title) && owners.get(title) !== computer?.name) sharedTitles.add(title)
    else owners.set(title, computer?.name)
  }
  return (
    <div data-tab-strip data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-1 self-stretch">
      <nav
        ref={strip}
        aria-label="Open sessions"
        data-tauri-drag-region
        className="flex min-w-0 items-center gap-1 self-stretch overflow-x-auto"
      >
        {tabs.map((tab) => {
          const current = tab.id === currentId
          const owner = sharedTitles.has(tab.title) ? tab.computer?.name : undefined
          const label = owner ? `${tab.title} · ${owner}` : tab.title
          const Icon = tab.settings ? SettingsIcon : tab.draft ? ComposeEditSquareIcon : ChatIcon
          const closable = !(lone && tab.draft)
          const actions = tab.draft || tab.settings ? undefined : menu?.(tab.id)
          return (
            <div
              key={tab.id}
              data-slot="session-tab"
              data-tab-id={tab.id}
              data-current={current ? 'true' : undefined}
              onMouseDown={(event) => {
                // Over tabs that scroll, Chromium would start autoscroll and never send the click.
                if (event.button === 1) event.preventDefault()
              }}
              onAuxClick={(event) => {
                // React also bubbles events here from the tab's menu, which renders outside it.
                if (event.button !== 1 || !closable || !event.currentTarget.contains(event.target as Node)) return
                event.preventDefault()
                onClose(tab.id)
              }}
              className={cn(
                'group/tab relative flex h-control-sm w-56 min-w-24 items-center rounded-md text-muted-foreground transition-control',
                // Another tab keeps its wash while its menu is open.
                current
                  ? 'bg-accent text-foreground work-arrival'
                  : 'can-hover:hover:bg-accent has-data-[state=open]:bg-accent'
              )}
            >
              <RowButton
                data-tab-handle={tab.settings ? undefined : tab.id}
                variant="quiet"
                aria-current={current ? 'page' : undefined}
                title={label}
                onClick={() => onSelect(tab.id)}
                className={cn(
                  'h-full gap-2 pr-2 pl-2 text-row',
                  // Room for the buttons only where they show: always without a pointer, otherwise
                  // while the tab is hovered, keyboard-focused or has its menu open.
                  tab.settings && 'pr-8',
                  closable &&
                    !tab.settings &&
                    !actions &&
                    'pr-8 can-hover:pr-2 can-hover:group-hover/tab:pr-8 can-hover:group-has-[:focus-visible]/tab:pr-8',
                  actions &&
                    'pr-12 can-hover:pr-2 can-hover:group-hover/tab:pr-12 can-hover:group-has-[:focus-visible]/tab:pr-12 can-hover:group-has-data-[state=open]/tab:pr-12'
                )}
              >
                {tab.provider?.mark ? (
                  <ProviderMark provider={tab.provider} className="size-4 items-center justify-center" />
                ) : (
                  <Icon className="size-4 shrink-0" />
                )}
                {tab.computer ? <TabComputer computer={tab.computer} /> : null}
                {owner && (
                  <bdi aria-hidden="true" className="max-w-2/5 truncate text-xs">
                    {owner}
                  </bdi>
                )}
                <span className="min-w-0 flex-1 text-fade">{tab.title}</span>
                {tab.activity ? <TabState activity={tab.activity} /> : null}
              </RowButton>
              {actions ? (
                <DropdownMenu modal={false} defaultOpen={openMenuId === tab.id}>
                  <DropdownMenuTrigger asChild>
                    <IconButton
                      size="2xs"
                      label={`Session actions: ${label}`}
                      tooltip="Session actions"
                      className={cn('absolute right-7 can-hover:opacity-0', revealed)}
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
              {closable ? (
                <IconButton
                  size="2xs"
                  label={tab.settings ? 'Close settings' : `Close ${label}`}
                  tooltip="Close tab"
                  onClick={() => onClose(tab.id)}
                  className={cn('absolute right-1', !tab.settings && ['can-hover:opacity-0', revealed])}
                >
                  <XIcon />
                </IconButton>
              ) : null}
            </div>
          )
        })}
      </nav>
      {/* Outside the scrolling tabs, so a crowded strip never pushes it out of view. */}
      {onNewTab && (
        <IconButton label="New session tab" onClick={onNewTab} className="shrink-0 text-muted-foreground">
          <PlusIcon />
        </IconButton>
      )}
      <div data-tauri-drag-region className="min-w-4 flex-1 self-stretch" />
    </div>
  )
}
