import { ChevronRight, Folder, GitBranch, Info } from 'lucide-react'
import type { ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { IconButton } from '@/components/ui/icon-button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import type { SessionInspectorView } from './session-inspector-view'

const CRITICAL = 0.9

type SessionInspectorProps = {
  view: SessionInspectorView
  onOpenChanges?: () => void
  onOpenTasks?: () => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/**
 * Pending design (GEN-250, D-62): what this Session works with, at a glance, from a control
 * at the right end of the window bar beside the side panel's. Changes and Background tasks
 * open their tabs. The trigger is a button, so it opens from the keyboard; Escape closes the
 * popover and focus returns to the trigger.
 */
export function SessionInspector({ view, onOpenChanges, onOpenTasks, defaultOpen }: SessionInspectorProps) {
  return (
    <Popover defaultOpen={defaultOpen}>
      <PopoverTrigger asChild>
        <IconButton label="Session details" className="text-muted-foreground">
          <Info />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        aria-label="Session details"
        className="flex w-96 flex-col gap-1 p-1"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
        // A fixture shows the popover at rest; opened from the keyboard, focus moves into it.
        onOpenAutoFocus={defaultOpen ? stayOpen : undefined}
      >
        <Workspace view={view} />
        <Line label="Model">
          <span className="flex min-w-0 items-center gap-1.5">
            <ProviderMark provider={view.provider} className="text-foreground" />
            <span className="truncate text-row text-foreground">{view.model}</span>
          </span>
        </Line>
        <Context view={view} />
        <Changes view={view} onOpen={onOpenChanges} />
        <Tasks view={view} onOpen={onOpenTasks} />
      </PopoverContent>
    </Popover>
  )
}

/** One fact: a quiet label, then its value, on the rows' shared left edges. */
function Line({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-h-control-md items-start gap-3 px-2 py-1.5">
      <span className="w-28 shrink-0 text-xs leading-5 text-muted-foreground">{label}</span>
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">{children}</div>
    </div>
  )
}

/** A fact that opens its tab: the whole row acts, with a chevron to say so. */
function OpenLine({
  label,
  name,
  onOpen,
  children
}: {
  label: string
  name: string
  onOpen: () => void
  children: ReactNode
}) {
  return (
    <RowButton aria-label={name} onClick={onOpen} className="min-h-control-md items-start gap-3 px-2 py-1.5">
      <span className="w-28 shrink-0 text-xs leading-5 text-muted-foreground">{label}</span>
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">{children}</span>
      <ChevronRight aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
    </RowButton>
  )
}

function Workspace({ view }: { view: SessionInspectorView }) {
  const { workspace } = view
  return (
    <Line label="Workspace">
      <span title={workspace.path} className="flex min-w-0 items-center gap-1.5 text-row text-foreground">
        <Folder aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
        <span className="truncate">{workspace.name}</span>
      </span>
      {workspace.git === 'none' ? (
        <span className="text-xs text-muted-foreground">No Git</span>
      ) : (
        <span className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
          <GitBranch aria-hidden="true" className="size-3.5 shrink-0" />
          <span className="sr-only">Branch</span>
          <span className="truncate font-mono">{workspace.git.branch}</span>
        </span>
      )}
    </Line>
  )
}

function Context({ view }: { view: SessionInspectorView }) {
  const usage = view.context
  if (!usage) {
    return (
      <Line label="Context">
        <span className="text-row text-muted-foreground">Not reported yet</span>
      </Line>
    )
  }
  const fraction = usage.fraction === undefined ? undefined : Math.min(Math.max(usage.fraction, 0), 1)
  const percent = fraction === undefined ? undefined : Math.round(fraction * 100)
  const critical = fraction !== undefined && fraction >= CRITICAL
  return (
    <Line label="Context">
      {percent === undefined ? null : (
        <span className="flex items-center gap-2">
          <span className={cn('text-row text-foreground tabular-nums', critical && 'text-destructive')}>
            {percent}%
          </span>
          <span
            role="meter"
            aria-label="Context used"
            aria-valuenow={percent}
            aria-valuemin={0}
            aria-valuemax={100}
            className="h-1.5 flex-1 overflow-hidden rounded-full bg-muted"
          >
            <span
              className={cn('block h-full rounded-full bg-foreground', critical && 'bg-destructive')}
              style={{ width: `${percent}%` }}
            />
          </span>
        </span>
      )}
      <span className="text-xs text-muted-foreground tabular-nums">
        {usage.windowLabel ? `${usage.usedLabel} of ${usage.windowLabel} tokens` : `${usage.usedLabel} tokens`}
        {usage.estimated ? ' (estimated)' : ''}
      </span>
    </Line>
  )
}

function Changes({ view, onOpen }: { view: SessionInspectorView; onOpen?: () => void }) {
  const { files, additions, deletions } = view.changes
  if (files === 0 || !onOpen) {
    return (
      <Line label="Changes">
        <span className="text-row text-muted-foreground">{files === 0 ? 'No changes' : filesLabel(files)}</span>
      </Line>
    )
  }
  return (
    <OpenLine label="Changes" name={`Open Changes, ${filesLabel(files)}`} onOpen={onOpen}>
      <span className="flex items-center gap-2 text-row text-foreground tabular-nums">
        {filesLabel(files)}
        {additions !== undefined && deletions !== undefined ? (
          <ChangeCounts additions={additions} deletions={deletions} />
        ) : null}
      </span>
    </OpenLine>
  )
}

function Tasks({ view, onOpen }: { view: SessionInspectorView; onOpen?: () => void }) {
  const { running, labels } = view.tasks
  if (running === 0 || !onOpen) {
    return (
      <Line label="Background tasks">
        <span className="text-row text-muted-foreground">{running === 0 ? 'None running' : `${running} running`}</span>
      </Line>
    )
  }
  return (
    <OpenLine label="Background tasks" name={`Open Background tasks, ${running} running`} onOpen={onOpen}>
      <span className="text-row text-foreground tabular-nums">{running} running</span>
      {labels.slice(0, 2).map((label) => (
        <span
          key={label.text}
          title={label.text}
          className={cn('truncate text-xs text-muted-foreground', label.kind === 'command' && 'font-mono')}
        >
          {label.text}
        </span>
      ))}
    </OpenLine>
  )
}

const filesLabel = (files: number) => (files === 1 ? '1 file' : `${files} files`)

const stayOpen = (event: Event) => event.preventDefault()
