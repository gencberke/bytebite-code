// Fixed data for the pending Session popover fixtures (GEN-250).
import { contextUsage } from '@/components/composer/composer-samples'
import { providers } from '@/components/session-list/session-list-samples'
import type { InspectorTaskView, SessionInspectorView } from './session-inspector-view'

const dev: InspectorTaskView = { id: 'dev', label: 'npm run dev', state: 'running', elapsedLabel: '3m 12s' }
const reviewer: InspectorTaskView = { id: 'reviewer', label: 'reviewer agent', state: 'running', elapsedLabel: '1m 4s' }
const tests: InspectorTaskView = { id: 'tests', label: 'cargo test', state: 'running', elapsedLabel: '48s' }

export const inspector: SessionInspectorView = {
  workspace: { name: 'bytebite-code', path: '~/code/bytebite-code', git: { branch: 'gen-250-panel-fixtures' } },
  changes: { files: 5, additions: 128, deletions: 14 },
  tasks: { live: [dev], ended: 2 },
  provider: providers.codex,
  model: 'GPT-5.5 · High',
  context: contextUsage
}

export const severalTasksInspector: SessionInspectorView = {
  ...inspector,
  tasks: { live: [dev, reviewer, tests], ended: 5 }
}

export const stoppingInspector: SessionInspectorView = {
  ...inspector,
  tasks: { live: [{ ...dev, state: 'stopping', elapsedLabel: '3m 40s' }, reviewer], ended: 2 }
}

export const stopUnconfirmedInspector: SessionInspectorView = {
  ...inspector,
  tasks: { live: [{ ...dev, state: 'stopping', stopUnconfirmed: true, elapsedLabel: '3m 46s' }], ended: 2 }
}

/** Nothing ran in the background: the section is left out. */
export const noTasksInspector: SessionInspectorView = {
  ...inspector,
  provider: providers.claude,
  model: 'Opus 5.5 · High',
  changes: { files: 0 },
  tasks: { live: [], ended: 0 }
}

/** Tasks ran and all ended: only their count. */
export const endedOnlyInspector: SessionInspectorView = { ...inspector, tasks: { live: [], ended: 3 } }

export const noGitInspector: SessionInspectorView = {
  ...inspector,
  workspace: {
    name: 'scratch',
    path: '~/Library/Application Support/dev.bytebite.code/workspaces/scratch',
    git: 'none'
  }
}

/** The provider's own subagents: one still running, three settled (GEN-308). */
export const subagentsInspector: SessionInspectorView = {
  ...inspector,
  subagents: { active: 1, done: 3 },
  tasks: { live: [], ended: 0 }
}

/** One of them still runs after its Turn settled: it lights the trigger, as a subagent. */
export const subagentAfterTurnInspector: SessionInspectorView = {
  ...subagentsInspector,
  subagents: { active: 1, done: 3, afterTurn: 1 }
}

export const contextUnknownInspector: SessionInspectorView = { ...inspector, context: undefined }
