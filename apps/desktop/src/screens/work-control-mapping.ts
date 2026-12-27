import type { FollowUpBehavior } from '@/app-source/settings-source'
import type { SessionWorkControl, WorkControlOptions } from '@/app-source/work-control-source'
import { effortLabel } from '@/components/composer/effort-wording'
import {
  queuedInsteadOfSteerNote,
  steerObstacleText,
  steeringPendingReason,
  type SteerObstacle
} from '@/components/composer/queue-wording'
import type { RuntimeModeView } from '@/components/composer/composer-view'
import type { WorkControlView } from '@/components/composer/work-control-view'
import { fallbackRuntimeModes, planModeLabel } from '@/components/composer/work-mode-wording'
import { childWorkAskedLine } from '@/components/session-timeline/child-work-wording'
import type { Turn, WorkModeCatalog, WorkModeInfo } from '@/generated/contracts'
import { skillPills } from './slash-menu-mapping'
import { queuedAttachmentChip } from './attachment-mapping'

export function providerWorkMode(mode: WorkModeInfo): RuntimeModeView {
  return {
    ...mode,
    icon: mode.warning ? 'full' : mode.level === 'auto' ? 'auto' : mode.level === 'read-only' ? 'read' : 'ask'
  }
}

export function providerWorkModes(catalog?: WorkModeCatalog): RuntimeModeView[] {
  return catalog ? catalog.runtimeModes.map(providerWorkMode) : fallbackRuntimeModes
}
/** The permission a Session saved in Plan shows: the provider's own Plan permission, or Plan. */
export function planEffectiveLabel(catalog?: WorkModeCatalog) {
  return catalog?.planRuntimeLabel ?? planModeLabel
}
export function workOptionsLabel(
  options: WorkControlOptions,
  modelLabel: (id: string) => string,
  catalog?: WorkModeCatalog
) {
  return [
    modelLabel(options.selection.model),
    options.selection.effort ? effortLabel(options.selection.effort) : undefined,
    (options.interactionMode === 'plan' && catalog?.planRuntimeLabel) ||
      providerWorkModes(catalog).find((mode) => mode.id === options.runtimeMode)?.label ||
      options.runtimeMode,
    options.interactionMode === 'plan' ? planModeLabel : undefined
  ]
    .filter(Boolean)
    .join(' · ')
}
export function canSteerAttachments(
  control: SessionWorkControl | undefined,
  files: readonly { kind: string; type?: string; mimeType?: string }[] = []
) {
  return (
    !files.length ||
    (!!control?.imageSteeringInstance &&
      files.every(
        (file) => file.kind === 'image' && /^image\/(png|jpeg|gif|webp)$/.test(file.mimeType ?? file.type ?? '')
      ))
  )
}
export function canSteerTurn(control: SessionWorkControl | undefined, turn?: Pick<Turn, 'id' | 'status'>) {
  return !!control?.canSteer && turn?.status === 'working' && control.steerableTurnId === turn.id
}
/**
 * Why a queued message cannot steer the working Turn, or nothing when it can or no Turn works.
 * Whether a provider takes guidance during a Turn is its `steering` capability, never its name.
 */
type WorkingTurn = Pick<Turn, 'id' | 'status'> & {
  workModes?: Turn['workModes']
  compaction?: Turn['compaction']
}
/** A compaction Turn at work: nothing steers into it, and nothing the queue offers stops it (GEN-73). */
const compacting = (turn: WorkingTurn | undefined) => turn?.status === 'working' && !!turn.compaction
/** A provider that never steers, a Turn in Plan or a compaction offers no Steer at all. */
const neverSteers = (obstacle: SteerObstacle) =>
  obstacle.kind === 'provider' || obstacle.kind === 'plan' || obstacle.kind === 'compaction'
