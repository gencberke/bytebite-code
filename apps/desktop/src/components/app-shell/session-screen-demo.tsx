// The session screen assembled from the composites, with fixed data. It checks how the pieces
// sit together; wiring to the engine belongs to the screen layer.
import { createContext, useContext, useState, type ReactNode } from 'react'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { inspector } from '@/components/session-inspector/session-inspector-samples'
import { ComposerDemo, type ComposerDemoProps } from '@/components/composer/composer-demo'
import { ActivityGroupingSample } from '@/components/session-list/sidebar-samples'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionView } from '@/components/session-view/session-view'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { ReasoningRow } from '@/components/session-timeline/reasoning-row'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import {
  answer,
  bars,
  interimReply,
  longPrompt,
  prompt,
  reasoning,
  richAnswer,
  settledRun
} from '@/components/session-timeline/timeline-samples'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { TurnChangesLine } from '@/components/session-timeline/turn-changes-line'
import { UserMessage } from '@/components/session-timeline/user-message'
import { PanelTabsDemo } from '@/components/side-panel/panel-tabs-demo'
import { showNewPanelTab, showPanelTool } from '@/components/side-panel/side-panels'
import { useSidePanel } from '@/components/side-panel/use-side-panel'
import { ComposeEditSquareIcon } from '@/components/ui/icons'
import desktopBackdrop from '@/fixtures/assets/desktop-backdrop.svg'
import { useShortcuts } from '@/lib/use-shortcuts'
import { AppShell } from './app-shell'
import { NavigationButtons } from './navigation-buttons'
import { SidebarContent } from './sidebar-content'
import { SidebarNavButton } from './sidebar-nav-button'
import { SidebarSearchButton } from './sidebar-search-button'
import { defaultActivityGrouping } from '@/lib/activity-grouping'
import { SidebarViewToggle, type SidebarView } from './sidebar-view-toggle'
import { ActivityDeviceFilter } from './activity-device-filter'
import type { ActivityFilters } from '@/lib/activity-filters'
import { SessionTabsDemo } from '@/components/session-tabs/session-tabs-demo'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'

export const CompactPreview = createContext(false)

type ScreenProps = {
  /** Projects view; the view toggle switches to an Activity view sample. */
  sidebar: ReactNode
  shellPanel?: boolean
  statusPreview?: ReactNode
  panelPreview?: ReactNode
  actionsPreview?: ReactNode
  composerPreview?: ReactNode
  view?: SidebarView
  collapsed?: boolean
  defaultSidebarPeek?: boolean
  newSessionOpen?: boolean
  /** The Settings page, open in its tab over the Session. */
  settings?: ReactNode
  /** The side panel open on its tool list or on Changes. */
  sidePanel?: 'tools' | 'changes'
  /** Bind ⌘B and ⌘⇧D on this screen. Only one screen on the page takes the keys. */
  shortcuts?: boolean
  /** The window's transparency (D-59). In the browser a blurred desktop picture stands in for the material. */
  translucent?: boolean
} & (
  | { timeline: ReactNode; dock?: ReactNode; composer: ComposerDemoProps; center?: never }
  | { center: ReactNode; timeline?: never; dock?: never; composer?: never }
)

const filterOptions = {
  environment: [
    { id: 'local', label: 'MacBook', laptop: true },
    { id: 'office', label: 'Windows' }
  ],
  project: ['bytebite-code', 'ledger-api', 'thesis-notes'].map((id) => ({ id, label: id })),
  provider: ['Claude Code', 'Codex'].map((id) => ({ id, label: id }))
}

