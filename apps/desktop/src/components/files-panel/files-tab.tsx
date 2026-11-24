import { ChevronsDownUp, RefreshCw } from 'lucide-react'
import { IconButton } from '@/components/ui/icon-button'
import { FileTree } from './file-tree'
import { FileViewer } from './file-viewer'
import type { FileTreeState, FileViewerView } from './files-view'

/** At this panel width and above, the split layout shows the tree beside the file. */
export const FILES_SPLIT_MIN_WIDTH = 720

type FilesTabProps = {
  /**
   * Two pending variants (GEN-250). Drill-in: the tree fills the tab, a file replaces it, Back
   * returns to the tree as it was. Split: the tree beside the file from 720 px, drill-in below.
   */
  layout: 'drill-in' | 'split'
  /** The panel is at least `FILES_SPLIT_MIN_WIDTH` wide. */
  wide?: boolean
  /** The workspace folder's name, at the head of the tree. */
  rootName: string
  tree: FileTreeState
  /** The open file, if any. In drill-in it fills the tab. */
  file?: FileViewerView
  compact?: boolean
  onBack?: () => void
  onRefresh?: () => void
  onCollapseAll?: () => void
}

/** Pending design (GEN-250, D-62): the side panel's Files tab. */
export function FilesTab({
  layout,
  wide = false,
  rootName,
  tree,
  file,
  compact = false,
  onBack,
  onRefresh,
  onCollapseAll
}: FilesTabProps) {
  const ignore = () => undefined
  const viewer = (back?: () => void) =>
    file ? (
      <FileViewer
        view={file}
        compact={compact}
        onBack={back}
        onWrapChange={ignore}
        onModeChange={ignore}
        onOpenInEditor={ignore}
        onRetry={ignore}
      />
    ) : null
  const treeArea = (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex h-control-md shrink-0 items-center gap-1 border-b border-border pr-1.5 pl-3">
        <span title={rootName} className="min-w-0 flex-1 truncate text-xs text-muted-foreground">
          {rootName}
        </span>
        {onRefresh ? (
          <IconButton size="xs" label="Refresh files" onClick={onRefresh} className="text-muted-foreground">
            <RefreshCw />
          </IconButton>
        ) : null}
        {onCollapseAll && tree.kind === 'ready' ? (
          <IconButton size="xs" label="Collapse all folders" onClick={onCollapseAll} className="text-muted-foreground">
            <ChevronsDownUp />
          </IconButton>
        ) : null}
      </div>
      <FileTree state={tree} onToggle={ignore} onOpen={ignore} onRetry={ignore} onRetryFolder={ignore} />
    </div>
  )

  if (layout === 'split' && wide) {
    return (
      <div data-slot="files-tab" data-layout="split" className="flex min-h-0 flex-1">
        {/* The tree and the file share the panel's tone, so a one-sided rule parts them. */}
        <div className="flex w-64 shrink-0 flex-col border-r border-border">{treeArea}</div>
        {file ? (
          viewer()
        ) : (
          <div className="flex min-w-0 flex-1 items-center justify-center bg-editor-surface px-6 text-center text-row text-muted-foreground">
            Choose a file to see it here.
          </div>
        )}
      </div>
    )
  }
  return (
    <div data-slot="files-tab" data-layout="drill-in" className="flex min-h-0 flex-1 flex-col">
      {file ? viewer(onBack) : treeArea}
    </div>
  )
}