export function steerObstacle(
  control: SessionWorkControl,
  turn: WorkingTurn | undefined,
  providerName: string,
  unsupportedAttachments: boolean
): SteerObstacle | undefined {
  if (turn?.status !== 'working') return undefined
  if (compacting(turn)) return { kind: 'compaction' }
  if (control.providerSteers === false) return { kind: 'provider', providerName }
  if (turn.workModes?.interactionMode === 'plan') return { kind: 'plan' }
  if (unsupportedAttachments) return { kind: 'attachments' }
  // The engine takes one Steer of a Turn at a time; the Turn is ready, a Steer is under way.
  if (control.steer?.status === 'submitting' && control.steer.turnId === turn.id) return { kind: 'steering' }
  return canSteerTurn(control, turn) ? undefined : { kind: 'turn' }
}
export function workControlView(
  control: SessionWorkControl,
  turn: WorkingTurn | undefined,
  modelLabel: (id: string) => string,
  {
    followUp = 'queue',
    providerName = '',
    sender,
    thumbnail
  }: {
    followUp?: FollowUpBehavior
    providerName?: string
    sender?: (id: string) => import('react').ReactNode
    /** The thumbnail of a queued image, when one has been made. */
    thumbnail?: (messageId: string, attachmentId: string) => string | undefined
  } = {}
): WorkControlView {
  const active = turn?.status === 'working' || turn?.status === 'stopping'
  const steerable =
    turn?.status === 'working' &&
    control.providerSteers !== false &&
    turn.workModes?.interactionMode !== 'plan' &&
    !compacting(turn)
  return {
    // The follow-up for an ended background task starts by itself once the Turn ends, so the
    // composer does not list it (owner, 2026-11-27). A paused queue lists it: Resume or Delete
    // is then the user's to choose, and a hidden entry would hold their own messages back.
    messages: control.queue
      .filter((message) => !message.backgroundTaskId || control.paused)
      .map((message) => {
        const steering = control.steer?.status === 'submitting' && control.steer.queueMessageId === message.id
        // Task follow-ups, results and Request notices keep their generated content.
        const fixed = !!(
          message.readOnlyReason ||
          message.backgroundTaskId ||
          message.delegatedTaskResult ||
          message.childRequestId
        )
        const obstacle =
          fixed || steering
            ? undefined
            : steerObstacle(control, turn, providerName, !canSteerAttachments(control, message.attachments))
        return {
          id: message.id,
          ...(message.senderSessionId && !fixed && sender ? { sender: sender(message.senderSessionId) } : {}),
          // A child's Request notice shows what the child asked; its ids are for the agent (GEN-69).
          text: message.childRequest
            ? childWorkAskedLine(message.childRequest.taskTitle, message.childRequest.kind)
            : message.text,
          ...(fixed ? { canSteer: false, canEdit: false } : {}),
          ...(message.readOnlyReason ? { deleteUnavailable: message.readOnlyReason } : {}),
          // This message is steering the Turn: the engine refuses Delete and Edit until it settles.
          ...(steering
            ? { steerUnavailable: steeringPendingReason, deleteUnavailable: steeringPendingReason, canEdit: false }
            : {}),
          // A provider or Turn that never steers offers no Steer; the note says why when Steer was chosen.
          ...(obstacle && !neverSteers(obstacle) ? { steerUnavailable: steerObstacleText(obstacle) } : {}),
          // Behind a compaction the tray itself shows the message waiting; no note repeats it.
          ...(obstacle && followUp === 'steer' && obstacle.kind !== 'compaction'
            ? { note: queuedInsteadOfSteerNote(obstacle) }
            : {}),
          skills: message.skills?.length ? skillPills(message.skills) : undefined,
          attachments: message.attachments?.map((item) =>
            queuedAttachmentChip(item, item.kind === 'image' ? thumbnail?.(message.id, item.id) : undefined)
          ),
          settingsLabel: workOptionsLabel(message.options, modelLabel, control.catalog)
        }
      }),
    canSteer: steerable,
    paused: control.paused,
    pausedReason: control.pausedReason,
    unpaused: control.unpaused,
    active
  }
}
