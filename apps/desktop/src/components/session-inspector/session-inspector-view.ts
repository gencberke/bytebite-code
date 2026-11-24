// Pending design (GEN-250, D-62): the Session inspector, a compact popover from the window bar.
import type { ContextUsageView } from '@/components/composer/composer-view'
import type { ProviderView } from '@/components/session-list/session-list-view'

export type SessionInspectorView = {
  /** Where the Session works: its folder, and its Git branch unless the folder has no Git. */
  workspace: { name: string; path: string; git: { branch: string } | 'none' }
  provider: ProviderView
  /** "GPT-5.5 · High". */
  model: string
  /** Absent until the provider reports it. */
  context?: ContextUsageView
  /** Uncommitted changes in the workspace; line counts only when complete. */
  changes: { files: number; additions?: number; deletions?: number }
  /** Background tasks running now, with the first few labels. */
  tasks: { running: number; labels: { text: string; kind: 'command' | 'agent' }[] }
}
