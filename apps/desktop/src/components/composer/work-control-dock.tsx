import { useState } from 'react'
import { ArrowCurvedRightIcon, ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { Spinner } from '@/components/ui/spinner'
import { QueuedMessages } from './queued-messages'
import type { WorkControlView } from './work-control-view'

/** The receipt of the latest steer, a card in the dock while the Turn it steered runs. */
export function SteerReceipt({ view }: { view: WorkControlView }) {
  const { steer } = view
  if (!steer) return null
  return (
    <section data-slot="work-control" className="flex flex-col gap-2 text-xs text-chat-foreground-faint">
      <div
        data-steer-status={steer.status}
        className="surface-card flex items-start gap-1.5 px-3 py-2 text-chat-foreground-faint"
        role="status"
      >
        {steer.status === 'submitting' ? (
          <Spinner className="mt-0.5 size-3.5" />
        ) : steer.status === 'applied' ? (
          <ArrowCurvedRightIcon className="mt-0.5 size-3.5 shrink-0" />
        ) : (
          <ExclamationMarkCircleIcon className="mt-0.5 size-3.5 shrink-0 text-chat-warning" />
        )}
        <div className="min-w-0">
          <p className="font-medium">
            {steer.status === 'submitting'
              ? 'Sending guidance…'
              : steer.status === 'applied'
                ? 'Guidance applied to current work'
                : steer.status === 'uncertain'
                  ? 'Guidance delivery unconfirmed'
                  : 'Guidance was not applied'}
          </p>
          <p className="truncate">{steer.text}</p>
          {steer.reason ? <p className="mt-0.5 text-chat-warning">{steer.reason}</p> : null}
        </div>
      </div>
    </section>
  )
}

/** The queue tray on the composer, with the paused queue's Resume. */
export function QueueTray({
  view,
  held,
  onResume,
  onDelete,
  onSteer,
  onInspectAttachment
}: {
  view: WorkControlView
  held?: { reason?: string; onStopTasksAndSend(): Promise<void> }
  onResume(): void
  onDelete(id: string): void
  onSteer(id: string): void
  onInspectAttachment?(messageId: string, attachmentId: string): void
}) {
  const [stoppingTasks, setStoppingTasks] = useState(false)
  return (
    <QueuedMessages
      held={
        held && {
          reason: held.reason,
          busy: stoppingTasks,
          onStopTasksAndSend: () => {
            setStoppingTasks(true)
            void held.onStopTasksAndSend().finally(() => setStoppingTasks(false))
          }
        }
      }
      messages={view.messages}
      canSteer={view.canSteer}
      onDelete={onDelete}
      onSteer={onSteer}
      onInspectAttachment={onInspectAttachment}
      paused={
        (view.paused ?? !!view.pausedReason)
          ? { reason: view.pausedReason, onResume, resumeDisabled: view.active }
          : undefined
      }
    />
  )
}
