import { useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { SessionTabStrip } from '@/components/session-tabs/session-tab-strip'
import type { useSessionTabs } from '@/components/session-tabs/use-session-tabs'
import type { SessionMenuActions } from '@/components/session-list/session-menu'
import type { SessionSummary } from '@/generated/contracts'
import type { ModelLabel } from './model-labels'
import { SessionSidebar } from './session-sidebar'
import { orderedProjects, orderedSessions, sessionTabs } from './session-list-mapping'

/** The sidebar's Session list; it renders when the listed Sessions or projects change. */
export function SidebarPane({
  controller,
  ...props
}: {
  controller: SessionController
  selected?: string
  renaming?: string
  onRenameDone: () => void
  onSelect: (id: string) => void
  onNew: (project?: Parameters<SessionController['openDraft']>[0]) => void
  onAddProject: () => void
  sessionActions: (row: SessionSummary) => SessionMenuActions
  modelLabel: ModelLabel
}) {
  const { sessions, projects } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  return (
    <SessionSidebar
      projects={orderedProjects(projects)}
      sessions={orderedSessions(sessions)}
      selected={props.selected}
      renaming={props.renaming}
      onRenameDone={props.onRenameDone}
      onSelect={props.onSelect}
      onNew={props.onNew}
      onAddProject={props.onAddProject}
      sessionActions={props.sessionActions}
      onCommand={controller.action}
      modelLabel={props.modelLabel}
      commandId={controller.commandId}
    />
  )
}

/** The window bar's tabs; titles and menus follow the listed Sessions. */
export function TabsPane({
  controller,
  tabs,
  sessionActions
}: {
  controller: SessionController
  tabs: ReturnType<typeof useSessionTabs>
  sessionActions: (row: SessionSummary) => SessionMenuActions
}) {
  const { sessions } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const allSessions = orderedSessions(sessions)
  return (
    <SessionTabStrip
      tabs={sessionTabs(tabs.ids, allSessions)}
      currentId={tabs.current}
      onSelect={tabs.select}
      onClose={tabs.close}
      onNewTab={tabs.openDraftTab}
      menu={(sessionId) => {
        const row = allSessions.find(({ id }) => id === sessionId)
        return row ? { view: { pinned: row.pinned, unread: row.unread }, actions: sessionActions(row) } : undefined
      }}
    />
  )
}
