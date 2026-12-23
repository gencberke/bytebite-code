import { ProjectIcon } from '@/components/session-list/project-icon'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ArrowRotateCwIcon, GridIcon } from '@/components/ui/icons'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import { dashboardProject } from '@/lib/dashboard-layout'
import { DashboardChat } from './dashboard-chat'
import { DashboardOverview, DashboardReader } from './dashboard-projects'
import { DashboardSessions } from './dashboard-sessions'
import type { DashboardActions, DashboardCard, DashboardView } from './dashboard-view'
import { UsageGlance } from './usage-glance'

type Props = { view: DashboardView; actions: DashboardActions }

// A project picked in Overview can start outside the visible strip.
function revealProject(node: HTMLElement | null) {
  node?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
}

function DashboardHeader({ view, actions, selected }: Props & { selected?: DashboardCard }) {
  const changed = view.cards.filter((card) => card.stale).length
  return (
    <header className="flex h-bar shrink-0 items-center gap-1 px-4 text-muted-foreground">
      <h1 className="mr-2 shrink-0 text-label text-foreground">{view.date}</h1>
      <div className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto">
        {view.layout === 'reading' && (
          <div className="flex gap-1" role="group" aria-label="Recent projects">
            {view.cards.map((card) => (
              <Button
                key={card.id}
                ref={card.id === selected?.id ? revealProject : undefined}
                size="sm"
                variant="ghost"
                className="max-w-56 shrink-0 text-muted-foreground"
                aria-pressed={card.id === selected?.id}
                onClick={() => actions.selectProject(card.id)}
              >
                <ProjectIcon /> <span className="truncate">{card.name}</span>
              </Button>
            ))}
          </div>
        )}
      </div>
      {view.undo && (
        <Button size="sm" variant="ghost" onClick={actions.undo}>
          {view.undo}
        </Button>
      )}
      {(view.turns.length > 0 || view.opened.length > 0) && (
        <Button size="sm" variant="ghost" disabled={!!view.busy} onClick={actions.clear}>
          Clear chat
        </Button>
      )}
      <Popover>
        <PopoverTrigger asChild>
          <Button size="sm" variant="ghost" aria-label="Sessions">
            <GridIcon /> <span className="@max-2xl:hidden">Sessions</span>
          </Button>
        </PopoverTrigger>
        <PopoverContent align="end" className="w-96 p-0">
          <DashboardSessions rows={view.rows} open={actions.open} />
        </PopoverContent>
      </Popover>
      {changed > 0 && <span className="shrink-0 px-1 text-xs @max-2xl:hidden">{changed} to update</span>}
      <IconButton
        label="Refresh recap"
        tooltip={view.model ? 'Send recent session previews to the selected model' : 'Choose a Dashboard model first'}
        disabled={!view.cards.length || !view.model || !!view.busy}
        onClick={actions.refresh}
      >
        <ArrowRotateCwIcon />
      </IconButton>
    </header>
  )
}

/** The conversation takes the height with its composer at the foot. One panel beside it holds the context. */
export function Dashboard({ view, actions }: Props) {
  const reading = view.layout === 'reading'
  const projectId = dashboardProject(
    view,
    view.cards.map((card) => card.id)
  )
  const selected = view.cards.find((card) => card.id === projectId)
  return (
    <div
      data-slot="dashboard"
      className="@container relative flex min-h-0 min-w-0 flex-1 flex-col text-foreground @min-[65rem]/panel:[[data-slot=app-panel][data-has-panel-status-bar]_&]:mb-12 @min-[65rem]/panel:[[data-slot=app-panel]:has(>[data-slot=status-bar])_&]:mb-12"
    >
      <DashboardHeader view={view} actions={actions} selected={selected} />
      {/* In a narrow window the panel sits above the chat. Usage stays in view while the rest scrolls. */}
      <div className="flex min-h-0 flex-1 flex-col @3xl:flex-row">
        <aside
          aria-label={reading ? 'Reader' : 'Overview'}
          className={cn(
            'flex max-h-2/5 shrink-0 flex-col border-b @3xl:max-h-none @3xl:border-b-0',
            reading ? '@3xl:w-2/5 @3xl:border-r' : '@3xl:order-last @3xl:w-72 @3xl:border-l @4xl:w-80'
          )}
        >
          <div
            key={reading ? selected?.id : 'overview'}
            className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-2 focus-ring-inset"
            tabIndex={reading ? 0 : undefined}
          >
            {reading ? (
              <DashboardReader card={selected} open={actions.open} />
            ) : (
              <DashboardOverview view={view} actions={actions} selected={selected} />
            )}
          </div>
          <div className={cn('shrink-0 border-t py-3 @3xl:py-4', reading ? 'px-6' : 'px-4')}>
            <UsageGlance
              usage={view.usage}
              history={view.history}
              usageError={view.usageError}
              folded={!!view.usageFolded}
              retry={actions.retryUsage}
              onFold={actions.foldUsage}
            />
          </div>
        </aside>
        <DashboardChat view={view} actions={actions} project={selected} />
      </div>
    </div>
  )
}
