import { memo, useRef, useState } from 'react'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { Input } from '@/components/ui/input'
import { ChevronDownMdIcon, SearchIcon, XIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { activityLabels } from '@/components/session-list/session-list-wording'
import type { SessionDevice } from '@/components/session-list/session-list-view'
import { deviceIcon } from '@/components/remote/remote-view'
import { cn } from '@/lib/class-names'
import { filters, type DashboardActions, type DashboardRow } from './dashboard-view'

type Filter = (typeof filters)[number]
const rowKey = (row: DashboardRow) => `${row.environmentId ?? ''}:${row.id}`

function DeviceLabel({ device }: { device: SessionDevice }) {
  const Icon = deviceIcon(device.kind)
  return (
    <span
      data-slot="dashboard-device"
      title={device.name}
      className={cn('flex shrink-0 items-center gap-1', !device.online && 'opacity-50')}
    >
      <Icon aria-hidden="true" className="size-3.5 shrink-0" />
      <bdi className="max-w-32 truncate">{device.name}</bdi>
      {!device.online && <span className="shrink-0">· {activityLabels.offline}</span>}
    </span>
  )
}

function SessionRow({ row, open }: { row: DashboardRow; open: DashboardActions['open'] }) {
  return (
    <RowButton className="items-start px-2 py-1.5" onClick={() => open(row.id, row.environmentId)}>
      <SessionStateIcon state={row.state} className="mt-0.5" />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-xs text-muted-foreground">
        <span className="flex items-baseline gap-2">
          <span className="flex-1 truncate text-row text-foreground">{row.title}</span>
          {row.time}
        </span>
        {row.device ? (
          <span className="flex min-w-0 items-center gap-1.5">
            <DeviceLabel device={row.device} />
            <span aria-hidden="true">·</span>
            <span className="truncate">
              {[row.project, row.group, row.preview !== row.title && row.preview].filter(Boolean).join(' · ')}
            </span>
          </span>
        ) : (
          <span className="truncate">
            {[row.project, row.group, row.preview !== row.title && row.preview].filter(Boolean).join(' · ')}
          </span>
        )}
      </span>
    </RowButton>
  )
}

/** Group actionable work first in All. Each Session appears once, even across pages. */
export const DashboardSessions = memo(function DashboardSessions({
  rows: all,
  open
}: {
  rows: DashboardRow[]
  open: DashboardActions['open']
}) {
  const search = useRef<HTMLButtonElement>(null)
  const [query, setQuery] = useState<string>()
  const term = query?.trim().toLowerCase()
  const rows = term
    ? all.filter((row) => [row.project, row.title, row.preview].some((text) => text?.toLowerCase().includes(term)))
    : all
  const [filter, setFilter] = useState<Filter>('All')
  const [limit, setLimit] = useState(50)
  const closeSearch = () => {
    setQuery(undefined)
    setLimit(50)
    search.current?.focus()
  }
  const waiting =
    filter === 'All'
      ? [...rows.filter((row) => row.group === 'Needs you'), ...rows.filter((row) => row.group === 'To review')]
      : []
  const rest =
    filter === 'All'
      ? rows.filter((row) => row.group === 'Working' || row.group === 'Done')
      : rows.filter((row) => row.group === filter)
  const count = waiting.length + rest.length
  return (
    <section
      className="flex min-h-0 min-w-0 flex-1 flex-col border-l p-2 @3xl:flex-2 @3xl:border-t @3xl:border-l-0"
      aria-label="Sessions"
    >
      <div className="flex items-center justify-between gap-1 pl-2 pb-1">
        <h2 className="mr-auto text-label">Sessions</h2>
        <IconButton
          ref={search}
          label={query === undefined ? 'Search sessions' : 'Close session search'}
          aria-expanded={query !== undefined}
          size="xs"
          className="text-muted-foreground"
          onClick={() => (query === undefined ? setQuery('') : closeSearch())}
        >
          {query === undefined ? <SearchIcon /> : <XIcon />}
        </IconButton>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button
              variant="ghost"
              size="sm"
              className="min-w-0 shrink gap-1 font-normal text-muted-foreground"
              aria-label={`Filter sessions, ${filter} ${count}`}
            >
              <span className="truncate">{filter}</span>
              <span className="text-xs tabular-nums">{count}</span>
              <ChevronDownMdIcon />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuRadioGroup
              value={filter}
              onValueChange={(value) => {
                setFilter(value as Filter)
                setLimit(50)
              }}
            >
              {filters.map((f) => (
                <DropdownMenuRadioItem key={f} value={f}>
                  {f}
                  <span className="ml-auto pl-4 text-xs text-muted-foreground tabular-nums">
                    {f === 'All' ? rows.length : rows.filter((row) => row.group === f).length}
                  </span>
                </DropdownMenuRadioItem>
              ))}
            </DropdownMenuRadioGroup>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      {query !== undefined && (
        <Input
          autoFocus
          aria-label="Search dashboard sessions"
          placeholder="Project, session or preview"
          className="mb-1 shrink-0"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value)
            setLimit(50)
          }}
          onKeyDown={(e) => {
            if (e.key !== 'Escape' || e.nativeEvent.isComposing) return
            e.preventDefault()
            e.stopPropagation()
            closeSearch()
          }}
        />
      )}
      <div
        key={JSON.stringify([filter, term])}
        aria-label="Session list"
        role="region"
        className="relative min-h-0 overflow-y-auto overscroll-contain"
      >
        {waiting.length > 0 && (
          <section aria-label="Waiting for you">
            <h3 className="px-2 py-1 text-xs text-muted-foreground">Waiting for you {waiting.length}</h3>
            {waiting.slice(0, limit).map((row) => (
              <SessionRow key={rowKey(row)} row={row} open={open} />
            ))}
          </section>
        )}
        {waiting.length > 0 && waiting.length < limit && rest.length > 0 && (
          <h3 className="px-2 pt-2 pb-1 text-xs text-muted-foreground">Other sessions</h3>
        )}
        {rest.slice(0, Math.max(0, limit - waiting.length)).map((row) => (
          <SessionRow key={rowKey(row)} row={row} open={open} />
        ))}
        {!count && (
          <p className="p-2 text-row text-muted-foreground">{term ? 'No matching sessions.' : 'No sessions here.'}</p>
        )}
        {count > limit && (
          <Button variant="ghost" size="sm" onClick={() => setLimit(limit + 50)}>
            Show more
          </Button>
        )}
      </div>
    </section>
  )
})
