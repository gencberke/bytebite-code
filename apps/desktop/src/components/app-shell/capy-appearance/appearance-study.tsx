import { MessageSquare, Plus, SquarePen } from 'lucide-react'
import { Tabs } from 'radix-ui'
import { useState, type ReactNode } from 'react'
import { AppShell } from '@/components/app-shell/app-shell'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { ChangesPanel } from '@/components/changes-panel/changes-panel'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { contextUsage } from '@/components/composer/composer-samples'
import { NewSessionDemo } from '@/components/new-session/new-session-demo'
import { ProjectGroup, SessionSection } from '@/components/session-list/session-list-groups'
import { providers, sessions } from '@/components/session-list/session-list-samples'
import { SessionRow } from '@/components/session-list/session-row'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { RequestReceipt } from '@/components/session-requests/request-receipt'
import { SessionSearchPalette } from '@/components/session-search/session-search-palette'
import { searchSamples } from '@/components/session-search/session-search-samples'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { bars } from '@/components/session-timeline/timeline-samples'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { TurnChangesCard } from '@/components/session-timeline/turn-changes-card'
import { UserMessage } from '@/components/session-timeline/user-message'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionView } from '@/components/session-view/session-view'
import { SettingsDemo } from '@/components/settings/settings-demo'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'
import { useShortcuts } from '@/lib/use-shortcuts'
import {
  conversationAnswer,
  conversationPrompt,
  conversationRun,
  ipcApproval,
  ipcPrompt,
  ipcTasks,
  isStudySession,
  launchLocation,
  openSessions,
  studyModel,
  studyProjects,
  turnFiles,
  workspaceChanges,
  type StudyView
} from './appearance-study-samples'
import './appearance-study.css'

export type AppearanceStudyProps = {
  initialView: StudyView
  currentAppearance?: boolean
  changes?: boolean
  models?: boolean
  narrow?: boolean
}

