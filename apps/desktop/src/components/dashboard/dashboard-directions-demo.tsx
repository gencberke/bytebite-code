// GEN-356 · provisional comparisons. All actions stay inside the sample.
import { useState } from 'react'
import { cn } from '@/lib/class-names'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/row-button'
import { ArrowRightIcon, BarChartIcon, BookOpenIcon, ChevronDownMdIcon, GridIcon } from '@/components/ui/icons'
import { ProjectIcon } from '@/components/session-list/project-icon'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { Dashboard, DashboardSessions } from './dashboard'
import { SettingsPage } from '@/components/settings/settings-page'
import { DashboardSettings } from './dashboard-settings'
import { DashboardChat } from './dashboard-chat'
import { DashboardUsage } from './dashboard-usage'
import { sampleActions, directionSample as sample, sampleTurn, recaps } from './dashboard-samples'
import type { DashboardActions, DashboardRow, DashboardView } from './dashboard-view'

export type Direction = 'overview' | 'priorities' | 'reading'
type Props = { view: DashboardView; actions: DashboardActions }

const { cards, rows } = sample
function Status({ row }: { row: Pick<DashboardRow, 'state' | 'group'> }) {
  const approval = row.state === 'needs-approval'
  const blocked = row.state === 'error'
  return (
    <span
      className={cn(
        'inline-flex shrink-0 items-center gap-1.5 text-xs',
        approval ? 'text-agent-question-text' : blocked ? 'text-destructive' : 'text-muted-foreground'
      )}
    >
      <SessionStateIcon state={row.state} />
      {approval ? 'Needs approval' : blocked ? 'Blocked' : row.group}
    </span>
  )
}

function Priorities({ view, actions }: Props) {
  return (
    <div className="grid shrink-0 gap-4 @4xl:min-h-0 @4xl:flex-1 @4xl:grid-cols-[1.45fr_1fr]">
      <div className="flex min-h-0 min-w-0 flex-col gap-4">
        <div
          className="min-h-52 overflow-y-auto focus-ring-inset @4xl:flex-1"
          role="region"
          aria-label="Priorities and recaps"
          tabIndex={0}
        >
          <h2 className="mb-2 text-label">Needs you</h2>
          <div className="grid gap-2 @xl:grid-cols-2">
            {rows
              .filter((row) => row.group === 'Needs you')
              .map((row) => (
                <RowButton
                  key={row.id}
                  onClick={() => actions.open(row.id)}
                  className={cn(
                    'items-start gap-2 rounded-lg p-3',
                    row.state === 'error' ? 'bg-destructive/5' : 'bg-status-warning-background'
                  )}
                >
                  <SessionStateIcon state={row.state} className="mt-0.5" />
                  <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span className="text-label">{row.project}</span>
                    <span className="text-row text-chat-foreground">{row.preview}</span>
                  </span>
                  <ArrowRightIcon className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
                </RowButton>
              ))}
          </div>
          <h2 className="mt-6 mb-1 text-label">Project recaps</h2>
          {cards.map((card) => {
            const expanded = view.focusProject === card.id
            return (
              <RowButton
                key={card.id}
                className="flex-col items-stretch gap-1.5 py-3"
                aria-expanded={expanded}
                onClick={() => actions.setFocus(expanded ? undefined : card.id)}
              >
                <span className="flex items-center gap-2 text-row font-medium">
                  <ProjectIcon open={expanded} className="text-muted-foreground" />
                  {card.name}
                  <span className="ml-auto text-xs font-normal text-muted-foreground">{card.time}</span>
                  <ChevronDownMdIcon className={cn('size-4 text-muted-foreground', expanded && 'rotate-180')} />
                </span>
                {(expanded || !view.focusProject) && (
                  <span
                    className={cn(
                      'pl-6 text-sm whitespace-pre-wrap text-chat-foreground',
                      !expanded && (view.turns.length ? 'line-clamp-1' : 'line-clamp-2')
                    )}
                  >
                    {expanded ? card.text : card.text.split('\n')[0]}
                  </span>
                )}
              </RowButton>
            )
          })}
        </div>
        <DashboardChat view={view} actions={actions} />
      </div>
      <div className="flex min-h-0 min-w-0 flex-col gap-3 [&>section]:flex-1">
        <section className="surface-inset flex min-h-52 min-w-0 flex-col gap-2 p-4">
          <h2 className="text-label">Other sessions</h2>
          <div className="relative -mx-2 overflow-y-auto">
            {rows
              .filter((row) => row.group !== 'Needs you')
              .map((row) => (
                <RowButton key={row.id} onClick={() => actions.open(row.id)} className="items-start px-2 py-2">
                  <SessionStateIcon state={row.state} className="mt-0.5" />
                  <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span className="truncate text-row">{row.title}</span>
                    <span className="truncate text-xs text-muted-foreground">
                      {row.project} · {row.group}
                    </span>
                  </span>
                  <span className="text-xs text-muted-foreground">{row.time}</span>
                </RowButton>
              ))}
          </div>
        </section>
        <DashboardUsage usage={view.usage} history={view.history} retry={actions.retryUsage} />
      </div>
    </div>
  )
}

