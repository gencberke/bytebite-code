import type { ProviderEntryView, RemovedProviderView } from './provider-management-view'
export const providerEntries: ProviderEntryView[] = [
  {
    id: 'default',
    provider: 'Codex',
    name: 'Default',
    command: 'codex',
    configDirectory: '',
    mark: { name: 'Codex', mark: 'codex' },
    status: 'ready',
    version: '0.167.0',
    catalog: ['GPT-6 Luna'],
    catalogStale: false,
    identityLocked: true
  },
  {
    id: 'claude-default',
    provider: 'Claude',
    name: 'Default',
    command: 'claude',
    configDirectory: '',
    mark: { name: 'Claude', mark: 'claude' },
    status: 'ready',
    version: '2.1.311',
    catalog: ['Claude Haiku 5.5'],
    catalogStale: false,
    identityLocked: false
  },
  {
    id: 'antigravity',
    provider: 'Antigravity',
    name: 'Default',
    command: 'agy',
    configDirectory: '',
    mark: { name: 'Antigravity', mark: 'antigravity' },
    status: 'ready',
    version: '1.5.20',
    catalog: ['Gemini 4 Hydrogen'],
    catalogStale: false,
    identityLocked: false
  },
  {
    id: 'opencode',
    provider: 'OpenCode',
    name: 'Default',
    command: 'opencode',
    configDirectory: '',
    mark: { name: 'OpenCode', mark: 'opencode' },
    status: 'ready',
    version: '2.4.5',
    catalog: ['opencode/big-pickle', 'opencode/deepseek-v4.1-flash-free'],
    catalogStale: false,
    identityLocked: false
  }
]

/** Antigravity and OpenCode taken out of the list, ready to add back. */
export const removedEntries: RemovedProviderView[] = [
  { id: 'antigravity', provider: 'Antigravity', mark: { name: 'Antigravity', mark: 'antigravity' } },
  { id: 'opencode', provider: 'OpenCode', mark: { name: 'OpenCode', mark: 'opencode' } }
]
