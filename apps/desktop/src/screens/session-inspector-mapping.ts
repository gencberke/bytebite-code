import type { SessionWorkControl } from '@/app-source/work-control-source'
import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { ComposerView, SelectedSessionView } from '@/app/session-controller'
import type { SessionDetailView } from '@/components/session-inspector/session-detail-view'
import type { SessionInspectorView } from '@/components/session-inspector/session-inspector-view'
import type { BackgroundTask } from '@/generated/contracts'
import { backgroundTaskView } from './background-task-mapping'
import { contextUsageView } from './conversation-mapping'
import type { ModelLabel } from './model-labels'
import { providerMark } from './provider-mapping'
import { planEffectiveLabel, providerWorkModes } from './work-control-mapping'
import { workspaceChangesCounts } from './workspace-changes-mapping'

export function sessionInspectorView(
  control: NonNullable<SelectedSessionView['control']>,
  context: ComposerView['context'],
  changes: WorkspaceChangesState | undefined,
  tasks: BackgroundTask[],
  now: number,
  modelLabelFor: (instance?: string) => ModelLabel
): SessionInspectorView {
  const { summary, checkout } = control
  const path = summary.workspace
  const currentChanges = changes?.sessionId === summary.id ? changes : undefined
  const { model, effort } = summary.latestModelSelection
  const label = modelLabelFor(summary.providerInstance)(model)
  return {
    workspace: {
      name: path.split(/[\\/]/).filter(Boolean).at(-1) ?? path,
      path,
      git: checkout ? { branch: checkout.label } : 'none'
    },
    changes: workspaceChangesCounts(currentChanges) ?? { pending: !!currentChanges?.pending },
    tasks: {
      live: tasks.filter((task) => task.state.kind !== 'ended').map((task) => backgroundTaskView(task, now)),
      ended: tasks.filter((task) => task.state.kind === 'ended').length
    },
    provider: providerMark(summary.provider),
    model: effort ? `${label} · ${effort.charAt(0).toUpperCase()}${effort.slice(1)}` : label,
    context: contextUsageView(context)
  }
}

/**
 * The floating layout's detail cards: the popover's view, with how the agent may act (the work
 * mode the composer's picker shows) and whether the Session runs in its own worktree. No child
 * Sessions: the engine has no data for them yet (owner, 2026-12-03).
 */
export function sessionDetailView(
  inspector: SessionInspectorView,
  control: NonNullable<SelectedSessionView['control']>,
  work: SessionWorkControl | undefined
): SessionDetailView {
  const runtimeMode = work?.next.runtimeMode
  const mode = runtimeMode
    ? providerWorkModes(work.catalog).find((candidate) => candidate.id === runtimeMode)
    : undefined
  return {
    ...inspector,
    worktree: control.checkout?.isWorktree || undefined,
    // In Plan the agent only plans: the row reads as the composer's picker does, Plan's glyph and no
    // warning for the access saved for after it.
    mode:
      mode &&
      (work?.next.interactionMode === 'plan'
        ? { ...mode, icon: 'ask', warning: false, label: planEffectiveLabel(work.catalog) }
        : mode)
  }
}