function Reading({ view, actions }: Props) {
  const [panel, setPanel] = useState<'Recap' | 'Sessions' | 'Usage'>('Recap')
  const project = recaps.find((r) => r.project === view.focusProject) ?? recaps[0]!
  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        {cards.map((card) => (
          <Button
            key={card.id}
            variant="ghost"
            size="sm"
            aria-pressed={card.name === project.project}
            className="text-muted-foreground"
            onClick={() => {
              actions.setFocus(card.id)
              setPanel('Recap')
            }}
          >
            <ProjectIcon />
            {card.name}
          </Button>
        ))}
        <span className="ml-auto text-xs text-muted-foreground">One chat across projects</span>
      </div>
      <div className="grid shrink-0 gap-4 @4xl:min-h-0 @4xl:flex-1 @4xl:grid-cols-2">
        <div className="flex min-h-0 min-w-0 flex-col gap-3 [&>section]:flex-1">
          {panel === 'Recap' ? (
            <article
              key={project.project}
              className="surface-inset flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-6"
              tabIndex={0}
            >
              <header className="flex items-center justify-between gap-2">
                <Status row={project} />
                <span className="text-xs text-muted-foreground">{project.time} ago</span>
              </header>
              <h2 className="text-title">{project.title}</h2>
              <p className="text-reading whitespace-pre-wrap text-chat-foreground">{project.text}</p>
              <RowButton
                className="mt-auto gap-2 text-row text-muted-foreground"
                onClick={() => actions.open(project.project)}
              >
                Open session ↗
              </RowButton>
            </article>
          ) : panel === 'Sessions' ? (
            <DashboardSessions view={view} actions={actions} />
          ) : (
            <DashboardUsage usage={view.usage} history={view.history} retry={actions.retryUsage} />
          )}
          <div className="flex flex-wrap gap-1">
            {(['Recap', 'Sessions', 'Usage'] as const).map((label, i) => {
              const Icon = [BookOpenIcon, GridIcon, BarChartIcon][i]!
              return (
                <Button
                  key={label}
                  size="sm"
                  variant="ghost"
                  className="text-muted-foreground"
                  aria-pressed={panel === label}
                  onClick={() => setPanel(label)}
                >
                  <Icon />
                  {label}
                </Button>
              )
            })}
          </div>
        </div>
        <div className="flex min-h-0 min-w-0 flex-col justify-end gap-3 @4xl:[&:has([role=log])>section]:min-h-0 @4xl:[&:has([role=log])>section]:flex-1 @4xl:[&_[role=log]]:max-h-none @4xl:[&_[role=log]]:flex-1">
          {!view.turns.length && (
            <div className="my-auto flex flex-col gap-3 px-4">
              <ProjectIcon className="size-5 text-muted-foreground" />
              <h2 className="text-title">Ask about {project.project}</h2>
              <p className="text-sm text-muted-foreground">
                Use the recap and your notes, or name another project to bring it into the conversation.
              </p>
            </div>
          )}
          <DashboardChat view={{ ...view, focusProject: project.project }} actions={actions} />
        </div>
      </div>
    </>
  )
}

