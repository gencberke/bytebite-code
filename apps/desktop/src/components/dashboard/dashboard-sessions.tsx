import { memo, useState } from 'react'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/row-button'
import { filters, type DashboardRow } from './dashboard-view'

/** Every listed Session by state, newest activity first. */
export const DashboardSessions = memo(function DashboardSessions({
  rows: all,
  open
}: {
  rows: DashboardRow[]
  open: (id: string) => void
}) {
  const [filter, setFilter] = useState<(typeof filters)[number]>('All')
  const [limit, setLimit] = useState(50)
  const rows = filter === 'All' ? all : all.filter((r) => r.group === filter)
  return (
    <section className="flex min-w-0 flex-col gap-2 p-3" aria-label="Sessions">
      <div className="-mx-1.5 flex flex-wrap">
        {filters.map((f) => (
          <Button
            key={f}
            variant="ghost"
            size="sm"
            className="gap-1.5 px-1.5 font-normal text-muted-foreground"
            aria-pressed={f === filter}
            onClick={() => {
              setFilter(f)
              setLimit(50)
            }}
          >
            {f}
            <span className="text-xs text-muted-foreground">
              {f === 'All' ? all.length : all.filter((r) => r.group === f).length}
            </span>
          </Button>
        ))}
      </div>
      <div key={filter} aria-label="Session list" role="region" className="-mx-1 max-h-96 overflow-y-auto">
        {rows.slice(0, limit).map((r) => (
          <RowButton key={r.id} className="items-start px-2 py-1.5" onClick={() => open(r.id)}>
            <SessionStateIcon state={r.state} className="mt-0.5" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-xs text-muted-foreground">
              <span className="flex items-center gap-2">
                <span className="flex-1 truncate text-row text-foreground">{r.title}</span>
                {filter === 'All' && <span className="shrink-0">{r.group}</span>}
                {r.time}
              </span>
              <span className="truncate">{[r.project, r.preview].filter(Boolean).join(' · ')}</span>
            </span>
          </RowButton>
        ))}
        {!rows.length && <p className="p-2 text-row text-muted-foreground">No sessions here.</p>}
        {rows.length > limit && (
          <Button variant="ghost" size="sm" onClick={() => setLimit(limit + 50)}>
            Show more
          </Button>
        )}
      </div>
    </section>
  )
})
