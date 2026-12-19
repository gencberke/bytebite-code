import { changedFilesSummary } from '@/components/side-panel/panel-tool-wording'
import { ArrowRotateCwIcon, BranchIcon, ExclamationMarkCircleIcon, TextWrapIcon } from '@/components/ui/icons'
import { Fragment, useCallback, useState, type ReactNode } from 'react'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { ChangedFileSection } from './changed-file-section'
import { deferComponent } from '@/lib/defer-component'
import type { DiffCommentSelection } from '../session-timeline/diff-comment-selection'
import type { ChangedFileView, ChangesState, DiffCommentView } from './changes-view'
import { changeLayerHeadings } from './changes-wording'
import { ScrollViewContext } from '@/lib/near-scroll-view'

const CommentEditor = deferComponent(
  () => import('./diff-comment-editor').then(({ DiffCommentEditor }) => DiffCommentEditor),
  <PendingIcon />
)

type ChangesPanelProps = {
  draftAvailable?: boolean
  onAddComment?: (comment: DiffCommentView) => boolean
  state: ChangesState
  visible?: boolean
  branch?: string
  onRetry?: () => void
  onOpenFile?: (path: string, deleted: boolean) => void
}

/**
 * The workspace's current uncommitted files (D-43), under the side panel's tab strip, which
 * supplies the header and its actions (Refresh, Close).
 */
export function ChangesPanel({
  state,
  onRetry,
  onOpenFile,
  onAddComment,
  draftAvailable = true,
  visible = true,
  branch
}: ChangesPanelProps) {
  const files = state.kind === 'ready' ? state.files : []
  const [editor, setEditor] = useState<{
    file: ChangedFileView
    trigger: HTMLButtonElement | null
    selection?: DiffCommentSelection
  }>()
  const openComment = useCallback(
    (file: ChangedFileView, trigger: HTMLButtonElement | null, selection?: DiffCommentSelection) =>
      setEditor({ file, trigger, selection }),
    []
  )
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set())
  const [wrap, setWrap] = useState(true)
  const [scrollView, setScrollView] = useState<HTMLDivElement | null>(null)
  if (!visible) return null
  const identity = (file: (typeof files)[number]) => file.id ?? file.path
  const allCollapsed = files.length > 0 && files.every((file) => collapsed.has(identity(file)))
  const fileCount = new Set(files.map((file) => file.path)).size
  const additions = files.reduce((sum, file) => sum + file.additions, 0)
  const deletions = files.reduce((sum, file) => sum + file.deletions, 0)
  const completeCounts = state.kind === 'ready' && !state.truncated && files.every((file) => !file.availability)

  return (
    <div data-slot="changes-panel" className="flex min-h-0 flex-1 flex-col">
      {state.kind === 'ready' && state.truncated ? (
        <p role="status" className="px-3 py-2 text-xs text-muted-foreground">
          Showing the first 200 change entries. More changes are outside this preview.
        </p>
      ) : null}

      <div ref={setScrollView} className="min-h-0 flex-1 overflow-y-auto px-3 pb-4">
        {state.kind === 'ready' && files.length > 0 && (
          <>
            <div className="flex items-center gap-2 px-1 pt-3">
              <h2 className="min-w-0 flex-1 text-reading font-medium">Uncommitted changes</h2>
              <Button
                variant="ghost"
                size="xs"
                className="shrink-0 text-muted-foreground"
                aria-label={allCollapsed ? 'Expand all' : 'Collapse all'}
                onClick={() => setCollapsed(new Set(allCollapsed ? [] : files.map(identity)))}
              >
                {allCollapsed ? 'Expand all' : 'Collapse all'}
              </Button>
              <PanelIconButton
                label={wrap ? 'Do not wrap lines' : 'Wrap lines'}
                pressed={wrap}
                onClick={() => setWrap(!wrap)}
              >
                <TextWrapIcon />
              </PanelIconButton>
            </div>
            <div className="flex items-center gap-2 px-1 pt-1 pb-4 text-xs text-muted-foreground">
              {branch && <BranchIcon className="size-3.5 shrink-0" />}
              <span className="min-w-0 flex-1 truncate" title={branch}>
                {branch}
              </span>
              <span className="tabular-nums">{changedFilesSummary(fileCount, state.truncated)}</span>
              {completeCounts && <ChangeCounts additions={additions} deletions={deletions} />}
            </div>
          </>
        )}
        <ScrollViewContext.Provider value={scrollView}>
          {state.kind === 'loading' ? (
            <PanelMessage>
              <PendingIcon />
              Loading changes
            </PanelMessage>
          ) : state.kind === 'error' || state.kind === 'unavailable' ? (
            <PanelMessage>
              <ExclamationMarkCircleIcon className="size-4 text-destructive" />
              <span>{state.message}</span>
              {onRetry ? (
                <Button variant="ghost" size="sm" onClick={onRetry}>
                  Retry
                </Button>
              ) : null}
            </PanelMessage>
          ) : state.kind === 'no-git' || state.kind === 'platform-unavailable' ? (
            <div className="flex flex-col items-start gap-3 px-3 py-4 text-xs text-muted-foreground">
              <p>{state.kind === 'no-git' ? 'This folder is not a Git repository.' : state.message}</p>
            </div>
          ) : files.length === 0 ? (
            <PanelMessage>No changes to display</PanelMessage>
          ) : (
            layerGroups(files).map(({ layer, files: group }) => (
              <Fragment key={layer ?? ''}>
                {layer ? (
                  <h3 className="flex h-control-xs items-center px-1 pt-2 text-xs font-medium text-muted-foreground">
                    {changeLayerHeadings[layer] ?? layer}
                  </h3>
                ) : null}
                {group.map((file) => (
                  <ChangedFileSection
                    key={identity(file)}
                    file={file}
                    onComment={onAddComment && file.layer ? openComment : undefined}
                    wrap={wrap}
                    expanded={!collapsed.has(identity(file))}
                    onExpandedChange={(open) =>
                      setCollapsed((current) => {
                        const next = new Set(current)
                        if (open) next.delete(identity(file))
                        else next.add(identity(file))
                        return next
                      })
                    }
                    onOpenFile={onOpenFile ? () => onOpenFile(file.path, file.change === 'deleted') : undefined}
                  />
                ))}
              </Fragment>
            ))
          )}
        </ScrollViewContext.Provider>
      </div>
      {editor && (
        <CommentEditor
          file={editor.file}
          trigger={editor.trigger}
          draftAvailable={draftAvailable && !!onAddComment}
          selection={editor.selection}
          changed={!files.some((file) => identity(file) === identity(editor.file) && file.patch === editor.file.patch)}
          add={onAddComment ?? (() => false)}
          close={() => setEditor(undefined)}
        />
      )}
    </div>
  )
}