export function SessionScreen({
  sidebar,
  shellPanel,
  statusPreview,
  panelPreview,
  actionsPreview,
  composerPreview,
  view: initialView = 'projects',
  timeline,
  dock,
  composer,
  center,
  collapsed = false,
  defaultSidebarPeek,
  newSessionOpen = false,
  settings,
  sidePanel: initialPanel,
  shortcuts = false,
  translucent = false
}: ScreenProps) {
  const compact = useContext(CompactPreview)
  const [sidebarCollapsed, setSidebarCollapsed] = useState(collapsed || (compact && !statusPreview))
  const [view, setView] = useState(initialView)
  const [activityGrouping, setActivityGrouping] = useState(defaultActivityGrouping)
  const [filters, setFilters] = useState<ActivityFilters>({})
  const panel = useSidePanel('fixture', {
    initial:
      initialPanel === 'changes'
        ? showPanelTool({}, 'fixture', 'changes')
        : initialPanel
          ? showNewPanelTab({}, 'fixture')
          : {}
  })
  // A Turn's changes line opens Changes, which shows the workspace's current changes (D-43).
  const openTurnChanges = () => panel.showTool('changes')
  useShortcuts(
    {
      'toggle-sidebar': () => setSidebarCollapsed((value) => !value),
      'toggle-changes': () => panel.toggleTool('changes')
    },
    shortcuts
  )

  return (
    // ui-check-ignore box: the fixture window edge separates the simulated desktop from the gallery
    <div className="relative flex h-200 overflow-hidden rounded-md border">
      {/* The browser has no window material: a blurred desktop stands in for it. */}
      {translucent ? (
        <img
          src={desktopBackdrop}
          alt=""
          aria-hidden="true"
          className="absolute inset-0 size-full scale-110 object-cover blur-2xl"
        />
      ) : null}
      <AppShell
        className={compact ? 'relative min-w-0 flex-1 [&>header>span[aria-hidden]]:hidden' : 'relative min-w-0 flex-1'}
        sidebarCollapsed={sidebarCollapsed}
        defaultSidebarPeek={defaultSidebarPeek}
        onSidebarCollapsedChange={setSidebarCollapsed}
        translucent={translucent}
        navigation={
          compact && shellPanel && panelPreview ? undefined : (
            <NavigationButtons canGoBack canGoForward={false} onBack={() => undefined} onForward={() => undefined} />
          )
        }
        sidebar={
          <SidebarContent
            actions={<SidebarSearchButton />}
            filter={
              <SidebarViewToggle
                view={view}
                onViewChange={setView}
                settings={{
                  grouping: activityGrouping,
                  onGroupingChange: setActivityGrouping,
                  filters,
                  options: filterOptions,
                  onFiltersChange: setFilters
                }}
                onAddProject={() => undefined}
              >
                {view === 'activity' && (
                  <ActivityDeviceFilter filters={filters} devices={filterOptions.environment} onChange={setFilters} />
                )}
              </SidebarViewToggle>
            }
            nav={
              <SidebarNavButton
                icon={ComposeEditSquareIcon}
                label="New session"
                shortcut="new-session"
                current={newSessionOpen}
                onSelect={() => undefined}
              />
            }
          >
            {view === 'activity' ? <ActivityGroupingSample grouping={activityGrouping} /> : sidebar}
          </SidebarContent>
        }
        tabs={center && !newSessionOpen ? undefined : <SessionTabsDemo draft={newSessionOpen} />}
        cover={settings ? { tabs: <SessionTabsDemo settings />, page: settings } : undefined}
        titlebarActions={
          center
            ? undefined
            : (actionsPreview ?? (
                // As the app: the Session's actions live on its tab's "···" (owner, 2026-11-20), and the
                // main frame's top row holds the Session details and the side panel. Fork is planned (GEN-67).
                <SessionActions
                  inspector={
                    <SessionInspector
                      view={inspector}
                      onOpenChanges={openTurnChanges}
                      onShowTask={() => undefined}
                      onStopTask={() => undefined}
                    />
                  }
                  sidePanelOpen={panel.open}
                  onSidePanelOpenChange={panel.toggle}
                />
              ))
        }
        rightPanel={
          shellPanel
            ? undefined
            : (panelPreview ??
              (!panel.open || center ? undefined : (
                // As the app: one header bar of tabs over Changes, Files and opened files (GEN-253).
                <PanelTabsDemo
                  key={panel.activeTabId}
                  tabs={panel.activeTabId === 'changes' ? undefined : []}
                  current={panel.activeTabId === 'changes' ? 'changes' : undefined}
                  onClosePanel={panel.close}
                />
              )))
        }
        statusBar={statusPreview ?? <StatusBarDemo />}
      >
        <OpenTurnChanges.Provider value={openTurnChanges}>
          {center ?? (
            <SessionView timeline={timeline} dock={dock} composer={composerPreview ?? <ComposerDemo {...composer} />} />
          )}
        </OpenTurnChanges.Provider>
      </AppShell>
      {shellPanel && panelPreview ? (
        <aside
          aria-label="Workspace"
          data-translucent={translucent || undefined}
          className="surface-frame relative flex w-2/5 min-w-80 max-w-120 shrink-0 flex-col border-l text-foreground"
        >
          {panelPreview}
        </aside>
      ) : null}
    </div>
  )
}

/** Fixture wiring: a Turn's changes line opens the Changes panel. */
const OpenTurnChanges = createContext<() => void>(() => undefined)

function ScreenTurnChangesLine() {
  const open = useContext(OpenTurnChanges)
  return <TurnChangesLine changes={{ fileCount: 7, additions: 19, deletions: 6, kind: 'edited' }} onOpen={open} />
}

export const settledTurns = (
  <>
    <SessionTurn
      user={<UserMessage message={prompt} />}
      bar={bars.completed}
      work={
        <>
          <ReasoningRow reasoning={reasoning} />
          <AssistantMessage message={interimReply} />
          <ToolRun run={settledRun} />
        </>
      }
      answer={<AssistantMessage message={answer} />}
    />
    <SessionTurn
      user={<UserMessage message={longPrompt} />}
      bar={bars.completed}
      work={<ToolRun run={settledRun} />}
      answer={<AssistantMessage message={richAnswer} showControls />}
      changes={<ScreenTurnChangesLine />}
    />
  </>
)
