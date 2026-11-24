import { useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { ChangesPanel, ChangesRefreshButton } from '@/components/changes-panel/changes-panel'
import { PanelOpenPage } from '@/components/side-panel/panel-open-page'
import { PanelTabs } from '@/components/side-panel/panel-tabs'
import type { PanelTabView } from '@/components/side-panel/panel-tabs-view'
import type { useSidePanel } from '@/components/side-panel/use-side-panel'
import { newTabTitle } from '@/components/side-panel/panel-tool-wording'
import { changesOpenItem } from './side-panel-mapping'
import { workspaceChangesCounts, workspaceChangesView } from './workspace-changes-mapping'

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
  const current = changes?.sessionId === selected ? changes : undefined
  const workspaceChanges = controller.source.workspaceChanges!
  const item = changesOpenItem(current)
  const files = workspaceChangesCounts(current)?.files
  const showingChanges = sidePanel.activeTabId === 'changes'
  const refreshing = !current || current.pending || Boolean(current.countsOnly)
  const tabs: PanelTabView[] = sidePanel.tabs.flatMap((tab): PanelTabView[] => {
    if (tab.kind === 'changes') return [{ id: 'changes', kind: 'changes', title: item.title, files }]
    if (tab.kind === 'new') return [{ ...tab, title: newTabTitle }]
    return []
  })
  // Files and file tabs are stored for the next slice. Until they have content, use the Open page.
  const currentId = showingChanges ? 'changes' : 'new'
  const hasNew = tabs.some((tab) => tab.kind === 'new')
  if (!showingChanges && !hasNew) tabs.push({ id: 'new', kind: 'new', title: newTabTitle })
  return (
    <PanelTabs
      tabs={tabs}
      currentId={currentId}
      onSelect={sidePanel.selectTab}
      onCloseTab={(id) => (id === 'new' && !hasNew ? sidePanel.close() : sidePanel.closeTab(id))}
      onMoveTab={sidePanel.moveTab}
      onNewTab={sidePanel.showNew}
      onClosePanel={sidePanel.close}
      actions={
        showingChanges ? <ChangesRefreshButton refreshing={refreshing} onRefresh={workspaceChanges.refresh} /> : null
      }
    >
      {showingChanges ? (
        <ChangesPanel
          key={selected}
          workspace
          inTab
          state={workspaceChangesView(current)}
          refreshing={refreshing}
          onClose={sidePanel.close}
          onRetry={workspaceChanges.refresh}
        />
      ) : (
        <PanelOpenPage items={[item]} onOpen={sidePanel.showTool} />
      )}
    </PanelTabs>
  )
}
