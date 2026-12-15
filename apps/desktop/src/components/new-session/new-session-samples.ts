import { projects, providers } from '@/components/session-list/session-list-samples'
import type { LaunchLocationView, ProviderInstanceView } from './new-session-view'

export const projectList = [projects.bytebiteCode, projects.ledger, projects.thesis]

export const instances: ProviderInstanceView[] = [
  { id: 'claude', provider: providers.claude },
  { id: 'codex-personal', provider: providers.codex, name: 'Personal' },
  {
    id: 'codex-work',
    provider: providers.codex,
    name: 'Work',
    unavailableReason: 'Not signed in. Sign in with the Codex CLI, then try again.'
  },
  { id: 'opencode', provider: providers.opencode }
]

export const gitProject: LaunchLocationView = {
  kind: 'project',
  project: projects.ledger,
  git: {
    branch: 'main',
    branches: ['main', 'develop', 'feat/idempotency', 'feat/ledger-export', 'fix/settlement-rounding', 'release/2.4'],
    worktrees: [{ id: 'wt-idempotency', name: 'ledger-api-idempotency', branch: 'feat/idempotency' }]
  }
}

export const plainFolder: LaunchLocationView = { kind: 'folder', path: '~/scratch/csv-cleanup' }

/** Long enough that both headline words end in an ellipsis. */
export const longNamesProject: LaunchLocationView = {
  kind: 'project',
  project: { id: 'settlement', name: 'payments-settlement-reconciliation-service' },
  git: {
    branch: 'feat/idempotency-keys-for-settlement-retries',
    branches: ['main', 'feat/idempotency-keys-for-settlement-retries'],
    worktrees: []
  }
}
