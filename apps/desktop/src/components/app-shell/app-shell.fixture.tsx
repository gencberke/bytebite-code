// The session screen assembled from the composites, with fixed data. It checks how the pieces
// sit together; wiring to the engine belongs to the screen layer.
import { createContext, useContext, useState, type ReactNode } from 'react'
import { ComposerDemo, type ComposerDemoProps } from '@/components/composer/composer-demo'
import { contextUsage } from '@/components/composer/composer-samples'
import { SessionDropdownMenuItems } from '@/components/session-list/session-menu'
import { ActivityByAttentionSample, ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { editApproval } from '@/components/session-requests/request-samples'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionView } from '@/components/session-view/session-view'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { manyFiles } from '@/components/session-timeline/diff-samples'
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
import { TurnChangesCard } from '@/components/session-timeline/turn-changes-card'
import { UserMessage } from '@/components/session-timeline/user-message'
import { ChangesDemo } from '@/components/changes-panel/changes-demo'
import { PanelTools } from '@/components/side-panel/panel-tools'
import { changesTool } from '@/components/side-panel/side-panel-samples'
import { useSidePanel } from '@/components/side-panel/use-side-panel'
import { NewSessionDemo } from '@/components/new-session/new-session-demo'
import { gitProject } from '@/components/new-session/new-session-samples'
import { SquarePen } from 'lucide-react'
import desktopBackdrop from '@/fixtures/assets/desktop-backdrop.svg'
import { defineFixture } from '@/fixtures/define-fixture'
import { useShortcuts } from '@/lib/use-shortcuts'
import { AppShell, type TransparencyLevel } from './app-shell'
import { Landing } from './landing'
import { SidebarContent } from './sidebar-content'
import { SidebarNavButton } from './sidebar-nav-button'
import { SessionTabsDemo } from '@/components/session-tabs/session-tabs-demo'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'

type ScreenProps = {
  sidebar: ReactNode
  collapsed?: boolean
  newSessionOpen?: boolean
  /** The side panel open on its tool list or on Changes. */
  sidePanel?: 'tools' | 'changes'
  /** Bind ⌘B and ⌘⇧D on this screen. Only one screen on the page takes the keys. */
  shortcuts?: boolean
  /** Both transparency settings on. In the browser the gallery page shows through, not the desktop. */
  translucent?: 'sidebar' | 'both'
  transparency?: TransparencyLevel
  /** The Glass composer setting: the transcript shows through the composer. */
  glassComposer?: boolean
} & (
  | { timeline: ReactNode; dock?: ReactNode; composer: ComposerDemoProps; center?: never }
  | { center: ReactNode; timeline?: never; dock?: never; composer?: never }
)

function SessionScreen({
  sidebar,
  timeline,
  dock,
  composer,
  center,
  collapsed = false,
  newSessionOpen = false,
  sidePanel: initialPanel,
  shortcuts = false,
  translucent,
  transparency,
  glassComposer = false
}: ScreenProps) {
  const [sidebarCollapsed, setSidebarCollapsed] = useState(collapsed)
  const panel = useSidePanel('fixture', {
    initial: initialPanel ? { fixture: { open: true, tool: initialPanel === 'changes' ? 'changes' : undefined } } : {}
  })
  // Which scope the panel opens on: the turn whose card asked for it, or all changes.
  const [changesScope, setChangesScope] = useState('all')
  const openTurnChanges = (scopeId: string) => {
    setChangesScope(scopeId)
    panel.showTool('changes')
  }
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
        translucentSidebar={translucent !== undefined}
        translucentConversation={translucent === 'both'}
        transparency={transparency}
        translucentComposer={glassComposer}
        sidebar={
          <SidebarContent
            onOpenSearch={() => undefined}
            nav={
              <SidebarNavButton
                icon={SquarePen}
                label="New session"
                shortcut="new-session"
                current={newSessionOpen}
                onSelect={() => undefined}
              />
            }
          >
            {sidebar}
          </SidebarContent>
        }
        tabs={center && !newSessionOpen ? undefined : <SessionTabsDemo draft={newSessionOpen} />}
        titlebarActions={
          center ? undefined : (
            <SessionActions
              sidePanelOpen={panel.open}
              onSidePanelOpenChange={panel.toggle}
              onFork={() => undefined}
              moreMenu={
                <SessionDropdownMenuItems
                  view={{ pinned: false, unread: false }}
                  actions={{
                    onRename: () => undefined,
                    onTogglePin: () => undefined,
                    onToggleUnread: () => undefined,
                    onFork: () => undefined,
                    onArchive: () => undefined,
                    onDelete: () => undefined
                  }}
                />
              }
            />
          )
        }
        rightPanel={
          !panel.open || center ? undefined : panel.tool === 'changes' ? (
            <ChangesDemo key={changesScope} scopeId={changesScope} onBack={panel.showTools} onClose={panel.close} />
          ) : (
            <PanelTools tools={[changesTool]} onOpen={panel.showTool} onClose={panel.close} />
          )
        }
        statusBar={<StatusBarDemo />}
      >
        <OpenTurnChanges.Provider value={openTurnChanges}>
          {center ?? (
            <SessionView
              timeline={timeline}
              dock={dock}
              composer={<ComposerDemo usage={contextUsage} {...composer} />}
            />
          )}
        </OpenTurnChanges.Provider>
      </AppShell>
    </div>
  )
}

/** Fixture wiring: a turn's changes card opens the changes panel on that turn. */
const OpenTurnChanges = createContext<(scopeId: string) => void>(() => undefined)

function ScreenTurnChangesCard({ scopeId }: { scopeId: string }) {
  const open = useContext(OpenTurnChanges)
  return <TurnChangesCard files={manyFiles} onOpenDiff={() => open(scopeId)} />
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
      answer={
        <>
          <AssistantMessage message={richAnswer} showControls />
          <ScreenTurnChangesCard scopeId="turn-2" />
        </>
      }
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
      sidebar={<ActivityByAttentionSample />}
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
          <ApprovalCard request={editApproval} onCancel={() => undefined} />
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

export const landing = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample withCurrent={false} />}
      center={<Landing onNewSession={() => undefined} onAddProject={() => undefined} />}
    />
  )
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

/** The panel button opens the tool list; Changes is the only tool the app has. */
export const sidePanelTools = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} sidePanel="tools" />
  )
})

/** The Glass composer setting on, at the default amount. */
export const glassComposer = defineFixture({
  width: 1280,
  render: () => <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} glassComposer />
})

export const translucentSidebar = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} translucent="sidebar" />
  )
})

export const translucentSidebarAndConversation = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen sidebar={<ProjectViewSample />} timeline={settledTurns} composer={{}} translucent="both" />
  )
})

export const translucentLow = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample />}
      timeline={settledTurns}
      composer={{}}
      translucent="both"
      transparency="low"
    />
  )
})

export const translucentHigh = defineFixture({
  width: 1280,
  render: () => (
    <SessionScreen
      sidebar={<ProjectViewSample />}
      timeline={settledTurns}
      composer={{}}
      translucent="both"
      transparency="high"
    />
  )
})
