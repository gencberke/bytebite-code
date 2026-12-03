import { BranchIcon, FolderIcon, InfoIcon } from '@/components/ui/icons'
import { useRef, type ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { BackgroundTaskMark } from '@/components/session-timeline/background-task-row'
import { IconButton } from '@/components/ui/icon-button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import { BackgroundTaskRows, ChangesRow, ContextRow, InspectorRow as Row } from './session-inspector-rows'
import type { SessionInspectorView } from './session-inspector-view'

type SessionInspectorProps = {
  view: SessionInspectorView
  open?: boolean
  onOpenChange?: (open: boolean) => void
  onOpenChanges?: () => void
  /** Supplies the disclosure after its Turn has loaded, or reports an unavailable row. */
  onShowTask?: (id: string, finish: (disclosure?: HTMLButtonElement) => void) => void
  onStopTask?: (id: string) => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/**
 * The Session at a glance, from the window bar's end, after the
 * Codex app's popover (owner reference, 2026-11-24): short sections of single rows, each a quiet
 * glyph, its text and a quiet value at its end. It is where a Session's background tasks are
 * listed; while one runs, the trigger carries the ring, so the state shows without opening it.
 * Rows open nothing here: Changes opens its tab, a task scrolls to its row in the conversation.
 */
export function SessionInspector({
  view,
  open,
  onOpenChange,
  onOpenChanges,
  onShowTask,
  onStopTask,
  defaultOpen
}: SessionInspectorProps) {
  const taskDisclosure = useRef<HTMLButtonElement | undefined>(undefined)
  const running = view.tasks.live.length
  return (
    // Its content unmounts on close, so a task's "finding" line resets with it.
    <Popover open={open} onOpenChange={onOpenChange} defaultOpen={defaultOpen}>
      <PopoverTrigger asChild>
        <IconButton
          label={running ? `Session details, ${tasksLabel(running)}` : 'Session details'}
          tooltip="Session details"
          className={cn('text-muted-foreground', running && 'w-auto gap-1.5 px-2 tabular-nums')}
        >
          {running ? (
            <>
              <BackgroundTaskMark />
              <span aria-hidden="true">{running}</span>
            </>
          ) : (
            <InfoIcon />
          )}
        </IconButton>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        aria-label="Session details"
        className="flex w-72 flex-col p-1"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
        // A fixture shows the popover at rest; opened from the keyboard, focus moves into it.
        onCloseAutoFocus={(event) => {
          const disclosure = taskDisclosure.current
          taskDisclosure.current = undefined
          if (!disclosure?.isConnected) return
          event.preventDefault()
          disclosure.focus({ preventScroll: true })
        }}
        onOpenAutoFocus={defaultOpen ? stayOpen : undefined}
      >
        <Section label="Workspace">
          <Workspace view={view} />
          {view.workspace.git === 'none' ? null : <ChangesRow view={view} onOpen={onOpenChanges} />}
        </Section>
        {running || view.tasks.ended ? (
          <Section label="Background tasks">
            <BackgroundTaskRows
              tasks={view.tasks}
              onShowTask={onShowTask}
              onStopTask={onStopTask}
              onFound={(disclosure) => {
                taskDisclosure.current = disclosure
                onOpenChange?.(false)
              }}
            />
          </Section>
        ) : null}
        <Section label="Model">
          <Row icon={<ProviderMark provider={view.provider} className="size-4 items-center justify-center" />}>
            <span className="min-w-0 truncate">{view.model}</span>
          </Row>
          <ContextRow view={view} />
        </Section>
      </PopoverContent>
    </Popover>
  )
}

/** Each section after the first starts under a hairline, as a menu's groups do. */
function Section({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section
      aria-label={label}
      className="flex flex-col not-first:mt-1 not-first:border-t not-first:border-border not-first:pt-1"
    >
      <h3 className="menu-label">{label}</h3>
      {children}
    </section>
  )
}

function Workspace({ view }: { view: SessionInspectorView }) {
  const { workspace } = view
  const git = workspace.git
  return (
    <Row
      icon={git === 'none' ? <FolderIcon /> : <BranchIcon />}
      trailing={git === 'none' ? <span className="shrink-0 text-xs text-muted-foreground">No Git</span> : null}
    >
      <span title={workspace.path} className="max-w-full shrink-0 truncate">
        {workspace.name}
      </span>
      {git === 'none' ? null : (
        <span title={git.branch} className="min-w-0 truncate text-muted-foreground">
          <span className="sr-only">on branch </span>
          {git.branch}
        </span>
      )}
    </Row>
  )
}

export const tasksLabel = (n: number) => (n === 1 ? '1 background task' : `${n} background tasks`)

const stayOpen = (event: Event) => event.preventDefault()
