import { ProjectIcon } from '@/components/session-list/project-icon'
import { sessionStateLabel } from '@/components/session-list/session-list-view'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { ChevronRightMdIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import type { DashboardActions, DashboardCard, DashboardRow } from './dashboard-view'

function SessionLink({
  row,
  open,
  detailed
}: {
  row: DashboardRow
  open: DashboardActions['open']
  detailed?: boolean
}) {
  const reason = row.group === 'To review' ? row.group : sessionStateLabel[row.state]
  return (
    <RowButton className="items-start gap-2 px-2 py-1.5" onClick={() => open(row.id, row.environmentId)}>
      <SessionStateIcon state={row.state} className="mt-0.5" />
      <span className="flex min-w-0 flex-1 flex-col gap-1">
        <span className="flex items-baseline gap-2">
          <span className="truncate text-row">{row.title}</span>
          <span className="ml-auto shrink-0 text-xs text-muted-foreground">{reason}</span>
          {detailed && <span className="shrink-0 text-xs text-muted-foreground">{row.time}</span>}
        </span>
        {detailed && row.preview && row.preview !== row.title && (
          <span className="line-clamp-2 text-row break-words text-muted-foreground">{row.preview}</span>
        )}
      </span>
      <span aria-hidden className="text-muted-foreground">
        ↗
      </span>
    </RowButton>
  )
}

/** Use local activity until the first question. Browsing never requests a recap. */
export function DashboardBriefing({
  cards,
  reading,
  actions
}: {
  cards: DashboardCard[]
  reading?: DashboardCard
  actions: DashboardActions
}) {
  if (!cards.length)
    return (
      <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col justify-center gap-2 px-6">
        <h2 className="text-title">No recent projects</h2>
        <p className="text-row text-muted-foreground">
          Ask about an older project by name or open a session to continue.
        </p>
      </div>
    )
  return (
    <section
      key={reading?.id}
      aria-label={reading ? 'Project activity' : 'Recent work'}
      className="relative min-h-0 flex-1 overflow-y-auto overscroll-contain focus-ring-inset"
      tabIndex={0}
    >
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-4 px-4 py-4">
        <div className="flex items-baseline justify-between gap-2 px-2">
          <h2 className="truncate text-title">{reading ? reading.name : 'Recent work'}</h2>
          <span className="shrink-0 text-xs text-muted-foreground">{reading ? 'Latest sessions' : 'Last 7 days'}</span>
        </div>
        {reading ? (
          <div className="flex flex-col gap-2">
            {reading.sessions.slice(0, 5).map((row) => (
              <SessionLink key={`${row.environmentId ?? ''}:${row.id}`} row={row} open={actions.open} detailed />
            ))}
          </div>
        ) : (
          cards.map((card) => {
            const next =
              card.sessions.find((row) => row.group === 'Needs you') ??
              card.sessions.find((row) => row.group === 'To review') ??
              card.sessions[0]
            return (
              <article key={card.id} className="flex flex-col gap-1">
                <RowButton
                  className="flex-col items-stretch gap-2 px-2 py-2"
                  aria-label={`View recap for ${card.name}`}
                  onClick={() => actions.selectProject(card.id)}
                >
                  <span className="flex items-center gap-2">
                    <ProjectIcon className="text-muted-foreground" />
                    <span className="truncate text-label">{card.name}</span>
                    <span className="ml-auto shrink-0 text-xs text-muted-foreground">
                      {card.stale ? 'Latest session · ' : ''}
                      {card.time}
                    </span>
                    <ChevronRightMdIcon className="size-4 shrink-0 text-muted-foreground" />
                  </span>
                  <span className="line-clamp-3 text-reading break-words text-chat-foreground">
                    {card.stale && card.sessions[0] ? card.sessions[0].preview || card.title : card.text}
                  </span>
                </RowButton>
                {next && <SessionLink row={next} open={actions.open} />}
              </article>
            )
          })
        )}
      </div>
    </section>
  )
}
