import type { ProviderEntryView } from './provider-management-view'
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
    acknowledged: false,
    identityLocked: true,
    capabilities: 'Questions · Plan · Steering'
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
    acknowledged: false,
    identityLocked: false,
    capabilities: 'Questions · Plan · Steering unavailable'
  }
]
