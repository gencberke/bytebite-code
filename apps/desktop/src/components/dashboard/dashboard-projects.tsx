import { useState, type ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/row-button'
import { ArrowRightIcon, BarChartIcon, BookOpenIcon, ChevronDownMdIcon, GridIcon } from '@/components/ui/icons'
import { ProjectIcon } from '@/components/session-list/project-icon'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { sessionStateLabel } from '@/components/session-list/session-list-view'
import type { DashboardActions, DashboardView, DashboardCard } from './dashboard-view'

type Props = { view: DashboardView; actions: DashboardActions; selected?: DashboardCard }

// A project picked in another layout can start outside the visible list.
function revealProject(node: HTMLElement | null) {
  node?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
}

function EmptyProjects() {
  return (
    <p className="p-4 text-row text-muted-foreground">
      No project activity in the last 7 days. Ask about an older project by name.
    </p>
  )
}

export function DashboardPriorities({ view, actions, selected }: Props) {
  const attention = view.rows.filter((row) => row.group === 'Needs you')
  const [limit, setLimit] = useState(6)
  return (
    <div
      className="relative min-h-52 max-h-96 overflow-y-auto focus-ring-inset @4xl:h-0 @4xl:max-h-none @4xl:flex-auto"
      role="region"
      aria-label="Priorities and recaps"
      tabIndex={0}
    >
      <h2 className="mb-2 text-label">Needs you</h2>
      {!attention.length && <p className="text-row text-muted-foreground">No sessions need your attention.</p>}
      <div className="grid gap-2 @xl:grid-cols-2">
        {attention.slice(0, limit).map((row) => (
          <RowButton
            key={row.id}
            onClick={() => actions.open(row.id)}
            className={cn(
              'items-start gap-2 rounded-lg p-3',
              row.state === 'error' || row.state === 'failed' ? 'bg-destructive/5' : 'bg-status-warning-background'
            )}
          >
            <SessionStateIcon state={row.state} className="mt-0.5" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              {row.project && <span className="truncate text-xs text-muted-foreground">{row.project}</span>}
              <span className="line-clamp-2 break-words text-label">{row.title}</span>
              {row.preview && row.preview !== row.title && (
                <span className="line-clamp-2 break-words text-row text-chat-foreground">{row.preview}</span>
              )}
            </span>
            <ArrowRightIcon className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
          </RowButton>
        ))}
      </div>
      {attention.length > limit && (
        <Button variant="ghost" size="sm" onClick={() => setLimit(limit + 12)}>
          Show more ({attention.length - limit})
        </Button>
      )}
      <h2 className="mt-6 mb-1 text-label">Project recaps</h2>
      {!view.cards.length && <EmptyProjects />}
      {view.cards.map((card) => {
        const expanded = selected?.id === card.id
        return (
          <article key={card.id} ref={expanded ? revealProject : undefined} className="py-2">
            <RowButton
              className="flex-col items-stretch gap-1.5 py-1"
              aria-expanded={expanded}
              onClick={() => actions.selectProject(expanded ? undefined : card.id)}
            >
              <span className="flex items-center gap-2 text-row font-medium">
                <ProjectIcon open={expanded} className="shrink-0 text-muted-foreground" />
                <span className="truncate">{card.name}</span>
                <span className="ml-auto shrink-0 text-xs font-normal text-muted-foreground">{card.time}</span>
                <ChevronDownMdIcon className={cn('size-4 shrink-0 text-muted-foreground', expanded && 'rotate-180')} />
              </span>
              {!selected && (
                <span
                  className={cn(
                    'pl-6 text-sm break-words text-chat-foreground',
                    view.turns.length ? 'line-clamp-1' : 'line-clamp-2'
                  )}
                >
                  {card.text.split('\n')[0]}
                </span>
              )}
            </RowButton>
            {expanded && (
              <div className="flex flex-col gap-2 pl-6">
                <p className="text-sm whitespace-pre-wrap break-words text-chat-foreground">{card.text}</p>
                <RowButton className="text-row text-muted-foreground" onClick={() => actions.open(card.sessionId)}>
                  <span className="truncate">{card.title}</span> ↗
                </RowButton>
              </div>
            )}
          </article>
        )
      })}
    </div>
  )
}

const panels = [
  { label: 'Recap', icon: BookOpenIcon },
  { label: 'Sessions', icon: GridIcon },
  { label: 'Usage', icon: BarChartIcon }
] as const

export function DashboardReading({
  view,
  actions,
  selected,
  sessions,
  usage
}: Props & { sessions: ReactNode; usage: ReactNode }) {
  const [panel, setPanel] = useState<(typeof panels)[number]['label']>('Recap')
  const row = selected && view.rows.find((r) => r.id === selected.sessionId)
  return (
    <>
      <div className="flex min-w-0 items-center gap-2 @4xl:col-span-2">
        <div className="flex min-w-0 gap-2 overflow-x-auto" role="group" aria-label="Recent projects">
          {view.cards.map((card) => (
            <Button
              key={card.id}
              variant="ghost"
              size="sm"
              aria-pressed={card.id === selected?.id}
              ref={card.id === selected?.id ? revealProject : undefined}
              className="max-w-56 shrink-0 text-muted-foreground"
              onClick={() => {
                actions.selectProject(card.id)
                setPanel('Recap')
              }}
            >
              <ProjectIcon />
              <span className="truncate">{card.name}</span>
            </Button>
          ))}
        </div>
        <span className="ml-auto shrink-0 text-xs text-muted-foreground @max-xl:hidden">One chat across projects</span>
      </div>
      <div className="flex min-w-0 flex-col gap-3 [&>section]:flex-1">
        {panel === 'Recap' ? (
          selected ? (
            <article
              key={selected.id}
              className="surface-inset relative flex min-h-52 max-h-96 flex-col gap-4 overflow-y-auto p-6 focus-ring-inset @4xl:h-0 @4xl:max-h-none @4xl:flex-auto"
              tabIndex={0}
            >
              <header className="flex items-center justify-between gap-2 text-xs text-muted-foreground">
                {row && (
                  <span className="flex items-center gap-1.5">
                    <SessionStateIcon state={row.state} />
                    {row.group === 'Needs you' ? sessionStateLabel[row.state] : row.group}
                  </span>
                )}
                <span>{selected.time}</span>
              </header>
              <h2 className="text-title break-words">{selected.title}</h2>
              <p className="text-reading whitespace-pre-wrap break-words text-chat-foreground">{selected.text}</p>
              <RowButton
                className="mt-auto gap-2 text-row text-muted-foreground"
                onClick={() => actions.open(selected.sessionId)}
              >
                Open session ↗
              </RowButton>
            </article>
          ) : (
            <EmptyProjects />
          )
        ) : panel === 'Sessions' ? (
          sessions
        ) : (
          usage
        )}
        <div className="flex flex-wrap gap-1" role="group" aria-label="Reading panel">
          {panels.map(({ label, icon: Icon }) => (
            <Button
              key={label}
              size="sm"
              variant="ghost"
              className="text-muted-foreground"
              aria-pressed={panel === label}
              onClick={() => setPanel(label)}
            >
              <Icon /> {label}
            </Button>
          ))}
        </div>
      </div>
    </>
  )
}
