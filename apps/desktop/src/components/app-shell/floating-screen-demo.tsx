// Fixture support (pending proposal, GEN-289; not approved, nothing wired into the app): the
// floating layout assembled from the composites with fixed data. Later states (a working Turn
// with an approval, Settings, First run, Files) are new props or a `center`/`detail`/`sidePanel`
// passed in here, not a second assembly.
import { createContext, useContext, useEffect, useState, type ComponentProps, type ReactNode, type RefObject } from 'react'
import { FloatingComposerDemo, type FloatingComposerDemoProps } from '@/components/composer/floating-composer-demo'
import { contextUsage } from '@/components/composer/composer-samples'
import type { BrandMarkTone } from '@/components/brand/brand-mark'
import { NewSessionDemo, type NewSessionDemoProps } from '@/components/new-session/new-session-demo'
import { inspector } from '@/components/session-inspector/session-inspector-samples'
import type { SessionInspectorView } from '@/components/session-inspector/session-inspector-view'
import {
  ActivityByAttentionSample,
  ActivityByLastActivitySample,
  ProjectViewSample
} from '@/components/session-list/sidebar-samples'
import { ArchivedSessionList } from '@/components/session-list/archived-session-list'
import { sessions } from '@/components/session-list/session-list-samples'
import { archivedRows } from '@/components/settings/session-archive-samples'
import { showPanelTool } from '@/components/side-panel/side-panels'
import { useSidePanel } from '@/components/side-panel/use-side-panel'
import { SessionTabsDemo } from '@/components/session-tabs/session-tabs-demo'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { manyFiles } from '@/components/session-timeline/diff-samples'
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
import { PlainFlow } from '@/components/session-timeline/plain-flow'
import { TurnChangesLine } from '@/components/session-timeline/turn-changes-line'
import { UserMessage } from '@/components/session-timeline/user-message'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionView } from '@/components/session-view/session-view'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { KeepAwakeMenu } from '@/components/status-bar/keep-awake-menu'
import { ProviderUpdateIndicator } from '@/components/status-bar/provider-update-indicator'
import { ProviderUsageIndicator } from '@/components/status-bar/provider-usage-indicator'
import { ResourceUsageIndicator } from '@/components/status-bar/resource-usage-indicator'
import { providerUsage, resourceUsage, updatesAvailable } from '@/components/status-bar/status-bar-samples'
import type { KeepAwakeMode } from '@/components/status-bar/status-bar-view'
import { IconButton } from '@/components/ui/icon-button'
import {
  BranchIcon,
  ChevronLeftMdIcon,
  CompareIcon,
  ComposeEditSquareIcon,
  FolderIcon,
  SearchIcon,
  SettingsIcon
} from '@/components/ui/icons'
import { useShortcuts } from '@/lib/use-shortcuts'
import { FloatingCard } from './floating-card'
import { FloatingSidePanelDemo, SessionDetailDemo } from './floating-side-panel-demo'
import { DetailToggle, FloatingShell, type FloatingTitlePlacement } from './floating-shell'
import { NavigationButtons } from './navigation-buttons'
import { RailButton, RailStatus, RailViewSwitch, SidebarRail } from './sidebar-rail'
import { SidebarArchivedRow, SidebarListColumn, SidebarListSearch } from './sidebar-list-column'
import type { ActivityOrder, SidebarView } from './sidebar-view-toggle'
import { WindowTitle } from './window-title'

export const noop = () => undefined

/** The Sessions `ProjectViewSample` lists: one pinned, eight in Projects, one in Recents. */
const sampleSessionCount = 10

/** The Session the settled states show: its title and provider name the window bar. */
const currentSession = sessions.idempotency

/** Fixture wiring: a Turn's changes line opens the Changes panel. */
const OpenTurnChanges = createContext<() => void>(noop)

/** A Turn's changes folded to one line under its reply (the accepted proposal 2); it opens Changes. */
export function ScreenTurnChangesLine() {
  const open = useContext(OpenTurnChanges)
  return (
    <TurnChangesLine
      changes={{
        fileCount: manyFiles.length,
        additions: manyFiles.reduce((sum, file) => sum + file.additions, 0),
        deletions: manyFiles.reduce((sum, file) => sum + file.deletions, 0),
        kind: 'edited'
      }}
      onOpen={open}
    />
  )
}

type Quiet = RefObject<HTMLElement | null>

/** Fixture wiring: the New session canvas hands the shell what the scene keeps quiet around. */
const BackdropQuiet = createContext<(quiet: Quiet | undefined) => void>(noop)

function QuietBridge({ quiet }: { quiet: Quiet }) {
  const setQuiet = useContext(BackdropQuiet)
  useEffect(() => {
    setQuiet(quiet)
    return () => setQuiet(undefined)
  }, [quiet, setQuiet])
  return null
}

