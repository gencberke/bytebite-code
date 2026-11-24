// Fixed data for the pending Session inspector fixtures (GEN-250).
import { contextUsage } from '@/components/composer/composer-samples'
import { providers } from '@/components/session-list/session-list-samples'
import type { SessionInspectorView } from './session-inspector-view'

export const inspector: SessionInspectorView = {
  workspace: { name: 'sphyrna-v2', path: '~/code/sphyrna-v2', git: { branch: 'gen-250-panel-fixtures' } },
  provider: providers.codex,
  model: 'GPT-5.5 · High',
  context: contextUsage,
  changes: { files: 5, additions: 128, deletions: 14 },
  tasks: {
    running: 2,
    labels: [
      { text: 'pnpm --dir apps/desktop dev', kind: 'command' },
      { text: 'Reviewer', kind: 'agent' }
    ]
  }
}

export const noGitInspector: SessionInspectorView = {
  ...inspector,
  workspace: {
    name: 'scratch',
    path: '~/Library/Application Support/dev.bytebite.code/workspaces/scratch',
    git: 'none'
  }
}

export const quietInspector: SessionInspectorView = {
  ...inspector,
  provider: providers.claude,
  model: 'Opus 5.5 · High',
  changes: { files: 0 },
  tasks: { running: 0, labels: [] }
}

export const contextUnknownInspector: SessionInspectorView = { ...inspector, context: undefined }
