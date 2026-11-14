import { CircleAlert, CornerDownRight, LoaderCircle, Play, Square } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { QueuedMessages } from './queued-messages'
import type { WorkControlView } from './work-control-view'

/** Pending design: captured queue choices, explicit resume and an observable steer receipt. */
export function WorkControlDock({
  view,
  onResume,
  onDelete,
  onSteer,
  onStop
}: {
  view: WorkControlView
  onResume(): void
  onDelete(id: string): void
  onSteer(id: string): void
  onStop(): void
}) {
  return (
    <section data-slot="work-control" className="flex flex-col gap-2 text-xs text-chat-foreground-faint">
      <QueuedMessages messages={view.messages} canSteer={view.canSteer} onDelete={onDelete} onSteer={onSteer} />
      {(view.paused ?? !!view.pausedReason) && view.messages.length ? (
        <div
          className="flex items-center justify-between gap-3 rounded-md border bg-card px-3 py-2 text-card-foreground"
          role="status"
        >
          <div className="min-w-0">
            <p className="font-medium">Queue paused</p>
            <p className="mt-0.5 text-muted-foreground">{view.pausedReason ?? 'Resume queued work when ready.'}</p>
            {view.activeLabel ? <p className="mt-0.5 text-muted-foreground">Resume after current work ends.</p> : null}
          </div>
          <Button size="xs" variant="outline" onClick={onResume} disabled={!!view.activeLabel}>
            <Play />
            Resume
          </Button>
        </div>
      ) : null}
      {view.steer ? (
        <div
          data-steer-status={view.steer.status}
          className="flex items-start gap-1.5 rounded-md border border-chat-border px-3 py-2"
          role="status"
        >
          {view.steer.status === 'submitting' ? (
            <LoaderCircle className="mt-0.5 size-3.5 shrink-0 motion-safe:animate-spin" />
          ) : view.steer.status === 'applied' ? (
            <CornerDownRight className="mt-0.5 size-3.5 shrink-0" />
          ) : (
            <CircleAlert className="mt-0.5 size-3.5 shrink-0 text-chat-warning" />
          )}
          <div className="min-w-0">
            <p className="font-medium">
              {view.steer.status === 'submitting'
                ? 'Sending guidance…'
                : view.steer.status === 'applied'
                  ? 'Guidance applied to current work'
                  : view.steer.status === 'uncertain'
                    ? 'Guidance delivery unconfirmed'
                    : 'Guidance was not applied'}
            </p>
            <p className="truncate">{view.steer.text}</p>
            {view.steer.reason ? <p className="mt-0.5 text-chat-warning">{view.steer.reason}</p> : null}
          </div>
        </div>
      ) : null}
      <div className="flex items-center justify-between gap-2 px-1" data-slot="work-options-status">
        <div className="min-w-0 space-y-0.5">
          {view.activeLabel ? (
            <p className="truncate" title={view.activeLabel}>
              Current work: {view.activeLabel}
            </p>
          ) : null}
          <p className="truncate" title={view.nextLabel}>
            Next turn: {view.nextLabel}
          </p>
          {view.activeLabel && !view.canSteer ? (
            <p>Steering is unavailable for this work. Queue a follow-up instead.</p>
          ) : null}
        </div>
        {view.stopVisible ? (
          <Button size="xs" variant="outline" onClick={onStop}>
            <Square className="size-3 fill-current" />
            Stop
          </Button>
        ) : null}
      </div>
    </section>
  )
}
