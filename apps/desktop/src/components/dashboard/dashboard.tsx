import { useRef, type CSSProperties, type ReactNode } from 'react'
import { PanelResizeHandle } from '@/components/app-shell/panel-resize-handle'
import { panelLimit, useElementWidth } from '@/components/app-shell/panel-sizing'
import { WindowControlsRoom } from '@/components/app-shell/window-controls'
import { usePanelWidth } from '@/components/app-shell/window-layout'
import { ProjectIcon } from '@/components/session-list/project-icon'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ArrowLeftIcon, ArrowRotateCwIcon } from '@/components/ui/icons'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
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
    <header
      data-tauri-drag-region
      className="flex h-bar shrink-0 select-none items-center gap-1 px-4 text-muted-foreground"
    >
      <h1 className="mr-2 shrink-0 text-label text-foreground">{view.date}</h1>
      <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-1 self-stretch overflow-x-auto">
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
      {view.turns.length > 0 ? (
        <Tooltip>
          <TooltipTrigger asChild>
            <Button size="sm" variant="ghost" disabled={!!view.busy} onClick={actions.clear}>
              Clear chat
            </Button>
          </TooltipTrigger>
          <TooltipContent>Clear the conversation and unsent question. Keep notes, recaps and sessions.</TooltipContent>
        </Tooltip>
      ) : view.layout === 'overview' && selected && !view.asking ? (
        <Button size="sm" variant="ghost" onClick={() => actions.selectProject()}>
          <ArrowLeftIcon /> Overview
        </Button>
      ) : null}

      {changed > 0 && (
        <span className="shrink-0 px-1 text-xs @max-2xl:hidden">
          {changed} {changed === 1 ? 'recap' : 'recaps'} to update
        </span>
      )}
      <IconButton
        label="Refresh recap"
        tooltip={view.model ? 'Send recent session previews to the selected model' : 'Choose a Dashboard model first'}
        disabled={!view.cards.length || !view.model || !!view.busy}
        onClick={actions.refresh}
      >
        <ArrowRotateCwIcon />
      </IconButton>
      <WindowControlsRoom />
    </header>
  )
}

const panel = { min: 288, max: 640 }
const chatMin = 416

/** The conversation takes the height with its composer at the foot. One panel beside it holds the context. */
export function Dashboard({
  view,
  actions,
  notice,
  rememberLayout = false
}: Props & {
  /** An action that failed while the Dashboard shows, such as a sidebar rename. */
  notice?: ReactNode
  rememberLayout?: boolean
}) {
  const container = useRef<HTMLDivElement>(null)
  const available = useElementWidth(container)
  const overviewWidth = usePanelWidth('dashboard.overview', { ...panel, initial: 320 }, rememberLayout)
  const readingWidth = usePanelWidth('dashboard.reading', { ...panel, initial: 400 }, rememberLayout)
  const reading = view.layout === 'reading'
  const [preferred, setWidth] = reading ? readingWidth : overviewWidth
  const max = panelLimit(panel, (available ?? Infinity) - chatMin)
  const width = Math.min(preferred, max)
  const projectId = dashboardProject(
    view,
    view.cards.map((card) => card.id)
  )
  const selected = view.cards.find((card) => card.id === projectId)
  return (
    <div
      ref={container}
      data-slot="dashboard"
      className="@container relative flex min-h-0 min-w-0 flex-1 flex-col text-foreground @min-[65rem]/panel:[[data-slot=app-panel][data-has-panel-status-bar]_&]:mb-12 @min-[65rem]/panel:[[data-slot=app-panel]:has(>[data-slot=status-bar])_&]:mb-12"
    >
      <DashboardHeader view={view} actions={actions} selected={selected} />
      {notice ? <div className="shrink-0 px-4 pb-3">{notice}</div> : null}
      <div className="flex min-h-0 flex-1 flex-col @3xl:flex-row">
        <aside
          aria-label={reading ? 'Reader' : 'Overview'}
          style={{ '--dashboard-width': width + 'px' } as CSSProperties}
          className={cn(
            'relative flex h-2/5 min-h-0 shrink-0 flex-col border-b @3xl:h-auto @3xl:w-(--dashboard-width) @3xl:border-b-0',
            reading ? '@3xl:border-r' : '@3xl:order-last @3xl:border-l'
          )}
        >
          <div className="hidden @3xl:block">
            <PanelResizeHandle
              label="Resize Dashboard panel"
              edge={reading ? 'right' : 'left'}
              width={width}
              min={panel.min}
              max={max}
              onWidthChange={setWidth}
            />
          </div>
          {/* When stacked above chat, give both lists the full height above Usage. */}
          <div className="flex min-h-0 flex-1 @3xl:flex-col">
            <div
              key={reading ? selected?.id : 'overview'}
              className={cn(
                'min-h-0 min-w-0 flex-1 overflow-y-auto overscroll-contain p-2 focus-ring-inset',
                reading ? '@3xl:flex-3' : '@3xl:max-h-9/20 @3xl:flex-none'
              )}
              tabIndex={reading ? 0 : undefined}
            >
              {reading ? (
                <DashboardReader card={selected} open={actions.open} />
              ) : (
                <DashboardOverview view={view} actions={actions} selected={selected} />
              )}
            </div>
            <DashboardSessions rows={view.rows} open={actions.open} />
          </div>
          <div className="max-h-1/2 shrink-0 overflow-y-auto overscroll-contain border-t px-4 py-3 @3xl:max-h-2/5 @3xl:py-4">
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