/**
 * The New session canvas on the shell's backdrop: it draws no scene of its own, and the shell's
 * scene keeps quiet around its greeting and composer, as the canvas's own scene does today.
 */
export function NewSessionOnBackdrop(props: NewSessionDemoProps) {
  return <NewSessionDemo {...props} backdrop={(quiet) => <QuietBridge quiet={quiet} />} />
}

/** Two settled Turns with the approved AppShell fixtures' content, in the floating layout's plain flow. */
export const settledTurns = (
  <PlainFlow>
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
  </PlainFlow>
)

/** A static row in a menu's shape inside a floating card: a quiet glyph, the text, a value. */
function DetailRow({ icon, trailing, children }: { icon: ReactNode; trailing?: ReactNode; children: ReactNode }) {
  return (
    <div className="menu-item select-text! text-foreground">
      <span className="flex size-4 shrink-0 items-center justify-center text-muted-foreground">{icon}</span>
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {trailing}
    </div>
  )
}

/**
 * Placeholder for the detail column (the next slice designs its cards): one card with the
 * Session's workspace, its branch and the uncommitted changes, from the Session inspector's data.
 */
export function DetailPlaceholder({ view = inspector }: { view?: SessionInspectorView }) {
  const { workspace, changes } = view
  return (
    <FloatingCard label="Workspace">
      <DetailRow icon={<FolderIcon />}>{workspace.name}</DetailRow>
      {workspace.git === 'none' ? null : <DetailRow icon={<BranchIcon />}>{workspace.git.branch}</DetailRow>}
      {'files' in changes && changes.files > 0 ? (
        <DetailRow
          icon={<CompareIcon />}
          trailing={
            changes.additions !== undefined && changes.deletions !== undefined ? (
              <ChangeCounts additions={changes.additions} deletions={changes.deletions} />
            ) : null
          }
        >
          {changes.files === 1 ? '1 file changed' : `${changes.files} files changed`}
        </DetailRow>
      ) : null}
    </FloatingCard>
  )
}

/** The status bar's readouts on the rail's foot, wired to local state as `StatusBarDemo` does. */
function RailStatusDemo() {
  const [mode, setMode] = useState<KeepAwakeMode>('agent')
  return (
    <RailStatus>
      <ProviderUpdateIndicator updates={updatesAvailable} onUpdate={noop} onRetry={noop} onDismiss={noop} />
      <ProviderUsageIndicator usage={providerUsage} onRefresh={noop} />
      <ResourceUsageIndicator usage={resourceUsage} onOpenSession={noop} />
      <KeepAwakeMenu keepAwake={{ mode, active: mode !== 'off' }} onModeChange={setMode} />
    </RailStatus>
  )
}

/**
 * The tab brainstorm (GEN-289), all in today's tab look. `centered`: the strip as one group in the
 * middle of the window. `leading`: today's strip after the leading controls. `conversation`: the
 * strip over the conversation's column. `conversationCentered`: the same column, the strip as a
 * group in its middle. `capsule`: the strip in one floating capsule in the middle of the window.
 */
export type FloatingTabsLayout = 'centered' | 'leading' | 'conversation' | 'conversationCentered' | 'capsule'

const tabsPlacement: Record<FloatingTabsLayout, FloatingTitlePlacement> = {
  centered: 'window',
  leading: 'leading',
  conversation: 'conversation',
  conversationCentered: 'conversation',
  capsule: 'window'
}

/** The strip's setting on the bar for each layout: as is, centered in its room, or in a capsule. */
function FloatingTabs({ layout, children }: { layout: FloatingTabsLayout; children: ReactNode }) {
  // In the middle of the window the strip stops at 800px, so the bar keeps room to drag on both
  // sides however many Sessions are open; past that its tabs shrink.
  if (layout === 'capsule')
    return (
      <div
        data-slot="floating-tabs-capsule"
        className="flex max-w-200 min-w-0 items-center rounded-full p-0.5 surface-float"
      >
        {children}
      </div>
    )
  if (layout === 'centered')
    return <div className="flex h-full max-w-200 min-w-0 items-center">{children}</div>
  if (layout === 'conversationCentered')
    return (
      <div data-tauri-drag-region className="flex h-full min-w-0 flex-1 items-center justify-center">
        {children}
      </div>
    )
  return children
}

