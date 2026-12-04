import { useRef, useState } from 'react'
import { QueuedMessages } from './queued-messages'
import type { WorkControlView } from './work-control-view'

/**
 * Resume's own progress. Accepted, it spins until the queue moves; when the queue pauses again
 * meanwhile (its head met an obstacle), the tray says Resume was tried just now and why.
 */
type ResumeAttempt = {
  phase: 'sending' | 'accepted' | 'resumed' | 'pausedAgain'
  reason?: string
  /** The queue ran unpaused before Resume's receipt arrived. */
  sawUnpaused?: boolean
}

/** The queue tray on the composer, with the paused queue's Resume. */
export function QueueTray({
  view,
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
  // The receipt can arrive after the queue already moved; it reads the latest state here.
  const latest = useRef({ isPaused, reason: view.pausedReason })
  latest.current = { isPaused, reason: view.pausedReason }
  if (attempt?.phase === 'sending' && !isPaused && !attempt.sawUnpaused) setAttempt({ ...attempt, sawUnpaused: true })
  // The attempt follows the queue: unpaused it has resumed, paused again it says so, and a
  // started Turn or an emptied queue ends it.
  if (attempt?.phase === 'accepted' && !isPaused) setAttempt({ phase: 'resumed' })
  else if (attempt?.phase === 'resumed' && isPaused) setAttempt({ phase: 'pausedAgain', reason: view.pausedReason })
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
              resumeDisabled: view.active,
              resuming: attempt?.phase === 'sending' || attempt?.phase === 'accepted',
              pausedAgain: attempt?.phase === 'pausedAgain',
              onResume: () => {
                setAttempt({ phase: 'sending' })
                void onResume().then(
                  (accepted) =>
                    setAttempt((current) => {
                      if (!accepted || current?.phase !== 'sending') return undefined
                      if (!current.sawUnpaused) return { phase: latest.current.isPaused ? 'accepted' : 'resumed' }
                      return latest.current.isPaused
                        ? { phase: 'pausedAgain', reason: latest.current.reason }
                        : { phase: 'resumed' }
                    }),
                  () => setAttempt(undefined)
                )
              }
            }
          : undefined
      }
    />
  )
}
