import { useState } from 'react'
import { QueuedMessages } from './queued-messages'
import type { WorkControlView } from './work-control-view'

/**
 * Resume's own progress. Accepted, it spins until the queue moves; when the queue pauses again
 * meanwhile (its head met an obstacle), the tray says Resume was tried just now and why.
 */
type ResumeAttempt = {
  phase: 'sending' | 'accepted' | 'resumed' | 'pausedAgain'
  reason?: string
  /** The view's `unpaused` count when Resume was pressed: a higher count means the queue ran since. */
  unpaused: number
}

/** The queue tray on the composer, with the paused queue's Resume. */
export function QueueTray({
  view,
  limited,
  held,
  onResume,
  onDelete,
  onSteer,
  onEdit,
  editing,
  collapsed,
  onCollapsedChange,
  onInspectAttachment
}: {
  view: WorkControlView
  limited?: boolean
  held?: { reason?: string; onStopTasksAndSend(): Promise<void> }
  /** Resolves true when the engine accepted Resume. */
  onResume(): Promise<boolean>
  onDelete(id: string): void
  onSteer(id: string): void
  onEdit?(id: string): void
  editing?: { id: string; onCancel(): void }
  collapsed?: boolean
  onCollapsedChange?(collapsed: boolean): void
  onInspectAttachment?(messageId: string, attachmentId: string): void
}) {
  const [stoppingTasks, setStoppingTasks] = useState(false)
  const [attempt, setAttempt] = useState<ResumeAttempt>()
  const isPaused = view.paused ?? !!view.pausedReason
  const unpaused = view.unpaused ?? 0
  // Accepted, the attempt follows the queue: having run, it has resumed or, paused again, says so,
  // also when the run and the new pause reached this tray together. A started Turn or an emptied
  // queue ends it.
  if (attempt?.phase === 'accepted' && (unpaused > attempt.unpaused || !isPaused))
    setAttempt(
      isPaused ? { phase: 'pausedAgain', reason: view.pausedReason, unpaused } : { phase: 'resumed', unpaused }
    )
  else if (attempt?.phase === 'resumed' && isPaused)
    setAttempt({ phase: 'pausedAgain', reason: view.pausedReason, unpaused })
  else if (attempt && attempt.phase !== 'sending' && (view.active || view.messages.length === 0)) setAttempt(undefined)
  else if (attempt?.phase === 'pausedAgain' && attempt.reason !== view.pausedReason) setAttempt(undefined)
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
      collapsed={collapsed}
      onCollapsedChange={onCollapsedChange}
      onInspectAttachment={onInspectAttachment}
      paused={
        isPaused
          ? {
              reason: view.pausedReason,
              limited,
              resumeDisabled: view.active,
              resuming: attempt?.phase === 'sending' || attempt?.phase === 'accepted',
              pausedAgain: attempt?.phase === 'pausedAgain',
              onResume: () => {
                setAttempt({ phase: 'sending', unpaused })
                // The receipt can arrive before or after the queue moved; the attempt follows above.
                void onResume().then(
                  (accepted) =>
                    setAttempt((current) =>
                      accepted && current?.phase === 'sending' ? { ...current, phase: 'accepted' } : undefined
                    ),
                  () => setAttempt(undefined)
                )
              }
            }
          : undefined
      }
    />
  )
}
