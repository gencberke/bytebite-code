// The words the queue uses for why a waiting message cannot steer the working Turn (GEN-292).

/** Why a queued message cannot steer now. */
export type SteerObstacle =
  | { kind: 'provider'; providerName: string }
  /** A Turn saved in Plan takes no guidance; it never becomes steerable (D-60). */
  | { kind: 'plan' }
  | { kind: 'attachments' }
  /** Another message's Steer of this Turn has not settled yet. */
  | { kind: 'steering' }
  /** Nothing steers into a compaction (GEN-73); a queued message waits for it to settle. */
  | { kind: 'compaction' }
  | { kind: 'turn' }

/** One sentence naming the obstacle: the disabled Steer's tooltip. */
export function steerObstacleText(obstacle: SteerObstacle) {
  switch (obstacle.kind) {
    case 'provider':
      return `${obstacle.providerName} can't steer a turn in progress.`
    case 'plan':
      return "A turn in Plan can't be steered."
    case 'attachments':
      return "Messages with attachments can't steer."
    case 'steering':
      return 'Another message is still steering this turn.'
    case 'compaction':
      return 'Wait for context compaction to finish before steering.'
    case 'turn':
      return "This turn isn't ready to steer yet."
  }
}

/** The quiet line under a message Enter queued although Steer is the chosen follow-up. */
export function queuedInsteadOfSteerNote(obstacle: SteerObstacle) {
  return `Sends after this turn. ${steerObstacleText(obstacle)}`
}

/** The composer while an edited queued message is being saved. */
export const savingEditReason = 'Saving the queued message…'

/** Delete and Edit wait while this message is being steered into the Turn. */
export const steeringPendingReason = 'Wait for this message to finish steering.'

/** The original Steer shortcut waits while Stop is pending. */
export const steerAfterStopReason = 'Wait for Stop to settle before steering.'
export const retryQueueAfterStopReason = 'Wait for Stop to settle before retrying Queue.'

/**
 * Why a message waits for background tasks: a new runtime must take it and running tasks pin the
 * old one (provider-runtime-lifetime spec). Names the task when one runs. A subagent's carrier
 * holds it too, and is named as a subagent, never a background task (provider-subagents spec).
 */
export function backgroundTasksHoldReason(running: { label: string; subagent: boolean }[]) {
  if (running.length === 1) return `"${running[0]!.label}" is still running. This sends when it ends.`
  if (running.length > 1) {
    const subagents = running.filter((task) => task.subagent).length
    const tasks = running.length - subagents
    const counts = [
      tasks ? `${tasks} background ${tasks === 1 ? 'task' : 'tasks'}` : '',
      subagents ? `${subagents} ${subagents === 1 ? 'subagent' : 'subagents'}` : ''
    ]
      .filter(Boolean)
      .join(' and ')
    return `${counts} are still running. This sends when they end.`
  }
  return 'Background tasks are still running. This sends when they end.'
}