/** Both looks render the same fixture data and the same Sphyrna composites. */
export function AppearanceStudy({
  initialView,
  currentAppearance = false,
  changes = false,
  models = false,
  narrow = false
}: AppearanceStudyProps) {
  const location = new URLSearchParams(window.location.search)
  const bare = location.get('bare') === '1'
  const needsPanelSpace = () => narrow || (bare && window.innerWidth < 1024)
  const [view, setView] = useState<StudyView>(initialView)
  const [sidebarCollapsed, setSidebarCollapsed] = useState(
    () => bare && (window.innerWidth < 700 || (changes && needsPanelSpace()))
  )
  const [changesOpen, setChangesOpen] = useState(changes)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [searchOpen, setSearchOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [approval, setApproval] = useState<string>()
  const showChanges = changesOpen && view !== 'new'
  const openNewSession = () => setView('new')
  const changePanel = (open: boolean) => {
    if (open && needsPanelSpace()) setSidebarCollapsed(true)
    setChangesOpen(open)
  }
  const changeSidebar = (collapsed: boolean) => {
    if (!collapsed && needsPanelSpace()) setChangesOpen(false)
    setSidebarCollapsed(collapsed)
  }
  const search = searchSamples(query)
  const searchResults =
    search.kind === 'searching'
      ? search
      : { ...search, sessions: search.sessions.filter(({ sessionId }) => isStudySession(sessionId)), messages: [] }

  useShortcuts(
    {
      'new-session': openNewSession,
      'search-sessions': () => setSearchOpen(true),
      'toggle-sidebar': () => changeSidebar(!sidebarCollapsed),
      'toggle-changes': () => view !== 'new' && changePanel(!changesOpen),
      'open-settings': () => setSettingsOpen(true)
    },
    !settingsOpen && location.has('state')
  )

  const actions = view === 'new' ? null : <SessionActions changesOpen={showChanges} onChangesOpenChange={changePanel} />

  return (
    <Tabs.Root
      value={view}
      onValueChange={(id) => {
        if (id === 'new' || isStudySession(id)) setView(id)
      }}
      data-appearance-study={currentAppearance ? undefined : ''}
      data-appearance-reference={currentAppearance ? '' : undefined}
      className="h-200 overflow-hidden rounded-lg border bg-background"
    >
      <div hidden={settingsOpen} className="h-full">
        <AppShell
          sidebarCollapsed={sidebarCollapsed}
          onSidebarCollapsedChange={changeSidebar}
          sidebar={
            <SidebarContent
              onOpenSearch={() => setSearchOpen(true)}
              nav={
                <SidebarNavButton
                  icon={SquarePen}
                  label="New session"
                  shortcut="new-session"
                  current={view === 'new'}
                  onSelect={openNewSession}
                />
              }
            >
              <StudySidebar
                view={view}
                onOpen={setView}
                onNewSession={openNewSession}
                approvalPending={approval === undefined}
              />
            </SidebarContent>
          }
          titlebarActions={
            currentAppearance ? (
              actions
            ) : (
              <div className="flex w-full min-w-0 items-center justify-between gap-2">
                <Tabs.List aria-label="Open sessions" className="flex min-w-0 items-center gap-1">
                  {openSessions.map((id) => (
                    <Button
                      key={id}
                      asChild
                      size="sm"
                      variant="ghost"
                      className="appearance-study-tab min-w-0 max-w-48 shrink text-muted-foreground"
                    >
                      <Tabs.Trigger value={id} title={sessions[id].title}>
                        <MessageSquare aria-hidden="true" />
                        <span className="truncate">{sessions[id].title}</span>
                        {id === 'engineIpc' && approval === undefined ? (
                          <SessionStateIcon state="needs-approval" />
                        ) : null}
                      </Tabs.Trigger>
                    </Button>
                  ))}
                  <Button asChild size="icon-sm" variant="ghost" className="appearance-study-tab text-muted-foreground">
                    <Tabs.Trigger value="new" aria-label="New session draft" title="New session draft">
                      <Plus />
                    </Tabs.Trigger>
                  </Button>
                </Tabs.List>
                {actions}
              </div>
            )
          }
          rightPanel={
            showChanges ? (
              <ChangesPanel
                workspace
                state={view === 'backpressure' ? workspaceChanges : { kind: 'ready', files: [] }}
                onClose={() => changePanel(false)}
              />
            ) : null
          }
          statusBar={<StatusBarDemo onOpenSettings={() => setSettingsOpen(true)} />}
        >
          <div
            data-appearance-canvas={currentAppearance ? undefined : view === 'new' ? 'empty' : 'session'}
            className={cn(
              'relative isolate flex min-h-0 flex-1 flex-col',
              !currentAppearance && 'mx-2 mb-2 overflow-hidden rounded-xl border border-sidebar-border bg-chat-canvas'
            )}
          >
            <StudyPanel id="new" view={view} currentAppearance={currentAppearance}>
              <NewSessionDemo location={launchLocation} workspace={{ kind: 'new-worktree', baseBranch: 'main' }} />
            </StudyPanel>
            <StudyPanel id="backpressure" view={view} currentAppearance={currentAppearance}>
              <SessionView
                timeline={
                  <SessionTurn
                    user={<UserMessage message={conversationPrompt} />}
                    bar={{ ...bars.completed, durationLabel: '1m 12s', model: studyModel }}
                    work={<ToolRun run={conversationRun} />}
                    answer={
                      <>
                        <AssistantMessage message={conversationAnswer} showControls />
                        <TurnChangesCard files={turnFiles} onOpenDiff={() => changePanel(true)} />
                      </>
                    }
                  />
                }
                composer={
                  <ComposerDemo
                    codex
                    usage={contextUsage}
                    draft="Add the stress-test result to the PTY notes."
                    open={models ? 'models' : undefined}
                  />
                }
              />
            </StudyPanel>
            <StudyPanel id="engineIpc" view={view} currentAppearance={currentAppearance}>
              <SessionView
                timeline={
                  <SessionTurn
                    user={<UserMessage message={ipcPrompt} />}
                    bar={bars.working}
                    work={
                      <>
                        <AssistantMessage
                          message={{
                            text: 'The shell can keep one task for reads and another for writes. I’ll check the framing tests before finishing the sketch.',
                            timeLabel: '2:18 PM'
                          }}
                        />
                        {approval === undefined ? (
                          <AwaitingRequestRow kind="approval" title={ipcApproval.title} />
                        ) : (
                          <RequestReceipt
                            receipt={{
                              title: ipcApproval.title,
                              detail: ipcApproval.subject,
                              answers: ipcApproval.options
                                .filter((option) => option.id === approval)
                                .map((option) => option.label),
                              status: approval === 'cancelled' ? 'cancelled' : 'resolved',
                              timeLabel: '2:18 PM'
                            }}
                          />
                        )}
                      </>
                    }
                  />
                }
                dock={
                  <>
                    <DockedTaskList list={ipcTasks} />
                    {approval === undefined ? (
                      <ApprovalCard
                        request={ipcApproval}
                        onChoose={setApproval}
                        onCancel={() => setApproval('cancelled')}
                      />
                    ) : null}
                  </>
                }
                composer={<ComposerDemo codex turn="working" canSteer usage={contextUsage} />}
              />
            </StudyPanel>
          </div>
        </AppShell>
      </div>
      {settingsOpen ? <SettingsDemo responsive pageId="appearance" onClose={() => setSettingsOpen(false)} /> : null}
      <SessionSearchPalette
        open={searchOpen}
        onOpenChange={setSearchOpen}
        query={query}
        onQueryChange={setQuery}
        results={searchResults}
        onOpen={(id) => {
          if (isStudySession(id)) setView(id)
        }}
      />
    </Tabs.Root>
  )
}

function StudyPanel({
  id,
  view,
  currentAppearance,
  children
}: {
  id: StudyView
  view: StudyView
  currentAppearance: boolean
  children: ReactNode
}) {
  return (
    <Tabs.Content
      value={id}
      forceMount
      hidden={view !== id}
      {...(currentAppearance
        ? {
            role: 'region',
            'aria-labelledby': undefined,
            'aria-label': id === 'new' ? 'New session' : sessions[id].title
          }
        : {})}
      className="flex min-h-0 flex-1 flex-col focus-ring-inset"
    >
      {children}
    </Tabs.Content>
  )
}

function StudySidebar({
  view,
  onOpen,
  onNewSession,
  approvalPending
}: {
  view: StudyView
  onOpen: (view: StudyView) => void
  onNewSession: () => void
  approvalPending: boolean
}) {
  const [folded, setFolded] = useState<string[]>([])

  return (
    <>
      <SessionSection label="Pinned" count={1}>
        <SessionRow session={sessions.question} />
      </SessionSection>
      <SessionSection label="Projects">
        {studyProjects.map(({ project, sessions: ids }) => (
          <ProjectGroup
            key={project.id}
            project={project}
            expanded={!folded.includes(project.id)}
            onToggle={() =>
              setFolded((current) =>
                current.includes(project.id) ? current.filter((id) => id !== project.id) : [...current, project.id]
              )
            }
            onNewSession={project.id === 'sphyrna' ? onNewSession : undefined}
          >
            {ids.map((id) => (
              <SessionRow
                key={id}
                underProject
                current={view === id}
                session={
                  isStudySession(id)
                    ? {
                        ...sessions[id],
                        model: studyModel,
                        state: id === 'engineIpc' && !approvalPending ? 'working' : sessions[id].state
                      }
                    : sessions[id]
                }
                onSelect={isStudySession(id) ? () => onOpen(id) : undefined}
              />
            ))}
          </ProjectGroup>
        ))}
      </SessionSection>
      <SessionSection label="Recents">
        <SessionRow
          session={{
            title: 'Scratch notes on the release checklist',
            state: 'idle',
            timeLabel: '1d',
            unread: false,
            childCount: 0,
            model: 'GPT-6.1',
            provider: providers.codex
          }}
        />
      </SessionSection>
    </>
  )
}
