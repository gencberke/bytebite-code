// Fixture support (GEN-250, pending): the tabbed side panel assembled from its tabs' composites,
// with local state so the tabs respond in the gallery.
import { RefreshCw } from 'lucide-react'
import { useState, type ReactNode } from 'react'
import { BackgroundTaskList } from '@/components/background-tasks/background-task-list'
import { backgroundTasks } from '@/components/background-tasks/background-tasks-samples'
import { ChangesPanel } from '@/components/changes-panel/changes-panel'
import type { ChangesState } from '@/components/changes-panel/changes-view'
import { FilesTab } from '@/components/files-panel/files-tab'
import { treeRows } from '@/components/files-panel/files-samples'
import { IconButton } from '@/components/ui/icon-button'
import { PanelTabs } from './panel-tabs'
import { countedFiles, panelTabs } from './panel-tabs-samples'
import type { PanelTabId, PanelTabView } from './panel-tabs-view'

const ignore = () => undefined

type PanelTabsDemoProps = {
  tab?: PanelTabId
  tabs?: PanelTabView[]
  compact?: boolean
  changes?: ChangesState
  files?: ReactNode
  tasks?: ReactNode
}

export function PanelTabsDemo({
  tab: initial = 'changes',
  tabs = panelTabs,
  compact,
  changes = { kind: 'ready', files: countedFiles },
  files,
  tasks
}: PanelTabsDemoProps) {
  const [tab, setTab] = useState(initial)
  return (
    <PanelTabs
      tabs={tabs}
      tab={tab}
      onTabChange={setTab}
      compact={compact}
      onClose={ignore}
      actions={
        tab === 'changes' ? (
          <IconButton size="sm" label="Refresh changes" onClick={ignore} className="text-muted-foreground">
            <RefreshCw />
          </IconButton>
        ) : null
      }
      panels={{
        changes: <ChangesPanel workspace inTab state={changes} onClose={ignore} onRetry={ignore} />,
        files: files ?? (
          <FilesTab
            layout="drill-in"
            rootName="sphyrna-v2"
            tree={{ kind: 'ready', rows: treeRows }}
            onRefresh={ignore}
            onCollapseAll={ignore}
          />
        ),
        tasks: tasks ?? (
          <BackgroundTaskList
            tasks={backgroundTasks}
            onExpandedChange={ignore}
            onStop={ignore}
            onStopAll={ignore}
            onShowInConversation={ignore}
          />
        )
      }}
    />
  )
}
