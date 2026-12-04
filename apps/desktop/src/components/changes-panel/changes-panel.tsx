import {
  ArrowRotateCcwIcon,
  ArrowRotateCwIcon,
  BranchIcon,
  ChevronDownMdIcon,
  ChevronDownUpIcon,
  ChevronLeftMdIcon,
  ChevronUpDownIcon,
  ExclamationMarkCircleIcon,
  TextWrapIcon,
  XIcon
} from '@/components/ui/icons'
import { Fragment, useState, type ReactNode } from 'react'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'
import { Spinner } from '@/components/ui/spinner'
import { ChangedFileSection } from './changed-file-section'
import type { ChangedFileView, ChangeScopeView, ChangesState } from './changes-view'
import { changeLayerHeadings } from './changes-wording'
import { ScrollViewContext } from './near-scroll-view'
import { RevertDialog } from './revert-dialog'

type ChangesPanelProps = {
  notice?: ReactNode
  state: ChangesState
  scopes?: ChangeScopeView[]
  scopeId?: string
  onScopeChange?: (id: string) => void
  workspace?: boolean
  refreshing?: boolean
  onRefresh?: () => void
  onClose: () => void
  /** Back to the side panel's tool list. */
  onBack?: () => void
  onRevert?: (scopeId: string) => void
  onInspectRevert?: (scopeId: string) => void
  onInitializeGit?: () => void
  onRetry?: () => void
  onOpenFile?: (path: string, deleted: boolean) => void
  onLoadDiff?: (path: string) => void
  /** The side panel's tab strip supplies the header and its actions. */
  inTab?: boolean
}

/**
 * Current uncommitted files in the real app; legacy Turn scopes remain fixture-only.
 */
