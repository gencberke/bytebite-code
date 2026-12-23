import { useState } from 'react'
import { ProjectIcon } from '@/components/session-list/project-icon'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/row-button'
import type { DashboardActions, DashboardCard, DashboardView } from './dashboard-view'

const waitingShown = 4

function EmptyProjects() {
  return (
    <p className="px-2 py-1 text-row text-muted-foreground">
      No project activity in the last 7 days. Ask about an older project by name.
    </p>
  )
}

/** Overview's column: the Sessions that wait for the user, then each recent Project in one line. */
export function DashboardOverview({
  view,
  actions,
  selected
}: {
  view: DashboardView
  actions: DashboardActions
  selected?: DashboardCard
}) {
  const [expanded, setExpanded] = useState(false)
  const waiting = [
    ...view.rows.filter((row) => row.group === 'Needs you'),
    ...view.rows.filter((row) => row.group === 'To review')
  ]
  const shown = expanded ? waiting : waiting.slice(0, waitingShown)
  return (
    <>
      <section aria-label="Waiting for you">
        <h2 className="px-2 pt-2 pb-1 text-label">Waiting for you {waiting.length || ''}</h2>
        {!waiting.length && <p className="px-2 py-1 text-row text-muted-foreground">Nothing is waiting.</p>}
        {shown.map((row) => (
          <RowButton key={row.id} className="items-start px-2 py-1.5" onClick={() => actions.open(row.id)}>
            <SessionStateIcon state={row.state} className="mt-0.5" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="flex items-baseline gap-2">
                <span className="flex-1 truncate text-row text-foreground">{row.title}</span>
                <span className="shrink-0 text-xs text-muted-foreground">{row.time}</span>
              </span>
              <span className="line-clamp-2 text-xs break-words text-muted-foreground">
                {row.preview && row.preview !== row.title ? row.preview : row.project}
              </span>
            </span>
          </RowButton>
        ))}
        {waiting.length > waitingShown && (
          <Button
            variant="ghost"
            size="sm"
            className="text-muted-foreground"
            aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}
          >
            {expanded ? 'Show less' : `Show ${waiting.length - waitingShown} more`}
          </Button>
        )}
      </section>
      <section aria-label="Projects">
        <h2 className="px-2 pt-2 pb-1 text-label">Projects</h2>
        {!view.cards.length && <EmptyProjects />}
        {view.cards.map((card) => (
          <RowButton
            key={card.id}
            current={card.id === selected?.id}
            aria-pressed={card.id === selected?.id}
            className="flex-col items-stretch gap-1 px-2 py-2"
            onClick={() => actions.selectProject(card.id === selected?.id ? undefined : card.id)}
          >
            <span className="flex items-center gap-2 text-row text-foreground">
              <ProjectIcon className="text-muted-foreground" />
              <span className="flex-1 truncate">{card.name}</span>
              <span className="text-xs text-muted-foreground">{card.time}</span>
            </span>
            <span className="truncate text-xs text-muted-foreground">{card.text}</span>
          </RowButton>
        ))}
      </section>
    </>
  )
}

/** Reading & chat's reader: one Project's full recap. */
export function DashboardReader({ card, open }: { card?: DashboardCard; open: (id: string) => void }) {
  if (!card) return <EmptyProjects />
  return (
    <article key={card.id} className="flex flex-col gap-4 px-4 py-4">
      <h2 className="text-title break-words">{card.title}</h2>
      <p className="text-reading break-words whitespace-pre-wrap text-chat-foreground">{card.text}</p>
      <RowButton className="text-row text-muted-foreground" onClick={() => open(card.sessionId)}>
        Open session ↗
      </RowButton>
    </article>
  )
}
