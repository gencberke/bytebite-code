// Fixture support (pending proposal, GEN-289; not approved, nothing wired into the app): the
// floating layout's right side on fixed data. The Session detail cards with their rows acting on
// local state, and the side panel's tabs assembled as the app's `SidePanelPane` does.
import { useState } from 'react'
import { ChangesPanel, ChangesRefreshButton } from '@/components/changes-panel/changes-panel'
import { FileTree } from '@/components/files-panel/file-tree'
import { FileViewer } from '@/components/files-panel/file-viewer'
import { highlightedFile, treeRows } from '@/components/files-panel/files-samples'
import { SessionDetail } from '@/components/session-inspector/session-detail'
import { detail, detailChangedFiles } from '@/components/session-inspector/session-detail-samples'
import type { SessionDetailView } from '@/components/session-inspector/session-detail-view'
import { PanelOpenPage } from '@/components/side-panel/panel-open-page'
import { PanelTabs } from '@/components/side-panel/panel-tabs'
import { changesTab, filesTab, openTab, sidePanelsTab } from '@/components/side-panel/panel-tabs-samples'
import type { PanelTabView } from '@/components/side-panel/panel-tabs-view'
import { changedFilesSummary } from '@/components/side-panel/panel-tool-wording'
import { IconButton } from '@/components/ui/icon-button'
import { ArrowRotateCwIcon, ChevronDownUpIcon } from '@/components/ui/icons'

const noop = () => undefined

const changes = detail.changes as { files: number; additions: number; deletions: number }
export const changesTabHere: PanelTabView = {
  id: 'changes',
  kind: 'changes',
  title: changesTab.title,
  files: changes.files
}

/** The detail column for one view, with its rows acting on local fixture state. */
export function SessionDetailDemo({
  view = detail,
  onOpenChanges = noop
}: {
  view?: SessionDetailView
  onOpenChanges?: () => void
}) {
  return (
    <SessionDetail
      view={view}
      onOpenChanges={onOpenChanges}
      onShowTask={(_id, finish) => finish()}
      onStopTask={noop}
      onOpenSession={noop}
    />
  )
}

/** The side panel's tabs assembled as the app's `SidePanelPane` does, on fixed data. */
export function FloatingSidePanelDemo({
  tabs: initialTabs = [changesTabHere, filesTab],
  current: initial = 'changes',
  expanded,
  onClosePanel = noop
}: {
  tabs?: PanelTabView[]
  current?: string
  /** Changed files whose diff starts open. */
  expanded?: string[]
  onClosePanel?: () => void
}) {
  const [tabs, setTabs] = useState(initialTabs)
  const [current, setCurrent] = useState(initial)
  const shown = tabs.find((tab) => tab.id === current) ?? tabs[0] ?? openTab
  const show = (tab: PanelTabView) => {
    setTabs((open) => (open.some((entry) => entry.id === tab.id) ? open : [...open, tab]))
    setCurrent(tab.id)
  }
  return (
    <PanelTabs
      tabs={tabs}
      currentId={shown.id}
      onSelect={setCurrent}
      onCloseTab={(id) => setTabs((open) => open.filter((tab) => tab.id !== id))}
      onNewTab={() => show(openTab)}
      onClosePanel={onClosePanel}
      actions={
        shown.kind === 'changes' ? (
          <ChangesRefreshButton refreshing={false} onRefresh={noop} />
        ) : shown.kind === 'files' ? (
          <>
            <IconButton size="sm" label="Refresh files" onClick={noop} className="text-muted-foreground">
              <ArrowRotateCwIcon />
            </IconButton>
            <IconButton size="sm" label="Collapse all folders" onClick={noop} className="text-muted-foreground">
              <ChevronDownUpIcon />
            </IconButton>
          </>
        ) : null
      }
    >
      {shown.kind === 'changes' ? (
        <ChangesPanel
          workspace
          inTab
          state={{ kind: 'ready', files: detailChangedFiles }}
          defaultExpanded={expanded}
          onClose={noop}
          onRetry={noop}
          onOpenFile={() => show(sidePanelsTab)}
        />
      ) : shown.kind === 'files' ? (
        <FileTree
          state={{ kind: 'ready', rows: treeRows }}
          onToggle={noop}
          onOpen={() => show(sidePanelsTab)}
          onRetry={noop}
          onRetryFolder={noop}
        />
      ) : shown.kind === 'file' ? (
        <FileViewer
          view={{ ...highlightedFile, path: shown.path }}
          onWrapChange={noop}
          onModeChange={noop}
          onOpenInEditor={noop}
          onRetry={noop}
        />
      ) : (
        <PanelOpenPage
          items={[
            {
              id: 'changes',
              title: 'Changes',
              summary: changedFilesSummary(changes.files),
              counts: { additions: changes.additions, deletions: changes.deletions }
            },
            { id: 'files', title: 'Files', summary: detail.workspace.name }
          ]}
          onOpen={(id) => show(id === 'changes' ? changesTabHere : filesTab)}
        />
      )}
    </PanelTabs>
  )
}
