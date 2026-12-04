import { useState } from 'react'
import { QueuedMessages } from './queued-messages'
import type { WorkControlView } from './work-control-view'

/** The queue tray on the composer, with the paused queue's Resume. */
export function QueueTray({
  view,
  held,
  onResume,
  onDelete,
  onSteer,
  onEdit,
  editing,
  onInspectAttachment
}: {
  view: WorkControlView
  held?: { reason?: string; onStopTasksAndSend(): Promise<void> }
  onResume(): void
  onDelete(id: string): void
  onSteer(id: string): void
  onEdit?(id: string): void
  editing?: { id: string; onCancel(): void }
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
      onEdit={onEdit}
      editing={editing}
      onInspectAttachment={onInspectAttachment}
      paused={
        (view.paused ?? !!view.pausedReason)
          ? { reason: view.pausedReason, onResume, resumeDisabled: view.active }
          : undefined
      }
    />
  )
}
