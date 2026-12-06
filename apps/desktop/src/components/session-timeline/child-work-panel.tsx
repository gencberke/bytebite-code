import { ArrowCurvedRightIcon, StopCircleIcon } from '@/components/ui/icons'
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { ChildWorkDetails, ChildWorkMark, ChildWorkMeta } from './child-work-row'
import type { ChildWorkView } from './child-work-view'
import { childWorkKind, childWorkSettled, childWorkVisualState, childWorkWording } from './child-work-wording'

/**
 * Right side-panel detail view for a subagent (GEN-308). Opened by clicking a compact
 * `ChildWorkRow` in the parent Turn; sits inside `PanelTabs` alongside Changes and Files.
 * Holds the subagent's brief, live activity, result or failure, outcome/unreported notes,
 * usage metadata, and actions (Stop, Open Session for delegated children).
 */
export function ChildWorkPanel({
  child,
  activity,
  providerMark,
  onStop,
  onOpenSession
}: {
  child: ChildWorkView
  /** The child's own Items (tool runs, messages, awaiting requests, nested subagents). */
  activity?: ReactNode
  /** A delegated child's provider mark (GEN-69). */
  providerMark?: ReactNode
  /** Stop the subagent when it is running and stoppable. */
  onStop?: () => void
  /** Open a delegated child's own Session (GEN-69). */
  onOpenSession?: () => void
}) {
  const visual = childWorkVisualState(child.state)
  const live = !childWorkSettled(child.state)
  const canStop = Boolean(onStop && live && child.stop !== 'sent')
  return (
    <div data-slot="child-work-panel" data-child-id={child.id} className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-start justify-between gap-3 border-b border-border px-4 py-3">
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <div className="flex min-w-0 items-center gap-2">
            <ChildWorkMark state={visual} className="text-muted-foreground" />
            <span className="shrink-0 text-xs text-muted-foreground">{childWorkKind(child)}</span>
            {providerMark}
            <ChildWorkMeta child={child} className="text-muted-foreground" />
          </div>
          <h3 className="truncate text-sm font-medium text-foreground">{child.title}</h3>
        </div>
        {canStop || onOpenSession ? (
          <div className="flex shrink-0 items-center gap-1.5">
            {onOpenSession ? (
              <Button variant="outline" size="xs" onClick={onOpenSession}>
                <ArrowCurvedRightIcon aria-hidden="true" className="size-3.5" />
                {childWorkWording.openSessionLabel}
              </Button>
            ) : null}
            {canStop ? (
              <Button variant="outline" size="xs" onClick={onStop}>
                <StopCircleIcon aria-hidden="true" className="size-3.5" />
                {child.stop === 'unconfirmed' ? childWorkWording.stopAgainLabel : childWorkWording.stopLabel}
              </Button>
            ) : null}
          </div>
        ) : null}
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-3 py-3">
        <ChildWorkDetails child={child} activity={activity} />
      </div>
    </div>
  )
}
