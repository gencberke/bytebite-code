import { isMacPlatform } from '@/lib/platform-keys'
import { childIndex } from './subagent-index'
import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { ComposerView, SelectedSessionView } from '@/app/session-controller'
import { effortLabel } from '@/components/composer/effort-wording'
import type { SessionInspectorView } from '@/components/session-inspector/session-inspector-view'
import type { BackgroundTask, HistoryItem, SessionSummary, WorkspaceCheckout } from '@/generated/contracts'
import { subagentCounts } from './child-work-mapping'
import { backgroundTaskView } from './background-task-mapping'
import { contextUsageView } from './conversation-mapping'
import type { ModelLabel } from './model-labels'
import { providerMark } from './provider-mapping'
import { workspaceChangesCounts } from './workspace-changes-mapping'

/** Why a worktree row has no checkout to show, by the binding's state (GEN-74). */
const worktreeWithoutCheckout = {
  provisioning: 'Creating worktree…',
  notCreated: 'Worktree not created',
  ready: 'Worktree folder is unavailable'
} as const

/**
 * The Workspace row: a Session in a worktree shows the worktree's folder name with its mark
 * (GEN-74). Until the worktree is ready, or without a checkout, it says why instead of a branch:
 * the worktree is being made, was not made, or is gone or unreadable; never "No Git". A checkout
 * Git left in a worktree that is not ready yet is not the Session's to show or switch.
 */
function workspaceView(
  summary: SessionSummary,
  checkout: WorkspaceCheckout | undefined
): SessionInspectorView['workspace'] {
  const path = summary.workspace
  const worktree = summary.worktree
  const shown = worktree && worktree.state !== 'ready' ? undefined : checkout
  const git = shown ? { branch: shown.label } : ('none' as const)
  if (!worktree) return { name: path.split(/[\\/]/).filter(Boolean).at(-1) ?? path, path, git }
  return {
    name: worktree.name,
    path,
    git,
    worktree: true,
    ...(shown ? {} : { unavailable: worktreeWithoutCheckout[worktree.state] })
  }
}

/**
 * What the Session popover shows of its subagents (GEN-308): their ids, so the provider tasks
 * that carry them are no background tasks, their counts, and how many outlived their Turn.
 * A child's progress changes none of it, so it never renders the popover (Gemini round 3, 1.5).
 */
export type SubagentSummary = {
  providers: (string | undefined)[]
  ids: ReadonlySet<string>
  active: number
  done: number
  outliving: number
}

export function subagentSummary(
  entries: readonly HistoryItem[],
  latest: NonNullable<SelectedSessionView['control']>['latestTurn'] | undefined
): SubagentSummary {
  const subagents = childIndex(entries).current
  const working = latest?.status === 'working' || latest?.status === 'stopping'
  return {
    providers: subagents.slice(0, 5).map((item) => item.subagent?.provider ?? undefined),
    ids: new Set(entries.map((item) => item.id)),
    ...subagentCounts(subagents),
    outliving: subagents.filter(
      (item) => item.subagent?.state === 'running' && !(working && item.turnId === latest?.id)
    ).length
  }
}

export function sameSubagentSummary(a: SubagentSummary, b: SubagentSummary) {
  return (
    a.providers.every((provider, index) => provider === b.providers[index]) &&
    a.active === b.active &&
    a.done === b.done &&
    a.outliving === b.outliving &&
    a.ids.size === b.ids.size &&
    [...a.ids].every((id) => b.ids.has(id))
  )
}

export function sessionInspectorView(
  control: NonNullable<SelectedSessionView['control']>,
  context: ComposerView['context'],
  changes: WorkspaceChangesState | undefined,
  tasks: BackgroundTask[],
  now: number,
  modelLabelFor: (instance?: string) => ModelLabel,
  /** The Session's provider subagents (GEN-308). */
  subagents?: SubagentSummary
): SessionInspectorView {
  // A provider task that carries a child is that child, linked to it yet or not (GEN-308).
  const background = tasks.filter((task) => task.kind !== 'agent' && !(task.itemId && subagents?.ids.has(task.itemId)))
  const { summary, checkout } = control
  const currentChanges = changes?.sessionId === summary.id ? changes : undefined
  const { model, effort } = summary.latestModelSelection
  const label = modelLabelFor(summary.providerInstance)(model)
  return {
    profileHome: summary.providerConfigHome,
    resumeCommand:
      !control.hasBackgroundTasks && !control.pendingRequests.length && !subagents?.active
        ? resumeCommand(summary)
        : undefined,
    workspace: workspaceView(summary, checkout),
    changes: workspaceChangesCounts(currentChanges) ?? { pending: !!currentChanges?.pending },
    ...(subagents?.ids.size
      ? {
          subagents: {
            providers: subagents.providers.map((name) => providerMark(name ?? summary.provider)),
            active: subagents.active,
            done: subagents.done,
            afterTurn: subagents.outliving
          }
        }
      : {}),
    tasks: {
      live: background.filter((task) => task.state.kind !== 'ended').map((task) => backgroundTaskView(task, now)),
      ended: background.filter((task) => task.state.kind === 'ended').length
    },
    provider: providerMark(summary.provider),
    model: effort ? `${label} · ${effortLabel(effort)}` : label,
    context: contextUsageView(context)
  }
}

// Only a fixed CLI verb and canonical native UUID can identify a session.
export function resumeCommand(summary: SessionSummary) {
  const reference = summary.providerConversationReference ?? summary.externalOrigin?.conversationId
  if (
    !reference ||
    !/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(reference) ||
    summary.latestTurnStatus === 'working' ||
    summary.latestTurnStatus === 'stopping' ||
    summary.queue.entries.length ||
    summary.runningDelegatedTasks ||
    summary.limit?.autoResumeAtMs
  )
    return
  const claude = summary.provider === 'Claude'
  if (!claude && summary.provider !== 'Codex') return
  const command = (claude ? 'claude --resume ' : 'codex resume ') + reference
  const home = summary.providerConfigHome
  const folder = summary.workspace
  // A subshell scopes the directory and environment to this handoff. Never
  // accept shell syntax, embedded lines, profile names or custom executables.
  const simplePath = /^\/[\p{L}\p{M}\p{N} _./@+-]+$/u
  if (!isMacPlatform || !home || !simplePath.test(home) || !simplePath.test(folder))
    return { command, automatic: false }
  const variable = claude ? 'CLAUDE_CONFIG_DIR' : 'CODEX_HOME'
  return {
    command: "(cd -P '" + folder + "' && test -d '" + home + "' && " + variable + "='" + home + "' " + command + ')',
    automatic: true
  }
}
