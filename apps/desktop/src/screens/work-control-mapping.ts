import type { SessionWorkControl, WorkControlOptions } from '@/app-source/work-control-source'
import type { RuntimeModeView } from '@/components/composer/composer-view'
import type { WorkControlView } from '@/components/composer/work-control-view'
import type { Turn } from '@/generated/contracts'

// Provisional native-mode set for the simulated source; real capabilities remain absent.
export const workModes: RuntimeModeView[] = [
  {
    id: 'read-only',
    label: 'Read only',
    description: 'Inspect and plan without changing workspace files.',
    icon: 'ask'
  },
  {
    id: 'workspace-write',
    label: 'Workspace write',
    description: 'Work in the workspace and ask when approval is needed.',
    icon: 'edits'
  },
  {
    id: 'full-access',
    label: 'Full access',
    description: 'Work without approval prompts. Applies to the next turn.',
    icon: 'full',
    warning: true
  }
]
export function workOptionsLabel(options: WorkControlOptions, modelLabel: (id: string) => string) {
  return [
    modelLabel(options.selection.model),
    options.selection.effort,
    workModes.find((mode) => mode.id === options.runtimeMode)?.label ?? options.runtimeMode,
    options.interactionMode === 'plan' ? 'Plan' : undefined
  ]
    .filter(Boolean)
    .join(' · ')
}
export function workControlView(
  control: SessionWorkControl,
  turn: Turn | undefined,
  modelLabel: (id: string) => string,
  draft: string
): WorkControlView {
  const active = turn?.status === 'working' || turn?.status === 'stopping'
  return {
    messages: control.queue.map((message) => ({
      id: message.id,
      text: message.text,
      settingsLabel: workOptionsLabel(message.options, modelLabel)
    })),
    canSteer: control.canSteer,
    paused: control.paused,
    pausedReason: control.pausedReason,
    activeLabel: active
      ? [modelLabel(turn.modelSelection.model), turn.modelSelection.effort, turn.runtimeMode]
          .filter(Boolean)
          .join(' · ')
      : undefined,
    nextLabel: workOptionsLabel(control.next, modelLabel),
    steer: control.steer,
    stopVisible: turn?.status === 'working' && !!draft.trim()
  }
}