const layerOrder = Object.keys(changeLayerHeadings)

/** Files by Git layer in the headings' order, unknown layers last; files without a layer form one unheaded group. */
function layerGroups(files: ChangedFileView[]) {
  const groups = new Map<string | undefined, ChangedFileView[]>()
  for (const file of files) {
    const group = groups.get(file.layer)
    if (group) group.push(file)
    else groups.set(file.layer, [file])
  }
  const rank = (layer: string | undefined) => {
    const index = layer === undefined ? -1 : layerOrder.indexOf(layer)
    return layer !== undefined && index < 0 ? layerOrder.length : index
  }
  return [...groups].sort(([left], [right]) => rank(left) - rank(right)).map(([layer, files]) => ({ layer, files }))
}

function PanelMessage({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-full min-h-40 items-center justify-center gap-2 px-6 text-center text-row text-muted-foreground">
      {children}
    </div>
  )
}

/** A busy refresh keeps its place in the tab order: it says it is busy and ignores another press. */
export function ChangesRefreshButton({ refreshing, onRefresh }: { refreshing: boolean; onRefresh: () => void }) {
  return (
    <PanelIconButton size="sm" label="Refresh changes" busy={refreshing} onClick={() => !refreshing && onRefresh()}>
      {refreshing ? <PendingIcon /> : <ArrowRotateCwIcon />}
    </PanelIconButton>
  )
}

/** The panel's header takes the titlebar's 28 px controls; the bar under it the 24 px step. */
function PanelIconButton({
  label,
  size = 'xs',
  pressed,
  onClick,
  children,
  busy
}: {
  label: string
  size?: 'xs' | 'sm'
  pressed?: boolean
  onClick: () => void
  children: ReactNode
  busy?: boolean
}) {
  return (
    <IconButton
      size={size}
      label={label}
      aria-pressed={pressed}
      aria-busy={busy || undefined}
      onClick={onClick}
      className="text-muted-foreground"
    >
      {children}
    </IconButton>
  )
}
