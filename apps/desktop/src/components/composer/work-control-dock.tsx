import { CircleAlert, CornerDownRight, Play, Square } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Spinner } from '@/components/ui/spinner'
import { QueuedMessages } from './queued-messages'
import type { WorkControlView } from './work-control-view'

/** Pending design: captured queue choices, explicit resume and an observable steer receipt. */
export function WorkControlDock({
  view,
  onResume,
  onDelete,
  onSteer,
  onInspectAttachment,
  onStop
}: {
  view: WorkControlView
  onResume(): void
  onDelete(id: string): void
  onSteer(id: string): void
  onInspectAttachment?(messageId: string, attachmentId: string): void
  onStop(): void
}) {
  return (
    <section data-slot="work-control" className="flex flex-col gap-2 text-xs text-chat-foreground-faint">
      <QueuedMessages
        messages={view.messages}
        canSteer={view.canSteer}
        onDelete={onDelete}
        onSteer={onSteer}
        onInspectAttachment={onInspectAttachment}
      />
      {(view.paused ?? !!view.pausedReason) && view.messages.length ? (
        <div className="surface-card flex items-center justify-between gap-3 px-3 py-2" role="status">
          <div className="min-w-0">
            <p className="font-medium">Queue paused</p>
            <p className="mt-0.5 text-muted-foreground">{view.pausedReason ?? 'Resume queued work when ready.'}</p>
            {view.active ? <p className="mt-0.5 text-muted-foreground">Resume after current work ends.</p> : null}
          </div>
          <Button size="sm" variant="outline" onClick={onResume} disabled={view.active}>
            <Play />
            Resume
          </Button>
        </div>
      ) : null}
      {view.steer ? (
        <div
          data-steer-status={view.steer.status}
          className="surface-card flex items-start gap-1.5 px-3 py-2 text-chat-foreground-faint"
          role="status"
        >
          {view.steer.status === 'submitting' ? (
            <Spinner className="mt-0.5 size-3.5" />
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
      {view.stopVisible ? (
        <div className="flex justify-end px-1">
          <Button size="sm" variant="outline" onClick={onStop}>
            <Square className="size-3 fill-current" />
            Stop
          </Button>
        </div>
      ) : null}
    </section>
  )
}
