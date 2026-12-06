// The session screen assembled from the composites, with fixed data. It checks how the pieces
// sit together; wiring to the engine belongs to the screen layer.
import { createContext, useContext, useState, type ReactNode } from 'react'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { inspector } from '@/components/session-inspector/session-inspector-samples'
import { ComposerDemo, type ComposerDemoProps } from '@/components/composer/composer-demo'
import {
  ActivityByAttentionSample,
  ActivityByLastActivitySample,
  ProjectViewSample
} from '@/components/session-list/sidebar-samples'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { editApproval } from '@/components/session-requests/request-samples'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionView } from '@/components/session-view/session-view'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { ReasoningRow } from '@/components/session-timeline/reasoning-row'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import {
  answer,
  bars,
  interimReply,
  liveRun,
  longPrompt,
  prompt,
  reasoning,
  richAnswer,
  settledRun,
  taskList
} from '@/components/session-timeline/timeline-samples'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { TurnChangesLine } from '@/components/session-timeline/turn-changes-line'
import { UserMessage } from '@/components/session-timeline/user-message'
import { PanelTabsDemo } from '@/components/side-panel/panel-tabs-demo'
import { showNewPanelTab, showPanelTool } from '@/components/side-panel/side-panels'
import { useSidePanel } from '@/components/side-panel/use-side-panel'
import { NewSessionDemo } from '@/components/new-session/new-session-demo'
import { gitProject } from '@/components/new-session/new-session-samples'
import { ComposeEditSquareIcon } from '@/components/ui/icons'
import desktopBackdrop from '@/fixtures/assets/desktop-backdrop.svg'
import { defineFixture } from '@/fixtures/define-fixture'
import { useShortcuts } from '@/lib/use-shortcuts'
import { AppShell } from './app-shell'
import { NavigationButtons } from './navigation-buttons'
import { SidebarContent } from './sidebar-content'
import { SidebarNavButton } from './sidebar-nav-button'
import { SidebarSearchButton } from './sidebar-search-button'
import { SidebarViewToggle, type ActivityOrder, type SidebarView } from './sidebar-view-toggle'
import { SessionTabsDemo } from '@/components/session-tabs/session-tabs-demo'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'

