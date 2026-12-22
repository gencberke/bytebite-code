import { memo, useEffect, useState, useRef } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { ArrowLeftIcon, ArrowRightIcon, ArrowRotateCwIcon } from '@/components/ui/icons'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { ProjectIcon } from '@/components/session-list/project-icon'
import { filters, type DashboardView, type DashboardActions } from './dashboard-view'
import { DashboardChat } from './dashboard-chat'
import { DashboardUsage } from './dashboard-usage'

type Props = { view: DashboardView; actions: DashboardActions }
// Sidebar snapshots may change without changing any displayed fields.
function sameRows<T extends object>(a: T[], b: T[]) {
  return a === b || (a.length === b.length && a.every((row, i) =>
    (Object.keys(row) as (keyof T)[]).every((key) => row[key] === b[i]![key])
  ))
}
const Recaps = memo(function Recaps({ view, actions }: Props) {
  const rail = useRef<HTMLDivElement>(null)
  const [range, setRange] = useState({ start: 1, end: 3 })
  const count = view.cards.length
  useEffect(() => {
    const node = rail.current!
    function measure() {
      const first = node.children.item(0)
      if (!first) return
      const stride = first.clientWidth
      if (!stride) return
      const start = Math.round(node.scrollLeft / stride) + 1
      setRange({ start, end: Math.min(count, start - 1 + Math.round(node.clientWidth / stride)) })
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(node)
    node.addEventListener('scroll', measure)
    return () => {
      observer.disconnect()
      node.removeEventListener('scroll', measure)
    }
  }, [count])
  const move = (delta: number) => {
    const node = rail.current!
    node.scrollBy({ left: delta * (node.children.item(0)?.clientWidth ?? 0) })
  }
  const changed = view.cards.filter((card) => card.stale).length
  return (
    <>
      <header className="flex flex-wrap items-center justify-between gap-2">
        <h1 className="text-title text-foreground">{view.date}</h1>
        <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
          <span className="text-foreground">Recap · Last 7 days</span>
          {changed > 0 && <span>{changed} to update</span>}
          <IconButton
            label="Refresh recap"
            tooltip={
              view.model ? 'Send recent session previews to the selected model' : 'Choose a Dashboard model first'
            }
            disabled={!count || !view.model || !!view.busy}
            onClick={actions.refresh}
            size="xs"
          >
            <ArrowRotateCwIcon />
          </IconButton>
          {count > 0 && (range.start > 1 || range.end < count) && (
            <>
              <IconButton size="xs" label="Previous projects" disabled={range.start === 1} onClick={() => move(-1)}>
                <ArrowLeftIcon />
              </IconButton>
              <span>
                {range.start}
                {range.end !== range.start ? '–' + range.end : ''} of {count}
              </span>
              <IconButton size="xs" label="Next projects" disabled={range.end >= count} onClick={() => move(1)}>
                <ArrowRightIcon />
              </IconButton>
            </>
          )}
        </div>
      </header>
      <div
        ref={rail}
        aria-label="Recent projects"
        className="-mx-1.5 flex shrink-0 snap-x snap-mandatory overflow-x-auto motion-safe:scroll-smooth"
      >
        {view.cards.map((card) => (
          <div key={card.id} className="min-w-0 shrink-0 basis-full snap-start px-1.5 @xl:basis-1/2 @4xl:basis-1/3">
            <article className="surface-inset flex h-full min-h-40 flex-col gap-2 p-4">
              <h2 className="flex items-center gap-2 text-label text-foreground">
                <ProjectIcon className="text-muted-foreground" />
                <span className="truncate">{card.name}</span>
                <span className="ml-auto text-xs text-muted-foreground">{card.time}</span>
              </h2>
              <p className="line-clamp-4 text-sm break-words text-chat-foreground" title={card.text}>
                {card.text}
              </p>
              <RowButton
                className="mt-auto text-row text-muted-foreground"
                onClick={() => actions.open(card.sessionId)}
              >
                <span className="truncate">{card.title}</span>↗
              </RowButton>
            </article>
          </div>
        ))}
        {!count && (
          <p className="surface-inset w-full p-4 text-row text-muted-foreground">
            No project activity in the last 7 days. Ask about an older project by name.
          </p>
        )}
      </div>
    </>
  )
}, (a, b) =>
  a.actions.open === b.actions.open && a.actions.refresh === b.actions.refresh &&
  a.view.date === b.view.date && a.view.model === b.view.model && a.view.busy === b.view.busy &&
  sameRows(a.view.cards, b.view.cards)
)
const Sessions = memo(function Sessions({ view, actions }: Props) {
  const [filter, setFilter] = useState<(typeof filters)[number]>('All')
  const [limit, setLimit] = useState(50)
  const rows = filter === 'All' ? view.rows : view.rows.filter((r) => r.group === filter)
  return (
    <section className="surface-inset flex min-w-0 flex-col gap-2 p-4" aria-label="Sessions">
      <header className="flex items-center justify-between">
        <h2 className="text-label text-foreground">Sessions</h2>
        <span className="text-xs text-muted-foreground">{view.rows.length} total</span>
      </header>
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
              {f === 'All' ? view.rows.length : view.rows.filter((r) => r.group === f).length}
            </span>
          </Button>
        ))}
      </div>
      <div key={filter} className="-mx-2 max-h-64 overflow-y-auto">
        {rows.slice(0, limit).map((r) => (
          <RowButton key={r.id} className="items-start px-2 py-1.5" onClick={() => actions.open(r.id)}>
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
}, (a, b) => a.actions.open === b.actions.open && sameRows(a.view.rows, b.view.rows))
export function Dashboard(props: Props) {
  return (
    <div data-slot="dashboard" className="@container flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto @min-[65rem]/panel:[[data-slot=app-panel]:has(>[data-slot=status-bar])_&]:mb-12">
      <div className="mx-auto flex w-full max-w-7xl flex-1 flex-col gap-3 p-4 @xl:p-6">
        <Recaps {...props} />
        <DashboardChat {...props} />
        <div className="grid flex-1 grid-cols-1 gap-3 @4xl:grid-cols-[1.1fr_1fr]">
          <Sessions {...props} />
          <DashboardUsage
            usage={props.view.usage}
            history={props.view.history}
            usageError={props.view.usageError}
            retry={props.actions.retryUsage}
          />
        </div>
      </div>
    </div>
  )
}