export type FloatingScreenDemoProps = {
  /** The sidebar's view; the rail switches between Projects and Activity. */
  view?: SidebarView
  activityOrder?: ActivityOrder
  /** Only the rail shows. */
  collapsed?: boolean
  /** The New session draft is the current place: the list header's New session carries the wash. */
  newSessionOpen?: boolean
  /** Several Sessions are open: the tab strip takes the title's place on the window bar. */
  tabs?: boolean
  /** How the tab strip sits on the bar (GEN-289 tab brainstorm; over the conversation by default). */
  tabsLayout?: FloatingTabsLayout
  /** The open tabs, in order, in place of the three sample Sessions (a draft tab included). */
  openTabs?: ComponentProps<typeof SessionTabsDemo>['open']
  /** The side panel open on Changes, in place of the detail column. */
  sidePanel?: 'changes'
  /** Any other panel (Files, the panel's tools) shown open in the side panel card instead of Changes. */
  sidePanelContent?: ReactNode
  /** Another composer in place of the floating composer. */
  composerSlot?: ReactNode
  /** A surface over the whole window, such as Settings; the shell behind it is covered and rests. */
  overlay?: ReactNode
  /** The detail column's cards; the Session's detail cards by default, `false` for none. */
  detail?: ReactNode | false
  /** Bind ⌘B, ⌘⇧D, ⌘1 and ⌘2 on this screen. Only one screen on the page takes the keys. */
  shortcuts?: boolean
  /** Which of the ocean scene's moments shows; fixed so pictures repeat. */
  sceneMoment?: number
  /** The list column's content in place of the view's sample (a folded Project, an open menu). */
  list?: ReactNode
  /** The list column shows the archived Sessions, opened from its Archived row. */
  archivedOpen?: boolean
  /** Session search is connected: the list's search field opens it instead of holding its place. */
  searchConnected?: boolean
  /** The rail's brand tile: bright (default) or quiet, an open choice for the owner. */
  brandTone?: BrandMarkTone
  /** The rail control whose tooltip shows, by its label (fixtures). */
  railTooltip?: 'Projects' | 'Activity' | 'Search sessions' | 'Settings'
  /** The list's starting width (208 to 440). */
  listWidth?: number
} & (
  | { timeline: ReactNode; dock?: ReactNode; composer?: FloatingComposerDemoProps; center?: never }
  | { center: ReactNode; timeline?: never; dock?: never; composer?: never }
)