type ScreenProps = {
  /** Projects view; the view toggle switches to an Activity view sample. */
  sidebar: ReactNode
  view?: SidebarView
  collapsed?: boolean
  newSessionOpen?: boolean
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

function SessionScreen({
  sidebar,
  view: initialView = 'projects',
  timeline,
  dock,
  composer,
  center,
  collapsed = false,
  newSessionOpen = false,
  sidePanel: initialPanel,
  shortcuts = false,
  translucent = false
}: ScreenProps) {
  const [sidebarCollapsed, setSidebarCollapsed] = useState(collapsed)
  const [view, setView] = useState(initialView)
  const [activityOrder, setActivityOrder] = useState<ActivityOrder>('attention')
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
    <div className="relative h-200 overflow-hidden rounded-md border">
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
        className="relative"
        sidebarCollapsed={sidebarCollapsed}
        onSidebarCollapsedChange={setSidebarCollapsed}
        translucent={translucent}
        navigation={
          <NavigationButtons canGoBack canGoForward={false} onBack={() => undefined} onForward={() => undefined} />
        }
        sidebar={
          <SidebarContent
            actions={
              <>
                <SidebarViewToggle
                  view={view}
                  onViewChange={setView}
                  activityOrder={activityOrder}
                  onActivityOrderChange={(order) => {
                    setActivityOrder(order)
                    setView('activity')
                  }}
                />
                {/* As the app: Search holds its place, dimmed, until it is connected (GEN-49). */}
                <SidebarSearchButton />
              </>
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
            {view !== 'activity' ? (
              sidebar
            ) : activityOrder === 'attention' ? (
              <ActivityByAttentionSample />
            ) : (
              <ActivityByLastActivitySample />
            )}
          </SidebarContent>
        }
        tabs={center && !newSessionOpen ? undefined : <SessionTabsDemo draft={newSessionOpen} />}
        titlebarActions={
          center ? undefined : (
            // As the app: the Session's actions live on its tab's "···" (owner, 2026-11-20), and the
            // window bar holds the Session details and the side panel. Fork is planned (GEN-67).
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
          )
        }
        rightPanel={
          !panel.open || center ? undefined : (
            // As the app: one header bar of tabs over Changes, Files and opened files (GEN-253).
            <PanelTabsDemo
              key={panel.activeTabId}
              tabs={panel.activeTabId === 'changes' ? undefined : []}
              current={panel.activeTabId === 'changes' ? 'changes' : undefined}
              onClosePanel={panel.close}
            />
          )
        }
        statusBar={<StatusBarDemo />}
      >
        <OpenTurnChanges.Provider value={openTurnChanges}>
          {center ?? <SessionView timeline={timeline} dock={dock} composer={<ComposerDemo {...composer} />} />}
        </OpenTurnChanges.Provider>
      </AppShell>
    </div>
  )
}

/** Fixture wiring: a Turn's changes line opens the Changes panel. */
const OpenTurnChanges = createContext<() => void>(() => undefined)

function ScreenTurnChangesLine() {
  const open = useContext(OpenTurnChanges)
  return <TurnChangesLine changes={{ fileCount: 7, additions: 19, deletions: 6, kind: 'edited' }} onOpen={open} />
}

const settledTurns = (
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

export const settledSession = defineFixture({
  width: 1280,
  render: () => <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} shortcuts />
})

export const workingWithPendingApproval = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample />}
      view="activity"
      timeline={
        <>
          {settledTurns}
          <SessionTurn
            user={<UserMessage message={{ ...prompt, text: 'Add a comment to src/a.ts.' }} />}
            bar={bars.working}
            work={
              <>
                <ToolRun run={liveRun} />
                <AwaitingRequestRow kind="approval" title="Allow edit? src/a.ts" />
              </>
            }
          />
        </>
      }
      dock={
        // As the session screen stacks them: the request above, the task list docked to the composer.
        <>
          <ApprovalCard request={editApproval} />
          <DockedTaskList list={taskList} />
        </>
      }
      composer={{ turn: 'working', canSteer: true }}
    />
  )
})

export const sidebarCollapsed = defineFixture({
  width: 1280,
  render: () => <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} collapsed />
})

export const newSession = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample withCurrent={false} />}
      center={<NewSessionDemo location={gitProject} />}
      newSessionOpen
    />
  )
})

export const changesOpen = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} sidePanel="changes" />
  )
})

/** The panel button opens the panel on its "+" page, which offers what can be opened (GEN-253). */
export const sidePanelTools = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} sidePanel="tools" />
  )
})

/** Transparency at its default level, 40% (D-66). */
export const translucent = defineFixture({
  width: 1280,
  render: () => <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} translucent />
})

// The app's composer and New session (GEN-290, owner 2026-12-03): today's shell keeps its look,
// and only the card composer and New session's headline came over from the GEN-289 drawings.

/** The card composer under two settled Turns, with nothing beneath it. */
export const cardComposerSettled = defineFixture({
  width: 1280,
  render: () => <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} />
})

/** A working Turn: the Request card and the task list stack above the card, which shows Stop. */
export const cardComposerWorking = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample />}
      timeline={
        <>
          {settledTurns}
          <SessionTurn
            user={<UserMessage message={{ ...prompt, text: 'Add a comment to src/a.ts.' }} />}
            bar={bars.working}
            work={
              <>
                <ToolRun run={liveRun} />
                <AwaitingRequestRow kind="approval" title="Allow edit? src/a.ts" />
              </>
            }
          />
        </>
      }
      dock={
        <>
          <ApprovalCard request={editApproval} />
          <DockedTaskList list={taskList} />
        </>
      }
      composer={{ turn: 'working', canSteer: true }}
    />
  )
})

/** New session: the Project and the branch in the headline, the card composer under it. */
export const cardComposerNewSession = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample withCurrent={false} />}
      center={<NewSessionDemo location={gitProject} />}
      newSessionOpen
    />
  )
})
