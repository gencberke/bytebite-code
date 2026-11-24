import { providers } from '@/components/session-list/session-list-samples'
import type { ProviderStatusView } from './settings-view'

export const providerInstances: ProviderStatusView[] = [
  { id: 'claude', provider: providers.claude, command: 'claude', status: 'ready', version: '2.1.4' },
  {
    id: 'codex-personal',
    provider: providers.codex,
    name: 'Personal',
    command: 'codex',
    status: 'ready',
    version: '0.98.0'
  },
  {
    id: 'codex-work',
    provider: providers.codex,
    name: 'Work',
    command: 'codex --profile work',
    status: 'signed-out',
    version: '0.98.0',
    hint: 'Run codex login --profile work in a terminal, then check again.'
  }
]