export function DashboardStudy({
  direction,
  withReply = false,
  onCloseSettings
}: {
  direction: Direction
  withReply?: boolean
  onCloseSettings?: () => void
}) {
  const [minutes, setMinutes] = useState(0)
  const [shared, setView] = useState<DashboardView>(() => ({ ...sample, turns: withReply ? [sampleTurn] : [] }))
  const [focus, setFocus] = useState<Partial<Record<Direction, string>>>({})
  const view = { ...shared, focusProject: focus[direction] }
  const [message, setMessage] = useState('')
  const update = (change: Partial<DashboardView>) => {
    setView((current) => ({ ...current, ...change }))
    setMessage('')
  }
  const actions: DashboardActions = {
    ...sampleActions,
    update,
    open: (id) => {
      const row = rows.find((r) => r.id === id)
      setMessage(row ? row.title + ' · ' + row.preview : '')
    },
    setFocus: (project) => {
      setMessage('')
      setFocus((current) => ({ ...current, [direction]: project }))
    },
    setEffort: (effort) => update({ effort }),
    clear: () => update({ turns: [], prompt: '' }),
    refresh: () => setMessage('Sample recaps are up to date.'),
    ask: (question) => {
      const selected = recaps.find((r) => r.project === view.focusProject) ?? recaps[0]!
      const answer =
        question === sampleTurn.question
          ? sampleTurn.answer
          : question === sample.suggestions[1]
            ? recaps[2]!.text
            : question === sample.suggestions[2]
              ? recaps[1]!.text
              : selected.text.split('\n\n').at(-1)!
      update({ turns: [...view.turns, { question, answer }], prompt: question === view.prompt ? '' : view.prompt })
    },
    addNote: (note) => {
      update({ notes: [...view.notes, note] })
      return true
    },
    removeNote: (note) => update({ notes: view.notes.filter((value) => value !== note) }),
    write: (direct) => (direct ? setMessage('Preview only. No message was sent.') : update({ draft: view.prompt })),
    send: () => setMessage('Preview only. No message was sent.')
  }
  if (onCloseSettings) {
    return (
      <SettingsPage pageId="dashboard" pages={['dashboard']} onPageChange={() => {}} onClose={onCloseSettings}>
        <DashboardSettings view={view} actions={actions} minutes={minutes} onChange={setMinutes} />
      </SettingsPage>
    )
  }
  return (
    <div className="surface-panel @container relative flex h-full min-h-0 w-full flex-col overflow-hidden text-foreground">
      {direction === 'overview' ? (
        <Dashboard view={view} actions={actions} />
      ) : (
        <div className="relative flex flex-1 flex-col gap-4 overflow-y-auto p-4 @4xl:min-h-0 @4xl:p-6">
          <header className="flex shrink-0 flex-wrap items-center justify-between gap-2">
            <h1 className="text-title">{view.date}</h1>
            <span className="text-xs text-muted-foreground">Recap · Last 7 days</span>
          </header>
          {direction === 'priorities' ? (
            <Priorities view={view} actions={actions} />
          ) : (
            <Reading view={view} actions={actions} />
          )}
        </div>
      )}
      {message && (
        <Button
          className="absolute inset-x-4 bottom-4 mx-auto h-auto max-w-full whitespace-normal"
          onClick={() => setMessage('')}
        >
          {message} ×
        </Button>
      )}
    </div>
  )
}
