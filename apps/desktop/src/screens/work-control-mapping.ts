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
import type { Turn, WorkModeCatalog } from '@/generated/contracts'
import { queuedAttachmentChip } from './attachment-mapping'

export function providerWorkModes(catalog?: WorkModeCatalog): RuntimeModeView[] {
  return catalog
    ? catalog.runtimeModes.map((mode) => ({
        ...mode,
        icon: mode.warning ? 'full' : mode.id === 'accept-edits' || mode.id === 'workspace-write' ? 'edits' : 'ask'
      }))
    : fallbackRuntimeModes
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
export function canSteerTurn(control: SessionWorkControl | undefined, turn?: Pick<Turn, 'id' | 'status'>) {
  return !!control?.canSteer && turn?.status === 'working' && control.steerableTurnId === turn.id
}
/**
 * Why a queued message cannot steer the working Turn, or nothing when it can or no Turn works.
 * Only Codex takes guidance during a Turn; Claude Code does not (claude-code spec).
 */
export function steerObstacle(
  control: SessionWorkControl,
  turn: Pick<Turn, 'id' | 'status'> | undefined,
  providerName: string,
  hasAttachments: boolean
): SteerObstacle | undefined {
  if (turn?.status !== 'working') return undefined
  if (control.providerSteers === false) return { kind: 'provider', providerName }
  if (hasAttachments) return { kind: 'attachments' }
  return canSteerTurn(control, turn) ? undefined : { kind: 'turn' }
}
export function workControlView(
  control: SessionWorkControl,
  turn: Pick<Turn, 'id' | 'status'> | undefined,
  modelLabel: (id: string) => string,
  {
    followUp = 'queue',
    providerName = '',
    thumbnail
  }: {
    followUp?: FollowUpBehavior
    providerName?: string
    /** The thumbnail of a queued image, when one has been made. */
    thumbnail?: (messageId: string, attachmentId: string) => string | undefined
  } = {}
): WorkControlView {
  const active = turn?.status === 'working' || turn?.status === 'stopping'
  const steerable = turn?.status === 'working' && control.providerSteers !== false
  return {
    // The follow-up for an ended background task starts by itself once the Turn ends, so the
    // composer does not list it (owner, 2026-11-27). A paused queue lists it: Resume or Delete
    // is then the user's to choose, and a hidden entry would hold their own messages back.
    messages: control.queue
      .filter((message) => !message.backgroundTaskId || control.paused)
      .map((message) => {
        const obstacle = message.backgroundTaskId
          ? undefined
          : steerObstacle(control, turn, providerName, !!message.attachments?.length)
        return {
          id: message.id,
          text: message.text,
          ...(message.backgroundTaskId ? { canSteer: false, canEdit: false } : {}),
          // The engine refuses Delete and Edit until a Steer of this message settles.
          ...(control.steer?.status === 'submitting' && control.steer.queueMessageId === message.id
            ? { deleteUnavailable: steeringPendingReason, canEdit: false }
            : {}),
          // A provider that never steers offers no Steer; the note says why when Steer was chosen.
          ...(obstacle && obstacle.kind !== 'provider' ? { steerUnavailable: steerObstacleText(obstacle) } : {}),
          ...(obstacle && followUp === 'steer' ? { note: queuedInsteadOfSteerNote(obstacle) } : {}),
          attachments: message.attachments?.map((item) =>
            queuedAttachmentChip(item, item.kind === 'image' ? thumbnail?.(message.id, item.id) : undefined)
          ),
          settingsLabel: workOptionsLabel(message.options, modelLabel, control.catalog)
        }
      }),
    canSteer: steerable,
    paused: control.paused,
    pausedReason: control.pausedReason,
    active
  }
}
