import type { ContextUsageView } from '@/components/composer/composer-view'
import type { ProviderView } from '@/components/session-list/session-list-view'
import type { BackgroundTaskView } from '@/components/session-timeline/background-task-view'

/** A running or stopping task as the popover lists it; output is read in the conversation. */
export type InspectorTaskView = Pick<
  BackgroundTaskView,
  'id' | 'label' | 'command' | 'state' | 'stopUnconfirmed' | 'elapsedLabel'
>

export type SessionInspectorView = {
  resumeCommand?: { command: string; automatic: boolean }
  profileHome?: string
  /**
   * Where the Session works: its folder, and its Git branch unless the folder has no Git. A Session
   * in a linked worktree names the worktree's folder (GEN-74); one whose worktree is gone says why.
   */
  workspace: {
    name: string
    path: string
    git: { branch: string } | 'none'
    worktree?: boolean
    unavailable?: string
  }
  /** Uncommitted changes in the workspace; line counts only when complete. */
  changes: { files: number; truncated?: boolean; additions?: number; deletions?: number } | { pending: boolean }
  /**
   * The provider's own subagents in this Session, when it has any (GEN-308). `afterTurn`: those
   * still running after their Turn settled, which light the trigger as background tasks do.
   */
  subagents?: { providers?: ProviderView[]; active: number; done: number; afterTurn?: number }
  /** Background tasks: each one still running or stopping, and how many ended in this Session. */
  tasks: { live: InspectorTaskView[]; ended: number }
  provider: ProviderView
  /** "GPT-5.5 · High". */
  model: string
  /** Absent until the provider reports it. */
  context?: ContextUsageView
}
