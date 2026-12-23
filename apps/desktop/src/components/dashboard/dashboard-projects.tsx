import { ProjectIcon } from '@/components/session-list/project-icon'
import { RowButton } from '@/components/ui/row-button'
import type { DashboardActions, DashboardCard, DashboardView } from './dashboard-view'

function activity({ sessions }: DashboardCard) {
  const waiting = sessions.filter((row) => row.group === 'Needs you' || row.group === 'To review').length
  const working = sessions.filter((row) => row.group === 'Working').length
  return [
    sessions.length === 1 ? '1 session' : `${sessions.length} sessions`,
    waiting && `${waiting} waiting`,
    working && `${working} working`
  ]
    .filter(Boolean)
    .join(' · ')
}

function EmptyProjects() {
  return (
    <p className="px-2 py-1 text-row text-muted-foreground">
      No project activity in the last 7 days. Ask about an older project by name.
    </p>
  )
}

/** Open the full recap in the conversation without leaving the project list. */
export function DashboardOverview({
  view,
  actions,
  selected
}: {
  view: DashboardView
  actions: DashboardActions
  selected?: DashboardCard
}) {
  return (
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
          <span className="truncate text-xs text-muted-foreground">{activity(card)}</span>
        </RowButton>
      ))}
    </section>
  )
}

/** Reading & chat's reader: one Project's full recap. */
export function DashboardReader({ card, open }: { card?: DashboardCard; open: (id: string) => void }) {
  if (!card) return <EmptyProjects />
  return (
    <article key={card.id} className="flex flex-col gap-4 px-4 py-4">
      <h2 className="text-title break-words">{card.title}</h2>
      {card.stale && (
        <span className="text-xs text-muted-foreground">
          {card.hasRecap ? 'Earlier recap · New activity' : 'Latest session preview'}
        </span>
      )}
      <p className="text-reading break-words whitespace-pre-wrap text-chat-foreground">{card.text}</p>
      <RowButton className="text-row text-muted-foreground" onClick={() => open(card.sessionId)}>
        Open session ↗
      </RowButton>
    </article>
  )
}