export function ChangesPanel({
  notice,
  state,
  scopes = [],
  scopeId,
  onScopeChange,
  onClose,
  onBack,
  onRevert,
  onInspectRevert,
  onInitializeGit,
  onRetry,
  onLoadDiff,
  onOpenFile,
  workspace = false,
  refreshing = false,
  onRefresh,
  inTab = false
}: ChangesPanelProps) {
  const scope = scopes.find((candidate) => candidate.id === scopeId) ?? scopes[0]
  const files = state.kind === 'ready' ? state.files : []
  const [collapsed, setCollapsed] = useState<string[]>([])
  const [workspaceExpanded, setWorkspaceExpanded] = useState<string[]>([])
  const [wrap, setWrap] = useState(true)
  const [confirmingRevert, setConfirmingRevert] = useState(false)
  const [scrollView, setScrollView] = useState<HTMLDivElement | null>(null)
  const identity = (file: (typeof files)[number]) => file.id ?? file.path
  const allCollapsed =
    files.length > 0 &&
    files.every((file) =>
      workspace ? !workspaceExpanded.includes(identity(file)) : collapsed.includes(identity(file))
    )
  const fileCount = new Set(files.map((file) => file.path)).size
  const additions = files.reduce((sum, file) => sum + file.additions, 0)
  const deletions = files.reduce((sum, file) => sum + file.deletions, 0)
  const completeCounts =
    !workspace || (state.kind === 'ready' && !state.truncated && files.every((file) => !file.availability))

  return (
    <div data-slot="changes-panel" className="flex min-h-0 flex-1 flex-col">
      {inTab ? null : (
        <header
          data-tauri-drag-region
          className={cn('flex h-bar shrink-0 items-center gap-1 pr-1.5', onBack ? 'pl-1.5' : 'pl-3')}
        >
          {onBack ? (
            <PanelIconButton size="sm" label="Side panel tools" onClick={onBack}>
              <ChevronLeftMdIcon />
            </PanelIconButton>
          ) : null}
          <span className="text-label text-foreground">Changes</span>
          {workspace ? <span className="ml-1 text-xs text-muted-foreground">Uncommitted</span> : null}
          {workspace || state.kind === 'no-git' || !scope || !onScopeChange ? null : (
            <DropdownMenu modal={false}>
              <DropdownMenuTrigger asChild>
                <Button variant="ghost" size="sm" className="ml-1 max-w-48">
                  <span className="truncate">{scope.label}</span>
                  <ChevronDownMdIcon />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start" className="w-56">
                <DropdownMenuRadioGroup value={scope.id} onValueChange={onScopeChange}>
                  {scopes.map((candidate) => (
                    <DropdownMenuRadioItem key={candidate.id} value={candidate.id}>
                      <span className="min-w-0 flex-1 truncate">{candidate.label}</span>
                      {candidate.detail ? (
                        <span className="text-xs text-muted-foreground">{candidate.detail}</span>
                      ) : null}
                    </DropdownMenuRadioItem>
                  ))}
                </DropdownMenuRadioGroup>
              </DropdownMenuContent>
            </DropdownMenu>
          )}
          <div data-tauri-drag-region className="flex-1 self-stretch" />
          {onRefresh ? <ChangesRefreshButton refreshing={refreshing} onRefresh={onRefresh} /> : null}
          <PanelIconButton size="sm" label="Close changes" onClick={onClose}>
            <XIcon />
          </PanelIconButton>
        </header>
      )}

      {notice}
      {state.kind === 'ready' && state.truncated ? (
        <p role="status" className="px-3 py-2 text-xs text-muted-foreground">
          Showing the first 200 change entries. More changes are outside this preview.
        </p>
      ) : null}

      {state.kind === 'ready' && (files.length > 0 || (scope?.revertible && onInspectRevert)) ? (
        <div className="flex h-control-md shrink-0 items-center gap-2 border-b border-border pr-1.5 pl-3 text-xs text-muted-foreground">
          <span className="tabular-nums">{fileCount === 1 ? '1 file' : `${fileCount} files`}</span>
          {completeCounts ? <ChangeCounts additions={additions} deletions={deletions} /> : null}
          <div className="flex-1" />
          {scope?.revertible && (onRevert || onInspectRevert) ? (
            <Button
              variant="ghost"
              size="xs"
              onClick={() => (onInspectRevert ? onInspectRevert(scope.id) : setConfirmingRevert(true))}
            >
              <ArrowRotateCcwIcon />
              Revert…
            </Button>
          ) : null}
          <PanelIconButton
            label={allCollapsed ? 'Expand all' : 'Collapse all'}
            onClick={() =>
              workspace
                ? setWorkspaceExpanded(allCollapsed ? files.map(identity) : [])
                : setCollapsed(allCollapsed ? [] : files.map(identity))
            }
          >
            {allCollapsed ? <ChevronUpDownIcon /> : <ChevronDownUpIcon />}
          </PanelIconButton>
          <PanelIconButton
            label={wrap ? 'Do not wrap lines' : 'Wrap lines'}
            pressed={wrap}
            onClick={() => setWrap(!wrap)}
          >
            <TextWrapIcon />
          </PanelIconButton>
        </div>
      ) : null}

      <div ref={setScrollView} className="min-h-0 flex-1 overflow-y-auto bg-editor-surface text-foreground">
        <ScrollViewContext.Provider value={scrollView}>
          {state.kind === 'loading' ? (
            <PanelMessage>
              <Spinner />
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
          ) : state.kind === 'no-git' ? (
            <div className="flex flex-col items-start gap-3 px-3 py-4 text-xs text-muted-foreground">
              {workspace ? (
                <p>This folder is not a Git repository.</p>
              ) : (
                <p>
                  Changes per turn need Git. This folder is not a Git repository, so no checkpoints were taken and turns
                  cannot be reverted.
                </p>
              )}
              {onInitializeGit ? (
                <Button variant="outline" size="sm" onClick={onInitializeGit}>
                  <BranchIcon />
                  Initialize Git
                </Button>
              ) : null}
            </div>
          ) : files.length === 0 ? (
            <PanelMessage>No changes to display</PanelMessage>
          ) : (
            layerGroups(files).map(({ layer, files: group }) => (
              <Fragment key={layer ?? ''}>
                {layer ? (
                  <h3 className="flex h-control-xs items-center px-3 pt-2 text-xs font-medium text-muted-foreground">
                    {changeLayerHeadings[layer] ?? layer}
                  </h3>
                ) : null}
                {group.map((file) => (
                  <ChangedFileSection
                    key={identity(file)}
                    file={file}
                    wrap={wrap}
                    expanded={
                      workspace ? workspaceExpanded.includes(identity(file)) : !collapsed.includes(identity(file))
                    }
                    onExpandedChange={(expanded) =>
                      workspace
                        ? setWorkspaceExpanded((current) =>
                            expanded ? [...current, identity(file)] : current.filter((id) => id !== identity(file))
                          )
                        : setCollapsed((current) =>
                            expanded ? current.filter((id) => id !== identity(file)) : [...current, identity(file)]
                          )
                    }
                    onOpenFile={onOpenFile ? () => onOpenFile(file.path, file.change === 'deleted') : undefined}
                    onLoadDiff={onLoadDiff ? () => onLoadDiff(file.path) : undefined}
                  />
                ))}
              </Fragment>
            ))
          )}
        </ScrollViewContext.Provider>
      </div>

      {scope?.revertible && onRevert ? (
        <RevertDialog
          open={confirmingRevert}
          onOpenChange={setConfirmingRevert}
          turnLabel={scope.label}
          onConfirm={() => onRevert(scope.id)}
        />
      ) : null}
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
  return [...groups]
    .sort(([left], [right]) => rank(left) - rank(right))
    .map(([layer, files]) => ({ layer, files }))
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
      {refreshing ? <Spinner /> : <ArrowRotateCwIcon />}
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
