// Design (pending, GEN-289): the list column of the floating layout's sidebar card.
import { useEffect, useState, type ReactNode } from 'react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'
import { ArchiveIcon, ChevronLeftMdIcon, ChevronRightMdIcon, ComposeEditSquareIcon, SearchIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'

type SidebarListColumnProps = {
  /** What the list shows: "Sessions" in Projects view, "Activity" in Activity view. */
  title: string
  /** A count after the title, when the view has a natural one. */
  count?: number
  /** A control before the title, such as Back from the archived list. */
  leading?: ReactNode
  /** Icons at the header's end, such as New session. */
  actions?: ReactNode
  /** A row under the header: the search field (`SidebarListSearch`). */
  search?: ReactNode
  /** The column's foot, below the scrolling list: the Archived row (`SidebarArchivedRow`). */
  foot?: ReactNode
  /** The session list: sections and project groups, unchanged. It scrolls; the header stays. */
  children: ReactNode
}

/**
 * The second tier of the sidebar, after the reference's list card: a heading with a quiet count
 * and New session, a search field, the session list, and the Archived row at its foot. The app's
 * name has moved to the rail's mark, so the list starts with what it lists.
 */
export function SidebarListColumn({ title, count, leading, actions, search, foot, children }: SidebarListColumnProps) {
  return (
    <section aria-label={title} data-slot="sidebar-list" className="flex min-w-0 flex-1 flex-col">
      <header className={cn('flex h-bar shrink-0 items-center gap-2 pt-1 pr-2', leading ? 'pl-2' : 'pl-4')}>
        {leading}
        <h2 className="min-w-0 truncate text-label">{title}</h2>
        {count === undefined ? null : (
          <span className="text-xs text-sidebar-secondary-foreground tabular-nums">{count}</span>
        )}
        <div className="ml-auto flex items-center gap-0.5">{actions}</div>
      </header>
      {search ? <div className="shrink-0 px-2 pt-1 pb-2">{search}</div> : null}
      <div
        className={cn(
          'flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-2 pt-1 pb-3',
          // The list fades out above the foot instead of being cut by it.
          foot && 'history-fade'
        )}
      >
        {children}
      </div>
      {foot ? <div className="shrink-0 px-2 pt-1 pb-2">{foot}</div> : null}
    </section>
  )
}

type SessionsColumnProps = {
  /** The sidebar's view: Projects lists "Sessions" with their count, Activity lists "Activity". */
  view: 'projects' | 'activity'
  /** How many Sessions the Projects view lists. */
  count: number
  /** The New session draft is the current place: New session carries the current wash. */
  newSessionCurrent: boolean
  onNewSession: () => void
  /** Opens Session search; absent until search is connected. */
  onSearch?: () => void
  /** The archived Sessions: the Archived row at the foot while any are archived, opening them in the column. */
  archived?: {
    /** Absent until read. */
    count?: number
    /** Keeps the count current while the column shows; returns the release. */
    watchCount?: () => () => void
    /** The archived list (`ArchivedSessionList`), in the column once the row opens it. */
    list: ReactNode
  }
  /** The Session list (`SessionList`). */
  children: ReactNode
}

/**
 * The list column as the Session list fills it: what the view lists, with its count in Projects
 * view, New session at the header's end, the search field, then the list.
 */
export function SessionsColumn({
  view,
  count,
  newSessionCurrent,
  onNewSession,
  onSearch,
  archived,
  children
}: SessionsColumnProps) {
  const [archivedOpen, setArchivedOpen] = useState(false)
  const watchCount = archived?.watchCount
  useEffect(() => watchCount?.(), [watchCount])
  if (archived && archivedOpen)
    return (
      <ArchivedColumn count={archived.count} onBack={() => setArchivedOpen(false)}>
        {archived.list}
      </ArchivedColumn>
    )
  return (
    <SidebarListColumn
      title={view === 'projects' ? 'Sessions' : 'Activity'}
      count={view === 'projects' ? count : undefined}
      actions={
        <IconButton
          label="New session"
          hint={<ShortcutHint id="new-session" />}
          data-current={newSessionCurrent || undefined}
          onClick={onNewSession}
          className="text-sidebar-secondary-foreground"
        >
          <ComposeEditSquareIcon />
        </IconButton>
      }
      search={<SidebarListSearch onOpen={onSearch} />}
      foot={
        archived?.count ? <SidebarArchivedRow count={archived.count} onOpen={() => setArchivedOpen(true)} /> : undefined
      }
    >
      {children}
    </SidebarListColumn>
  )
}

/**
 * The archived Sessions in the list's place, opened from its Archived row: Back to the Sessions,
 * the title with their count, and the archived list (`ArchivedSessionList`).
 */
export function ArchivedColumn({
  count,
  onBack,
  children
}: {
  /** Absent until the count is read. */
  count?: number
  onBack: () => void
  children: ReactNode
}) {
  return (
    <SidebarListColumn
      title="Archived"
      count={count}
      leading={
        <IconButton label="Back to sessions" onClick={onBack} className="text-sidebar-secondary-foreground">
          <ChevronLeftMdIcon />
        </IconButton>
      }
    >
      {children}
    </SidebarListColumn>
  )
}

/**
 * The search field at the top of the list, after the reference: a recessed field that opens
 * Session search (the palette) on click or ⌘K. It holds its place, dimmed and saying so, until
 * search is connected, as the sidebar's search icon does today.
 */
export function SidebarListSearch({ onOpen }: { onOpen?: () => void }) {
  const field = (
    <RowButton
      variant="quiet"
      aria-label="Search sessions"
      aria-disabled={onOpen ? undefined : true}
      onClick={onOpen}
      data-slot="sidebar-list-search"
      className={cn(
        'h-control-md gap-2 px-2 text-row text-sidebar-secondary-foreground surface-recess',
        // ui-check-ignore disabled-opacity: an unconnected field keeps its place, dimmed, and its tooltip says why
        onOpen ? 'can-hover:hover:text-sidebar-foreground' : 'cursor-default opacity-50'
      )}
    >
      <SearchIcon aria-hidden="true" className="size-4 shrink-0" />
      <span className="min-w-0 flex-1 truncate">Search</span>
      <ShortcutHint id="search-sessions" className="text-xs" />
    </RowButton>
  )
  if (onOpen) return field
  return (
    <Tooltip>
      <TooltipTrigger asChild>{field}</TooltipTrigger>
      <TooltipContent side="right">Search is not available yet</TooltipContent>
    </Tooltip>
  )
}

/**
 * Proposal (GEN-289, after the reference): the archived Sessions one row away, at the list's
 * foot, with their count. It opens the archived list in the column (`ArchivedSessionList`), the
 * same list Settings → General holds today (GEN-45). Shown only while something is archived.
 */
export function SidebarArchivedRow({ count, onOpen }: { count: number; onOpen: () => void }) {
  return (
    <RowButton
      variant="sidebar"
      onClick={onOpen}
      data-slot="sidebar-archived-row"
      className="h-control-md gap-2 px-2 text-row"
    >
      <ArchiveIcon aria-hidden="true" className="size-4 shrink-0 text-sidebar-secondary-foreground" />
      <span className="min-w-0 flex-1 truncate">
        Archived <span className="ml-1 text-xs text-sidebar-secondary-foreground tabular-nums">{count}</span>
      </span>
      <ChevronRightMdIcon aria-hidden="true" className="size-4 shrink-0 text-sidebar-secondary-foreground" />
    </RowButton>
  )
}