/** The floating layout at the reference's proportions: a 900px tall window at the fixture's width. */
export function FloatingScreenDemo({
  view: initialView = 'projects',
  activityOrder: initialOrder = 'attention',
  collapsed = false,
  newSessionOpen = false,
  tabs = false,
  tabsLayout = 'conversation',
  openTabs,
  sidePanel: initialPanel,
  sidePanelContent,
  composerSlot,
  overlay,
  detail: detailOverride,
  shortcuts = false,
  sceneMoment = 0,
  list: listOverride,
  archivedOpen: initialArchivedOpen = false,
  searchConnected = false,
  brandTone,
  railTooltip,
  listWidth,
  timeline,
  dock,
  composer,
  center
}: FloatingScreenDemoProps) {
  const [sidebarCollapsed, setSidebarCollapsed] = useState(collapsed)
  const [view, setView] = useState(initialView)
  const [activityOrder, setActivityOrder] = useState(initialOrder)
  const [detailOpen, setDetailOpen] = useState(detailOverride !== false)
  const [archivedOpen, setArchivedOpen] = useState(initialArchivedOpen)
  const panel = useSidePanel('fixture', {
    initial: initialPanel === 'changes' ? showPanelTool({}, 'fixture', 'changes') : {}
  })
  const openChanges = () => panel.showTool('changes')
  // The Session's detail cards by default; a state may pass its own cards or none.
  const detail = detailOverride === undefined ? <SessionDetailDemo onOpenChanges={openChanges} /> : detailOverride
  const [quiet, setQuiet] = useState<Quiet>()
  useShortcuts(
    {
      'toggle-sidebar': () => setSidebarCollapsed((value) => !value),
      'toggle-changes': () => panel.toggleTool('changes'),
      'projects-view': () => setView('projects'),
      'activity-view': () => setView('activity')
    },
    shortcuts
  )

  const session = !center
  const sidePanelShown = session && (sidePanelContent !== undefined || (panel.open && panel.activeTabId === 'changes'))
  const tooltip = (label: NonNullable<typeof railTooltip>) => (railTooltip === label ? true : undefined)
  const list =
    listOverride ??
    (view === 'projects' ? (
      <ProjectViewSample withCurrent={!newSessionOpen} />
    ) : activityOrder === 'attention' ? (
      <ActivityByAttentionSample />
    ) : (
      <ActivityByLastActivitySample />
    ))

  return (
    <div className="relative h-225 overflow-hidden rounded-xl">
      <FloatingShell
        covered={overlay !== undefined}
        sceneMoment={sceneMoment}
        quiet={quiet}
        sidebarCollapsed={sidebarCollapsed}
        onSidebarCollapsedChange={setSidebarCollapsed}
        navigation={<NavigationButtons canGoBack canGoForward={false} onBack={noop} onForward={noop} />}
        // With tabs, the strip's own + opens New session; the bar keeps no second one.
        onNewSession={tabs ? undefined : noop}
        initialListWidth={listWidth}
        titlePlacement={tabs ? tabsPlacement[tabsLayout] : 'window'}
        rail={
          <SidebarRail
            brandTone={brandTone}
            foot={
              <>
                <RailStatusDemo />
                <RailButton
                  label="Settings"
                  hint={<ShortcutHint id="open-settings" />}
                  tooltipOpen={tooltip('Settings')}
                  onClick={noop}
                >
                  <SettingsIcon />
                </RailButton>
              </>
            }
          >
            <RailViewSwitch
              view={view}
              onViewChange={setView}
              activityOrder={activityOrder}
              onActivityOrderChange={(order) => {
                setActivityOrder(order)
                setView('activity')
              }}
            />
            {/* With the list showing its own search field, the rail's Search is for the folded sidebar. */}
            <RailButton
              label="Search sessions"
              hint={<ShortcutHint id="search-sessions" />}
              tooltipOpen={tooltip('Search sessions')}
              onClick={noop}
            >
              <SearchIcon />
            </RailButton>
          </SidebarRail>
        }
        list={
          archivedOpen ? (
            <SidebarListColumn
              title="Archived"
              count={archivedRows.length}
              leading={
                <IconButton
                  label="Back to sessions"
                  onClick={() => setArchivedOpen(false)}
                  className="text-sidebar-secondary-foreground"
                >
                  <ChevronLeftMdIcon />
                </IconButton>
              }
            >
              <ArchivedSessionList rows={archivedRows} onOpen={noop} onRestore={noop} />
            </SidebarListColumn>
          ) : (
            <SidebarListColumn
              title={view === 'projects' ? 'Sessions' : 'Activity'}
              count={view === 'projects' ? sampleSessionCount : undefined}
              actions={
                <IconButton
                  label="New session"
                  hint={<ShortcutHint id="new-session" />}
                  data-current={newSessionOpen || undefined}
                  onClick={noop}
                  className="text-sidebar-secondary-foreground"
                >
                  <ComposeEditSquareIcon />
                </IconButton>
              }
              search={<SidebarListSearch onOpen={searchConnected ? noop : undefined} />}
              foot={<SidebarArchivedRow count={archivedRows.length} onOpen={() => setArchivedOpen(true)} />}
            >
              {list}
            </SidebarListColumn>
          )
        }
        title={
          tabs ? (
            <FloatingTabs layout={tabsLayout}>
              <SessionTabsDemo
                open={openTabs}
                draft={newSessionOpen}
                fit={tabsLayout === 'leading' || tabsLayout === 'conversation' ? 'fill' : 'hug'}
                pill={tabsLayout === 'capsule'}
                crowd="shrink"
              />
            </FloatingTabs>
          ) : newSessionOpen ? (
            <WindowTitle title="New session" />
          ) : (
            <WindowTitle title={currentSession.title} provider={currentSession.provider} />
          )
        }
        titlebarActions={
          session ? (
            // Fork, Session details, then the side panel at the far end (owner, GEN-289).
            <SessionActions
              sidePanelOpen={panel.open}
              onSidePanelOpenChange={(open) => (open ? panel.showTool('changes') : panel.close())}
              onFork={noop}
              inspector={
                detail === false ? null : (
                  // While the side panel has the detail column's place, the details are not showing:
                  // the toggle is not pressed, and pressing it brings them back in the panel's stead.
                  <DetailToggle
                    open={detailOpen && !sidePanelShown}
                    onOpenChange={(open) => {
                      if (open && sidePanelShown) panel.close()
                      setDetailOpen(open)
                    }}
                  />
                )
              }
            />
          ) : undefined
        }
        detail={session && detailOpen && detail !== false ? detail : undefined}
        sidePanel={
          session && sidePanelContent ? (
            sidePanelContent
          ) : session && panel.open && panel.activeTabId === 'changes' ? (
            <FloatingSidePanelDemo onClosePanel={panel.close} />
          ) : undefined
        }
      >
        <BackdropQuiet.Provider value={setQuiet}>
          <OpenTurnChanges.Provider value={openChanges}>
            {center ?? (
              <SessionView
                timeline={timeline}
                dock={dock}
                composer={composerSlot ?? <FloatingComposerDemo usage={contextUsage} codex {...composer} />}
              />
            )}
          </OpenTurnChanges.Provider>
        </BackdropQuiet.Provider>
      </FloatingShell>
      {overlay}
    </div>
  )
}
