import { useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { ChangesPanel } from '@/components/changes-panel/changes-panel'
import { PanelTools } from '@/components/side-panel/panel-tools'
import type { useSidePanel } from '@/components/side-panel/use-side-panel'
import { changesTool } from './side-panel-mapping'
import { workspaceChangesView } from './workspace-changes-mapping'

/** The selected Session's Changes side panel; it renders when its workspace changes do. */
export function ChangesPane({
  controller,
  selected,
  sidePanel
}: {
  controller: SessionController
  selected: string
  sidePanel: ReturnType<typeof useSidePanel>
}) {
  const store = controller.selectedSession
  const changes = useSyncExternalStore(store.subscribe, () => store.read().workspaceChanges)
  const workspaceChanges = controller.source.workspaceChanges!
  return sidePanel.tool === 'changes' ? (
    <ChangesPanel
      key={`workspace:${selected}`}
      workspace
      state={workspaceChangesView(changes?.sessionId === selected ? changes : undefined)}
      refreshing={changes?.sessionId !== selected || changes.pending}
      onBack={sidePanel.showTools}
      onClose={sidePanel.close}
      onRefresh={workspaceChanges.refresh}
      onRetry={workspaceChanges.refresh}
    />
  ) : (
    <PanelTools
      tools={[changesTool(workspaceChangesView(changes?.sessionId === selected ? changes : undefined))]}
      onOpen={sidePanel.showTool}
      onClose={sidePanel.close}
    />
  )
}
