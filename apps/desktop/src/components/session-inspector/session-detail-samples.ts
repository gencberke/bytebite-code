// Fixed data for the pending floating detail column (GEN-289): the Session the floating layout's
// fixtures show ("Add idempotency keys to payments"), its workspace changes as Changes lists them.
import { contextUsage } from '@/components/composer/composer-samples'
import { providers, sessions } from '@/components/session-list/session-list-samples'
import { manyFiles } from '@/components/session-timeline/diff-samples'
import { taskList } from '@/components/session-timeline/timeline-samples'
import type { SessionDetailView } from './session-detail-view'

/** The uncommitted files the floating fixtures' Changes panel shows. */
export const detailChangedFiles = manyFiles

export const detail: SessionDetailView = {
  workspace: { name: 'ledger-api', path: '~/code/ledger-api', git: { branch: 'feat/idempotency' } },
  changes: {
    files: new Set(manyFiles.map((file) => file.path)).size,
    additions: manyFiles.reduce((sum, file) => sum + file.additions, 0),
    deletions: manyFiles.reduce((sum, file) => sum + file.deletions, 0)
  },
  tasks: {
    live: [
      { id: 'dev', label: 'cargo watch -x run', state: 'running', elapsedLabel: '3m 12s' },
      { id: 'db', label: 'docker compose up db', state: 'running', elapsedLabel: '12m 4s' }
    ],
    ended: 2
  },
  provider: providers.codex,
  model: 'Codex Large · Medium',
  mode: { label: 'Ask for approval', icon: 'ask' },
  context: contextUsage,
  children: [
    {
      id: 'migrations',
      title: sessions.idempotencySubtask.title,
      state: sessions.idempotencySubtask.state,
      timeLabel: sessions.idempotencySubtask.timeLabel,
      provider: sessions.idempotencySubtask.provider
    },
    { id: 'review', title: 'Review the retry semantics', state: 'done', timeLabel: '6m', provider: providers.claude }
  ]
}

/** The Session works in its own worktree. */
export const worktreeDetail: SessionDetailView = {
  ...detail,
  workspace: { ...detail.workspace, git: { branch: 'idempotency-keys' } },
  worktree: true
}

/** The Turn's task list shown as a card instead of the tray above the composer. */
export const detailWithTasks: SessionDetailView = { ...detail, taskList }

/** A folder without Git, nothing in the background, nothing delegated, context not reported yet. */
export const quietDetail: SessionDetailView = {
  workspace: { name: 'scratch', path: '~/Library/Application Support/dev.bytebite.code/workspaces/scratch', git: 'none' },
  changes: { files: 0 },
  tasks: { live: [], ended: 0 },
  provider: providers.claude,
  model: 'Opus 5.5 · High',
  mode: { label: 'Ask for approval', icon: 'ask' }
}

/** Git, but the workspace changes are still being counted; tasks all ended. */
export const countingDetail: SessionDetailView = {
  ...detail,
  changes: { pending: true },
  tasks: { live: [], ended: 3 },
  children: []
}

/** More than the window holds: the task list, four background tasks and five child Sessions. */
export const crowdedDetail: SessionDetailView = {
  ...detailWithTasks,
  tasks: {
    live: [
      ...detail.tasks.live,
      { id: 'tests', label: 'cargo test --workspace', state: 'running', elapsedLabel: '48s' },
      { id: 'tail', label: 'tail -f logs/api.log', state: 'stopping', elapsedLabel: '20m 2s' }
    ],
    ended: 5
  },
  children: [
    ...(detail.children ?? []),
    { id: 'bench', title: 'Benchmark the retry path', state: 'working', timeLabel: 'now', provider: providers.codex },
    { id: 'docs', title: 'Document the idempotency header', state: 'idle', timeLabel: '1h', provider: providers.claude },
    { id: 'lint', title: 'Fix the clippy warnings', state: 'failed', timeLabel: '2h', provider: providers.codex }
  ]
}
