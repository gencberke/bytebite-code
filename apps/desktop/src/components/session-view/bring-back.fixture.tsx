// Pending (GEN-67): where Bring back lives in a fork, in two variants for the owner to compare
// (docs/specs/session-fork.md, "What is visible"). "Bring back to <source title>" is the spec's
// recommended name over T3 Code's "Merge back" (open question 4). Nothing is built or wired yet.
import type { ReactNode } from 'react'
import {
  ArchiveIcon,
  BranchAltIcon,
  DotsHorizontalIcon,
  MailIcon,
  PencilIcon,
  PinIcon,
  TrashIcon
} from '@/components/ui/icons'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { Spinner } from '@/components/ui/spinner'
import { defineFixture } from '@/fixtures/define-fixture'
import { BringBackButton, BringBackIcon, bringBackBusyLabel, bringBackLabel, type BringBackView } from './bring-back'
import { SessionActions } from './session-actions'

const sourceTitle = 'Ledger migration plan'
const views = {
  available: { sourceTitle, state: 'available' },
  unavailable: {
    sourceTitle,
    state: 'unavailable',
    reason: `Finish or stop ${sourceTitle}'s work and clear its queue before bringing a fork back.`
  },
  noTurn: { sourceTitle, state: 'unavailable', reason: 'Complete a Turn in this fork before bringing it back.' },
  busy: { sourceTitle, state: 'busy' }
} satisfies Record<string, BringBackView>
const noop = () => {}

function State({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1">
      <p className="text-xs text-muted-foreground">{name}</p>
      {children}
    </div>
  )
}

/** The window bar's right end on the chrome, as the fork's Session shows it. */
function WindowBar({ children, room }: { children: ReactNode; room?: boolean }) {
  return (
    <div className={room ? 'flex h-24 flex-col bg-sidebar' : 'flex flex-col bg-sidebar'}>
      <div className="flex h-bar items-center justify-end gap-0.5 pr-2 text-muted-foreground">
        {children}
        <SessionActions onFork={noop} onSidePanelOpenChange={noop} />
      </div>
    </div>
  )
}

/**
 * Variant A (recommended): a labelled control at the window bar's end, before Fork session.
 * Unavailable it stays with its reason in the tooltip and its name; busy shows the spinner.
 */
export const windowBarA = defineFixture({
  render: () => (
    <div className="flex w-160 flex-col gap-4">
      <State name="Available">
        <WindowBar>
          <BringBackButton view={views.available} onBringBack={noop} />
        </WindowBar>
      </State>
      <State name="Unavailable: the source is working (tooltip shown)">
        <WindowBar room>
          <BringBackButton view={views.unavailable} onBringBack={noop} tooltipOpen />
        </WindowBar>
      </State>
      <State name="Unavailable: no completed Turn in the fork (tooltip shown)">
        <WindowBar room>
          <BringBackButton view={views.noTurn} onBringBack={noop} tooltipOpen />
        </WindowBar>
      </State>
      <State name="Busy">
        <WindowBar>
          <BringBackButton view={views.busy} onBringBack={noop} />
        </WindowBar>
      </State>
    </div>
  )
})

const stayOpen = (event: Event) => event.preventDefault()

/**
 * Variant B, drawn by fixture support rather than the product menu: Bring back in the Session's
 * menu (the tab's "···" and the sidebar row's menus), after Fork. Unavailable, the item is
 * disabled and its reason is its second line; busy, the spinner takes its icon's place.
 */
function SessionMenuB({ view }: { view: BringBackView }) {
  const unavailable = view.state === 'unavailable'
  const busy = view.state === 'busy'
  return (
    <div className="flex h-96 w-160 justify-end bg-sidebar p-2">
      <DropdownMenu modal={false} defaultOpen>
        <DropdownMenuTrigger asChild>
          <IconButton label="Session actions">
            <DotsHorizontalIcon />
          </IconButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-72" onFocusOutside={stayOpen}>
          <DropdownMenuItem>
            <PencilIcon />
            Rename
          </DropdownMenuItem>
          <DropdownMenuItem>
            <PinIcon />
            Pin
          </DropdownMenuItem>
          <DropdownMenuItem>
            <MailIcon />
            Mark as unread
          </DropdownMenuItem>
          <DropdownMenuItem>
            <BranchAltIcon />
            Fork
          </DropdownMenuItem>
          <DropdownMenuItem disabled={unavailable || busy} className={unavailable ? 'items-start py-1.5' : undefined}>
            {busy ? <Spinner /> : <BringBackIcon className={unavailable ? 'mt-0.5' : undefined} />}
            {unavailable ? (
              <span className="flex min-w-0 flex-col">
                <span>{bringBackLabel(view)}</span>
                <span className="text-xs text-muted-foreground">{view.reason}</span>
              </span>
            ) : busy ? (
              bringBackBusyLabel
            ) : (
              bringBackLabel(view)
            )}
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem>
            <ArchiveIcon />
            Archive
          </DropdownMenuItem>
          <DropdownMenuItem variant="destructive">
            <TrashIcon />
            Delete…
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  )
}

/** Variant B, available. */
export const sessionMenuB = defineFixture({ render: () => <SessionMenuB view={views.available} /> })
/** Variant B, unavailable with its reason as the item's second line. */
export const sessionMenuBUnavailable = defineFixture({ render: () => <SessionMenuB view={views.unavailable} /> })
/** Variant B, busy. */
export const sessionMenuBBusy = defineFixture({ render: () => <SessionMenuB view={views.busy} /> })
