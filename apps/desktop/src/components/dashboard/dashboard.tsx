import { memo, useEffect, useState, useRef } from 'react'
import { flushSync } from 'react-dom'
import { motionReduced } from '@/lib/motion-preference'
import { dashboardProject } from '@/lib/dashboard-layout'
import { cn } from '@/lib/class-names'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import {
  ArrowDownIcon,
  ArrowLeftIcon,
  ArrowRightIcon,
  ArrowRotateCwIcon,
  ArrowUpIcon,
  ExpandIcon
} from '@/components/ui/icons'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { ProjectIcon } from '@/components/session-list/project-icon'
import { filters, type DashboardView, type DashboardActions } from './dashboard-view'
import { DashboardPriorities, DashboardReading } from './dashboard-projects'
import { DashboardChat } from './dashboard-chat'
import { DashboardUsage } from './dashboard-usage'

type Props = { view: DashboardView; actions: DashboardActions }
// Sidebar snapshots may change without changing any displayed fields.
function sameRows<T extends object>(a: T[], b: T[]) {
  return (
    a === b ||
    (a.length === b.length &&
      a.every((row, i) => (Object.keys(row) as (keyof T)[]).every((key) => row[key] === b[i]![key])))
  )
}
const Recaps = memo(
  function Recaps({ view, actions }: Props) {
    const rail = useRef<HTMLDivElement>(null)
    const [visible, setRange] = useState({ start: 1, end: 3 })
    const count = view.cards.length
    const focused = view.focusProject !== undefined
    const showRail = !focused && view.layout === 'overview'
    const index = Math.max(
      0,
      view.cards.findIndex((c) => c.id === view.focusProject)
    )
    const selected = view.cards[index]
    const range = focused ? { start: index + 1, end: index + 1 } : visible
    const reader = useRef<HTMLParagraphElement>(null)
    const [overflow, setOverflow] = useState<'more' | 'end'>()
    useEffect(() => {
      const node = reader.current
      if (!node) return
      const measure = () => {
        const remaining = node.scrollHeight - node.clientHeight
        setOverflow(remaining <= 1 ? undefined : node.scrollTop >= remaining - 1 ? 'end' : 'more')
      }
      const observer = new ResizeObserver(measure)
      observer.observe(node)
      node.addEventListener('scroll', measure)
      measure()
      return () => {
        observer.disconnect()
        node.removeEventListener('scroll', measure)
      }
    }, [focused, selected?.id, selected?.text])
    const expand = useRef<HTMLButtonElement>(null)
    const origin = useRef<HTMLButtonElement | null>(null)
    const navigate = (project?: string, trigger?: HTMLButtonElement) => {
      if (trigger) origin.current = trigger
      const change = () => {
        flushSync(() => actions.setFocus(project))
        if (project !== undefined) reader.current?.focus()
        else {
          const button = origin.current
          if (button?.isConnected) button.focus()
          else expand.current?.focus()
          origin.current = null
        }
      }
      if (!document.startViewTransition || motionReduced()) return change()
      const card =
        origin.current?.closest('article') ?? rail.current?.children.item(visible.start - 1)?.querySelector('article')
      if (card) card.style.viewTransitionName = 'dashboard-recap'
      const transition = document.startViewTransition(change)
      void transition.finished.finally(() => {
        if (card) card.style.viewTransitionName = ''
      })
    }
    useEffect(() => {
      const node = rail.current!
      if (!showRail) return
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
    }, [count, showRail])
    const move = (delta: number) => {
      const node = rail.current!
      if (focused) return actions.setFocus(view.cards[index + delta]?.id)
      node.scrollBy({ left: delta * (node.children.item(0)?.clientWidth ?? 0) })
    }
    const changed = view.cards.filter((card) => card.stale).length
    return (
      <>
        <header className="flex shrink-0 flex-wrap items-center justify-between gap-2">
          {focused ? (
            <div className="flex min-w-0 basis-full items-center gap-2 @2xl:basis-auto @2xl:max-w-1/2">
              <Button
                size="sm"
                variant="ghost"
                className="-ml-2 shrink-0 text-muted-foreground"
                onClick={() => navigate()}
              >
                <ArrowLeftIcon /> Dashboard
              </Button>
              <h1 className="truncate text-title text-foreground" aria-live="polite">
                {selected?.name ?? view.date}
              </h1>
            </div>
          ) : (
            <h1 className="text-title text-foreground">{view.date}</h1>
          )}
          <div className="flex items-center gap-2 text-xs text-muted-foreground empty:hidden">
            {(focused || showRail) && count > 0 && (range.start > 1 || range.end < count) && (
              <div className="flex shrink-0 items-center gap-2">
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
              </div>
            )}
          </div>
          <div className="ml-auto flex flex-wrap items-center justify-end gap-2 text-xs text-muted-foreground">
            <div className="flex shrink-0 items-center gap-2">
              <span>Recap · Last 7 days</span>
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
            </div>
            {!focused && count > 0 && (
              <IconButton
                ref={expand}
                label="Expand recap"
                onClick={(event) => {
                  const card = showRail
                    ? view.cards[visible.start - 1]
                    : view.cards.find((c) => c.id === view.selectedProject)
                  navigate((card ?? view.cards[0]!).id, event.currentTarget)
                }}
              >
                <ExpandIcon />
              </IconButton>
            )}
          </div>
        </header>
        {focused && selected && (
          <article className="surface-inset flex min-h-40 min-w-0 flex-col gap-3 p-4 dashboard-reader">
            <p
              key={selected.id}
              ref={reader}
              tabIndex={0}
              className="max-h-64 min-h-0 overflow-y-auto text-sm break-words whitespace-pre-wrap text-chat-foreground focus-ring-inset"
            >
              {selected.text}
            </p>
            <div className="flex min-h-control-xs items-center gap-2 text-muted-foreground">
              <RowButton className="flex-1 text-row" onClick={() => actions.open(selected.sessionId)}>
                <span className="truncate">{selected.title}</span>↗
              </RowButton>
              <span className="shrink-0 text-xs">{selected.time}</span>
              {overflow && (
                <Button
                  variant="ghost"
                  size="xs"
                  onClick={() => {
                    const node = reader.current!
                    node.scrollTop = overflow === 'end' ? 0 : node.scrollTop + Math.max(1, node.clientHeight - 24)
                  }}
                >
                  {overflow === 'end' ? (
                    <>
                      Back to top <ArrowUpIcon />
                    </>
                  ) : (
                    <>
                      Continue reading <ArrowDownIcon />
                    </>
                  )}
                </Button>
              )}
            </div>
          </article>
        )}
        {(view.layout === 'overview' || (focused && !selected)) && (
          <div
            ref={rail}
            aria-label="Recent projects"
            className={cn(
              '-mx-1.5 flex shrink-0 snap-x snap-mandatory overflow-x-auto motion-safe:scroll-smooth',
              focused && selected && 'hidden'
            )}
          >
            {view.cards.map((card) => (
              <div key={card.id} className="min-w-0 shrink-0 basis-full snap-start px-1.5 @xl:basis-1/2 @4xl:basis-1/3">
                <article className="surface-inset flex h-full min-h-40 flex-col gap-2 p-4">
                  <h2 className="flex items-center gap-2 text-label text-foreground">
                    <ProjectIcon className="text-muted-foreground" />
                    <span className="truncate">{card.name}</span>
                    <span className="ml-auto text-xs text-muted-foreground">{card.time}</span>
                  </h2>
                  <RowButton
                    aria-label={'Read full recap for ' + card.name}
                    className="flex-1 flex-col items-start gap-1 text-sm text-chat-foreground"
                    onClick={(event) => navigate(card.id, event.currentTarget)}
                  >
                    <span className="line-clamp-4 w-full break-words">{card.text}</span>
                    <span className="mt-auto flex items-center gap-1 text-xs font-medium text-muted-foreground">
                      Read &amp; ask <ArrowRightIcon className="size-3" />
                    </span>
                  </RowButton>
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
        )}
      </>
    )
  },
  (a, b) =>
    a.actions.open === b.actions.open &&
    a.actions.refresh === b.actions.refresh &&
    a.view.layout === b.view.layout &&
    a.view.selectedProject === b.view.selectedProject &&
    a.view.focusProject === b.view.focusProject &&
    a.view.date === b.view.date &&
    a.view.model === b.view.model &&
    a.view.busy === b.view.busy &&
    sameRows(a.view.cards, b.view.cards)
)
const DashboardSessions = memo(
  function Sessions({ view, actions, other }: Props & { other: boolean }) {
    const [filter, setFilter] = useState<(typeof filters)[number]>('All')
    const [limit, setLimit] = useState(50)
    const rows = other
      ? view.rows.filter((r) => r.group !== 'Needs you')
      : filter === 'All'
        ? view.rows
        : view.rows.filter((r) => r.group === filter)
    const title = other ? 'Other sessions' : 'Sessions'
    return (
      <section className="surface-inset flex min-w-0 flex-col gap-2 p-4" aria-label={title}>
        <header className="flex items-center justify-between">
          <h2 className="text-label text-foreground">{title}</h2>
          <span className="text-xs text-muted-foreground">{other ? rows.length : view.rows.length} total</span>
        </header>
        {!other && (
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
        )}
        <div
          key={filter}
          aria-label="Session list"
          role="region"
          className="relative -mx-2 h-0 min-h-52 flex-auto overflow-y-auto"
        >
          {rows.slice(0, limit).map((r) => (
            <RowButton key={r.id} className="items-start px-2 py-1.5" onClick={() => actions.open(r.id)}>
              <SessionStateIcon state={r.state} className="mt-0.5" />
              <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-xs text-muted-foreground">
                <span className="flex items-center gap-2">
                  <span className="flex-1 truncate text-row text-foreground">{r.title}</span>
                  {(other || filter === 'All') && <span className="shrink-0">{r.group}</span>}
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
  },
  (a, b) => a.other === b.other && a.actions.open === b.actions.open && sameRows(a.view.rows, b.view.rows)
)
export function Dashboard({ view, actions }: Props) {
  const focused = view.focusProject !== undefined
  const priorities = !focused && view.layout === 'priorities'
  const reading = !focused && view.layout === 'reading'
  const projectId = dashboardProject(
    view,
    view.cards.map((card) => card.id)
  )
  const selected = view.cards.find((card) => card.id === projectId)
  const sessions = <DashboardSessions view={view} actions={actions} other={priorities} />
  const usage = (
    <DashboardUsage usage={view.usage} history={view.history} usageError={view.usageError} retry={actions.retryUsage} />
  )
  return (
    <div
      data-slot="dashboard"
      className="@container relative flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto @min-[65rem]/panel:[[data-slot=app-panel]:has(>[data-slot=status-bar])_&]:mb-12"
    >
      <div
        className={cn(
          'mx-auto flex w-full flex-1 flex-col gap-3 p-4 @xl:p-6',
          focused ? 'min-h-0 max-w-3xl' : 'max-w-7xl'
        )}
      >
        <Recaps view={view} actions={actions} />
        <div
          className={cn(
            priorities || reading ? 'grid flex-1 grid-cols-1 gap-4' : 'contents',
            priorities && '@4xl:grid-cols-[1.45fr_1fr]',
            reading && '@4xl:grid-cols-2 @4xl:grid-rows-[auto_1fr]'
          )}
        >
          {reading && (
            <DashboardReading view={view} actions={actions} selected={selected} sessions={sessions} usage={usage} />
          )}
          {/* Keep the composer mounted across layouts, including a note being edited or an open target selector. */}
          <div
            className={cn(
              priorities && 'flex min-w-0 flex-col gap-4',
              reading && 'flex min-w-0 flex-col justify-end gap-3',
              !priorities && !reading && 'contents'
            )}
          >
            {priorities && <DashboardPriorities view={view} actions={actions} selected={selected} />}
            {reading && selected && !view.turns.length && !view.target && (
              <div className="my-auto hidden flex-col gap-3 px-4 @4xl:flex">
                <ProjectIcon className="size-5 text-muted-foreground" />
                <h2 className="text-title break-words">Ask about {selected.name}</h2>
                <p className="text-sm text-muted-foreground">
                  Use the recap and your notes, or name another project to bring it into the conversation.
                </p>
              </div>
            )}
            <DashboardChat view={view} actions={actions} project={selected} />
          </div>
          {!reading && (
            <div
              className={cn(
                priorities
                  ? 'flex min-w-0 flex-col gap-3 [&>section]:flex-1'
                  : 'grid flex-1 grid-cols-1 gap-3 @4xl:grid-cols-[1.1fr_1fr]',
                focused && 'hidden'
              )}
            >
              {sessions}
              {usage}
            </div>
          )}
        </div>
      </div>
    </div>
  )
}
