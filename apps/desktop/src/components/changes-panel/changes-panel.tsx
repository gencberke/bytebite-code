import {
  ChevronDown,
  ChevronsDownUp,
  ChevronsUpDown,
  CircleAlert,
  GitBranchPlus,
  Loader2,
  RotateCcw,
  TextWrap,
  X
} from 'lucide-react'
import { useState, type ReactNode } from 'react'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { ChangedFileSection } from './changed-file-section'
import type { ChangeScopeView, ChangesState } from './changes-view'
import { RevertDialog } from './revert-dialog'

type ChangesPanelProps = {
  notice?: ReactNode
  state: ChangesState
  scopes: ChangeScopeView[]
  scopeId: string
  onScopeChange: (id: string) => void
  onClose: () => void
  onRevert?: (scopeId: string) => void
  onInspectRevert?: (scopeId: string) => void
  onInitializeGit?: () => void
  onRetry?: () => void
  onLoadDiff?: (path: string) => void
}

/**
 * The session's workspace changes in the right panel (C2): all of them or one turn's, file by
 * file, with sticky headers. A turn can be reverted from here (C3). Without Git there are no
 * checkpoints, so the panel explains that and offers to initialize Git (D-8, answer 9).
 */
export function ChangesPanel({
  notice,
  state,
  scopes,
  scopeId,
  onScopeChange,
  onClose,
  onRevert,
  onInspectRevert,
  onInitializeGit,
  onRetry,
  onLoadDiff
}: ChangesPanelProps) {
  const scope = scopes.find((candidate) => candidate.id === scopeId) ?? scopes[0]
  const files = state.kind === 'ready' ? state.files : []
  const [collapsed, setCollapsed] = useState<string[]>([])
  const [wrap, setWrap] = useState(true)
  const [confirmingRevert, setConfirmingRevert] = useState(false)
  const allCollapsed = files.length > 0 && files.every((file) => collapsed.includes(file.path))
  const additions = files.reduce((sum, file) => sum + file.additions, 0)
  const deletions = files.reduce((sum, file) => sum + file.deletions, 0)

  return (
    <div data-slot="changes-panel" className="flex min-h-0 flex-1 flex-col">
      <header data-tauri-drag-region className="flex h-9 shrink-0 items-center gap-1 pr-1.5 pl-3">
        <span className="text-2xs font-semibold tracking-wider text-sidebar-secondary-foreground uppercase">
          Changes
        </span>
        {state.kind === 'no-git' || !scope ? null : (
          <DropdownMenu modal={false}>
            <DropdownMenuTrigger asChild>
              <Button variant="ghost" size="xs" className="ml-1 max-w-48">
                <span className="truncate">{scope.label}</span>
                <ChevronDown />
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
        <PanelIconButton label="Close changes" onClick={onClose}>
          <X />
        </PanelIconButton>
      </header>

      {notice}

      {state.kind === 'ready' && (files.length > 0 || (scope?.revertible && onInspectRevert)) ? (
        <div className="flex h-8 shrink-0 items-center gap-2 border-y border-sidebar-border pr-1.5 pl-3 text-xs text-sidebar-secondary-foreground">
          <span className="tabular-nums">{files.length === 1 ? '1 file' : `${files.length} files`}</span>
          <ChangeCounts additions={additions} deletions={deletions} />
          <div className="flex-1" />
          {scope?.revertible && (onRevert || onInspectRevert) ? (
            <Button
              variant="ghost"
              size="xs"
              onClick={() => (onInspectRevert ? onInspectRevert(scope.id) : setConfirmingRevert(true))}
            >
              <RotateCcw />
              Revert…
            </Button>
          ) : null}
          <PanelIconButton
            label={allCollapsed ? 'Expand all' : 'Collapse all'}
            onClick={() => setCollapsed(allCollapsed ? [] : files.map((file) => file.path))}
          >
            {allCollapsed ? <ChevronsUpDown /> : <ChevronsDownUp />}
          </PanelIconButton>
          <PanelIconButton
            label={wrap ? 'Do not wrap lines' : 'Wrap lines'}
            pressed={wrap}
            onClick={() => setWrap(!wrap)}
          >
            <TextWrap />
          </PanelIconButton>
        </div>
      ) : null}

      <div className="min-h-0 flex-1 overflow-y-auto bg-editor-surface text-foreground">
        {state.kind === 'loading' ? (
          <PanelMessage>
            <Loader2 className="size-4 animate-spin" />
            Loading changes
          </PanelMessage>
        ) : state.kind === 'error' ? (
          <PanelMessage>
            <CircleAlert className="size-4 text-destructive" />
            <span>{state.message}</span>
            {onRetry ? (
              <Button variant="ghost" size="xs" onClick={onRetry}>
                Retry
              </Button>
            ) : null}
          </PanelMessage>
        ) : state.kind === 'no-git' ? (
          <div className="flex flex-col items-start gap-3 px-3 py-4 text-xs text-muted-foreground">
            <p>
              Changes per turn need Git. This folder is not a Git repository, so no checkpoints were taken and turns
              cannot be reverted.
            </p>
            {onInitializeGit ? (
              <Button variant="outline" size="xs" onClick={onInitializeGit}>
                <GitBranchPlus />
                Initialize Git
              </Button>
            ) : null}
          </div>
        ) : files.length === 0 ? (
          <PanelMessage>No changes to display</PanelMessage>
        ) : (
          files.map((file) => (
            <ChangedFileSection
              key={file.path}
              file={file}
              wrap={wrap}
              expanded={!collapsed.includes(file.path)}
              onExpandedChange={(expanded) =>
                setCollapsed((current) =>
                  expanded ? current.filter((path) => path !== file.path) : [...current, file.path]
                )
              }
              onLoadDiff={onLoadDiff ? () => onLoadDiff(file.path) : undefined}
            />
          ))
        )}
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

function PanelMessage({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-full min-h-40 items-center justify-center gap-2 px-6 text-center text-sm text-muted-foreground">
      {children}
    </div>
  )
}

function PanelIconButton({
  label,
  pressed,
  onClick,
  children
}: {
  label: string
  pressed?: boolean
  onClick: () => void
  children: ReactNode
}) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label={label}
          aria-pressed={pressed}
          onClick={onClick}
          className="text-sidebar-secondary-foreground aria-pressed:bg-accent aria-pressed:text-accent-foreground"
        >
          {children}
        </Button>
      </TooltipTrigger>
      <TooltipContent side="bottom" sideOffset={4}>
        {label}
      </TooltipContent>
    </Tooltip>
  )
}
