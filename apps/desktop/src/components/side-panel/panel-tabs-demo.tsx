// Fixture support (GEN-250): the tabbed side panel assembled from its tabs' composites,
// with local state so tabs open, switch and close in the gallery.
import { ArrowRotateCwIcon, ChevronDownUpIcon } from '@/components/ui/icons'
import { useState } from 'react'
import { ChangesPanel } from '@/components/changes-panel/changes-panel'
import type { ChangesState } from '@/components/changes-panel/changes-view'
import { FileBrowser } from '@/components/files-panel/file-browser'
import { FileTree } from '@/components/files-panel/file-tree'
import { FileViewer } from '@/components/files-panel/file-viewer'
import { textFile, treeRows } from '@/components/files-panel/files-samples'
import type { FileTreeState, FileViewerView } from '@/components/files-panel/files-view'
import { IconButton } from '@/components/ui/icon-button'
import { PanelOpenPage } from './panel-open-page'
import { PanelTabs } from './panel-tabs'
import {
  changesTab,
  countedFiles,
  filesTab,
  openItems as defaultOpenItems,
  openTab,
  usualTabs
} from './panel-tabs-samples'
import type { PanelOpenItemView, PanelTabView } from './panel-tabs-view'

const ignore = () => undefined

type PanelTabsDemoProps = {
  tabs?: PanelTabView[]
  current?: string
  changes?: ChangesState
  tree?: FileTreeState
  /** What every file tab shows. */
  file?: FileViewerView
  openItems?: PanelOpenItemView[]
  /** The panel's own close control, for a fixture whose shell can hide the panel. */
  onClosePanel?: () => void
}

export function PanelTabsDemo({
  tabs: initialTabs = usualTabs,
  current: initial = initialTabs[0]?.id ?? 'new',
  changes = { kind: 'ready', files: countedFiles },
  tree = { kind: 'ready', rows: treeRows },
  file = textFile,
  openItems = defaultOpenItems,
  onClosePanel = ignore
}: PanelTabsDemoProps) {
  const [tabs, setTabs] = useState(initialTabs.length ? initialTabs : [openTab])
  const [current, setCurrent] = useState(initial)
  const shown = tabs.find((tab) => tab.id === current) ?? tabs[0] ?? openTab
  const show = (tab: PanelTabView) => {
    setTabs((open) => (open.some((entry) => entry.id === tab.id) ? open : [...open, tab]))
    setCurrent(tab.id)
  }
  const close = (id: string) => {
    const index = tabs.findIndex((tab) => tab.id === id)
    const rest = tabs.filter((tab) => tab.id !== id)
    setTabs(rest.length ? rest : [openTab])
    if (id === current) setCurrent((rest[index] ?? rest[index - 1] ?? openTab).id)
  }
  const refresh = (label: string) => (
    <IconButton size="sm" label={label} onClick={ignore} className="text-muted-foreground">
      <ArrowRotateCwIcon />
    </IconButton>
  )
  return (
    <PanelTabs
      tabs={tabs}
      currentId={shown.id}
      onSelect={setCurrent}
      onCloseTab={close}
      onNewTab={() => show(openTab)}
      onClosePanel={onClosePanel}
      actions={shown.kind === 'changes' ? refresh('Refresh changes') : null}
    >
      {shown.kind === 'changes' ? (
        <ChangesPanel state={changes} onRetry={ignore} />
      ) : shown.kind === 'files' ? (
        <FileBrowser
          actions={
            <>
              {refresh('Refresh files')}
              <IconButton size="sm" label="Collapse all folders" onClick={ignore} className="text-muted-foreground">
                <ChevronDownUpIcon />
              </IconButton>
            </>
          }
          load={async () => ({
            files:
              tree.kind === 'ready'
                ? tree.rows.filter((row) => row.kind === 'file' && !row.action && !row.unavailable).map((row) => row.id)
                : [],
            folders: [],
            partial: true
          })}
          onOpen={(path) => show({ kind: 'file', title: path.split('/').at(-1)!, id: path, path })}
        >
          <FileTree state={tree} onToggle={ignore} onOpen={ignore} onRetry={ignore} onRetryFolder={ignore} />
        </FileBrowser>
      ) : shown.kind === 'file' ? (
        <FileViewer
          view={{ ...file, path: shown.path }}
          onWrapChange={ignore}
          onModeChange={ignore}
          onOpenInEditor={ignore}
          onRetry={ignore}
        />
      ) : (
        <PanelOpenPage items={openItems} onOpen={(id) => show(id === 'changes' ? changesTab : filesTab)} />
      )}
    </PanelTabs>
  )
}
