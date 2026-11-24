import type { SessionWorkControl, WorkControlOptions } from '@/app-source/work-control-source'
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
    options.selection.effort,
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
export function workControlView(
  control: SessionWorkControl,
  turn: Pick<Turn, 'id' | 'status'> | undefined,
  modelLabel: (id: string) => string
): WorkControlView {
  const active = turn?.status === 'working' || turn?.status === 'stopping'
  return {
    messages: control.queue.map((message) => ({
      id: message.id,
      text: message.text,
      ...(message.backgroundTaskId ? { canSteer: false } : {}),
      attachments: message.attachments?.map(queuedAttachmentChip),
      settingsLabel: workOptionsLabel(message.options, modelLabel, control.catalog)
    })),
    canSteer: canSteerTurn(control, turn),
    paused: control.paused,
    pausedReason: control.pausedReason,
    active,
    steer: control.steer?.turnId === turn?.id ? control.steer : undefined
  }
}
